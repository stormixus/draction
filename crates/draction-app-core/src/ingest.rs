//! Settings-driven ingest behaviour (step 6-2): the inbox location, the
//! concurrency limit, the rule match policy and the one-shot automatic retry.
//!
//! Everything here reads `draction_domain::settings::Settings`; the defaults
//! keep the pre-6-2 behaviour except for `concurrency`, which replaces the
//! hard-coded semaphore of 4 with the stored value clamped to 1..=8.

use chrono::Utc;
use draction_domain::rule::Rule;
use draction_domain::settings::Settings;
use draction_domain::workflow::Workflow;
use draction_engine::rule_engine::{self, EvalCtx};
use draction_events::Envelope;
use draction_domain::ids;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::store;
use crate::DractionRuntime;

/// The ingest semaphore bounds; `validate_settings` rejects anything outside.
const MIN_CONCURRENCY: u32 = 1;
const MAX_CONCURRENCY: u32 = 8;

/// A failed run is retried once after this delay when `auto_retry` is on.
const AUTO_RETRY_DELAY: Duration = Duration::from_secs(2);

/// The error event emitted when the configured inbox location is unusable.
/// The UI shows its `message` as a toast.
pub const INBOX_FALLBACK_EVENT: &str = "INBOX_LOCATION_FALLBACK";

/// The ingest semaphore size from settings, clamped to 1..=8.
pub fn concurrency_limit(settings: &Settings) -> usize {
    settings.concurrency.clamp(MIN_CONCURRENCY, MAX_CONCURRENCY) as usize
}

/// The inbox directory under `root`, honouring `date_subfolders`.
///
/// Mirrors `draction_inbox::ingest::resolve_inbox_dir`, which hardcodes the
/// `<base>/Inbox` root; the configured `inbox_location` replaces that root.
pub fn inbox_dir(root: &Path, date_subfolders: bool) -> PathBuf {
    if date_subfolders {
        root.join(Utc::now().format("%Y-%m-%d").to_string())
    } else {
        root.to_path_buf()
    }
}

/// Resolve the inbox root from `settings.inbox_location`.
///
/// The location is expanded against the base dir and must be absolute after
/// expansion; it is created when missing. When it is invalid or not writable,
/// the runtime falls back to `<base_dir>/Inbox` and emits an error event
/// ([`INBOX_FALLBACK_EVENT`]) that the UI shows as a toast.
pub async fn resolve_inbox_root(runtime: &DractionRuntime, settings: &Settings) -> PathBuf {
    let configured = settings.inbox_location.trim();
    let expanded = store::expand_path(&runtime.base_dir, configured);

    if !expanded.is_absolute() {
        return inbox_fallback(runtime, configured, "is not an absolute path");
    }
    if let Err(e) = tokio::fs::create_dir_all(&expanded).await {
        return inbox_fallback(
            runtime,
            configured,
            &format!("could not be created ({e})"),
        );
    }
    if !dir_is_writable(&expanded) {
        return inbox_fallback(runtime, configured, "is not writable");
    }
    expanded
}

/// Emit the fallback error event and return `<base_dir>/Inbox`.
fn inbox_fallback(runtime: &DractionRuntime, configured: &str, reason: &str) -> PathBuf {
    let fallback = runtime.base_dir.join("Inbox");
    let message = format!(
        "Inbox location '{configured}' {reason}; using {} instead",
        fallback.display()
    );
    runtime.event_bus.emit(Envelope {
        channel: "errors".to_string(),
        payload: json!({
            "type": INBOX_FALLBACK_EVENT,
            "configured": configured,
            "fallback": fallback.to_string_lossy(),
            "message": message,
        }),
    });
    fallback
}

/// True when a new file can be created inside `dir`.
fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".draction-probe-{}", uuid::Uuid::new_v4().simple()));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// The rules that match `ctx`, in list order, honouring the match policy.
///
/// `first_match` (the default) stops at the first enabled match, exactly as
/// before. `all_matches` keeps every enabled match. A single rule is tested
/// through `match_first_rule` on a one-element slice, so the engine stays the
/// only evaluator.
pub fn matched_rules<'a>(rules: &'a [Rule], ctx: &EvalCtx, policy: &str) -> Vec<&'a Rule> {
    if policy == "all_matches" || policy == "all_matching" {
        rules
            .iter()
            .filter(|r| r.enabled)
            .filter(|r| rule_engine::match_first_rule(std::slice::from_ref(*r), ctx).is_some())
            .collect()
    } else {
        rule_engine::match_first_rule(rules, ctx).into_iter().collect()
    }
}

/// Run the matched rules for an ingested file, one run row each.
///
/// `first_match` runs the single matching rule as before. `all_matches` runs
/// every matching enabled rule in order; after a rule relocated the file, the
/// next rule works on the new path. A failed run is retried once after
/// [`AUTO_RETRY_DELAY`] when `settings.auto_retry` is on; the retry itself is
/// never retried again.
///
/// `permit` is the file's ingest permit (step 7-2): a confirmation wait inside
/// a run releases it so the other files continue, and an `all_matches` file
/// keeps one permit across its runs. Crate-private: the permit type is.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_matched_rules(
    runtime: &DractionRuntime,
    event_id: &str,
    original_name: &str,
    ext: &str,
    size: u64,
    dest: &Path,
    settings: &Settings,
    permit: Option<&crate::IngestPermit>,
) -> Option<String> {
    let rules = store::ensure_rules(&runtime.base_dir).await.ok()?;
    let workflows = store::ensure_workflows(&runtime.base_dir).await.ok()?;

    let eval_ctx = build_eval_ctx(original_name, ext, size);
    let matched = matched_rules(&rules, &eval_ctx, &settings.match_policy);
    if matched.is_empty() {
        return Some("No matching rule - kept in Inbox".to_string());
    }

    let mut current = dest.to_path_buf();
    let mut actions = Vec::new();
    for rule in &matched {
        let Some(workflow) = workflows.iter().find(|wf| wf.id == rule.then.workflow_id) else {
            actions.push(format!("Workflow not found: {}", rule.then.workflow_id));
            continue;
        };

        let run_id = ids::new_run_id();
        let outcome = runtime
            .execute_run_with_permit(
                &run_id,
                event_id,
                rule,
                workflow,
                &current,
                false,
                permit,
            )
            .await
            .ok()?;

        // A move or rename node relocated the file; the next rule (and the
        // automatic retry) works on the new path. On success this is the run's
        // final artifact; on failure it is the last known location recorded
        // from the partial artifacts of the nodes that ran before the failure.
        let relocated = outcome.final_path.clone().or_else(|| {
            outcome.failed.then(|| runtime.last_known_path_for_run(&run_id)).flatten()
        });
        if let Some(path) = relocated {
            current = PathBuf::from(path);
        }
        if let Some(action) = outcome.action {
            actions.push(action);
        }
        if outcome.failed && !outcome.safety_blocked && settings.auto_retry {
            schedule_auto_retry(runtime, event_id, rule, workflow, &current);
        }
    }

    Some(actions.join("; "))
}

/// Schedule the one-shot automatic retry: after [`AUTO_RETRY_DELAY`], re-run
/// the workflow once against the file's current path. The retry calls
/// `execute_run` directly, so a failed retry is never retried again.
fn schedule_auto_retry(
    runtime: &DractionRuntime,
    event_id: &str,
    rule: &Rule,
    workflow: &Workflow,
    current: &Path,
) {
    let runtime = runtime.clone();
    let event_id = event_id.to_string();
    let rule = rule.clone();
    let workflow = workflow.clone();
    let current = current.to_path_buf();

    tokio::spawn(async move {
        tokio::time::sleep(AUTO_RETRY_DELAY).await;
        let run_id = ids::new_run_id();
        // The automatic retry (step 7-2): after an approval it does not ask
        // for the system-folder confirmation again.
        match runtime
            .execute_run_auto_retry(&run_id, &event_id, &rule, &workflow, &current)
            .await
        {
            Ok(outcome) if outcome.failed => {
                tracing::warn!(run_id, "the automatic retry failed again; not retrying further");
            }
            Ok(_) => tracing::info!(run_id, "the automatic retry succeeded"),
            Err(e) => tracing::warn!(run_id, error = %e, "the automatic retry errored"),
        }
    });
}

fn build_eval_ctx(name: &str, ext: &str, size: u64) -> EvalCtx {
    let mut ctx: EvalCtx = HashMap::new();
    ctx.insert("name".to_string(), json!(name));
    ctx.insert("ext".to_string(), json!(ext));
    ctx.insert("size_bytes".to_string(), json!(size));
    ctx
}

#[cfg(test)]
mod tests {
    use super::*;
    use draction_domain::rule::{Condition, Op, ThenAction};

    fn rule(id: &str, enabled: bool, exts: &[&str]) -> Rule {
        Rule {
            id: id.to_string(),
            name: id.to_string(),
            enabled,
            order_index: 0,
            when: Condition::Predicate {
                field: "ext".to_string(),
                op: Op::In,
                value: json!(exts),
            },
            then: ThenAction {
                workflow_id: "wf".to_string(),
            },
        }
    }

    fn ctx_for(ext: &str) -> EvalCtx {
        build_eval_ctx("a.txt", ext, 10)
    }

    #[test]
    fn concurrency_limit_clamps_to_one_through_eight() {
        for (value, expected) in [(0u32, 1), (1, 1), (4, 4), (8, 8), (9, 8), (100, 8)] {
            let settings = Settings {
                concurrency: value,
                ..Default::default()
            };
            assert_eq!(concurrency_limit(&settings), expected, "concurrency {value}");
        }
    }

    #[test]
    fn inbox_dir_adds_the_date_subfolder_only_when_enabled() {
        let root = Path::new("/tmp/custom-inbox");
        let today = Utc::now().format("%Y-%m-%d").to_string();

        assert_eq!(inbox_dir(root, true), root.join(&today));
        assert_eq!(inbox_dir(root, false), root.to_path_buf());
    }

    #[test]
    fn matched_rules_honours_the_policy() {
        let rules = vec![
            rule("r1", true, &["txt", "md"]),
            rule("r2", false, &["txt"]),
            rule("r3", true, &["txt"]),
        ];
        let ctx = ctx_for("txt");

        let first = matched_rules(&rules, &ctx, "first_match");
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].id, "r1");

        let all = matched_rules(&rules, &ctx, "all_matches");
        let ids: Vec<&str> = all.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["r1", "r3"], "disabled rules never match");

        // An unknown policy behaves like first_match.
        let unknown = matched_rules(&rules, &ctx, "whatever");
        assert_eq!(unknown.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn dir_is_writable_detects_a_read_only_directory() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        assert!(dir_is_writable(dir.path()), "a fresh temp dir is writable");

        // 0555 removes write permission for everyone. A root process bypasses
        // the check, which would make this assertion fail; the suite runs as a
        // normal user.
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
        let writable = dir_is_writable(dir.path());
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!writable, "a 0555 directory must not be writable");
    }
}
