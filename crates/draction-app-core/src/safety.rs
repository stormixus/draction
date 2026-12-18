//! Safety settings enforcement (step 7-1).
//!
//! Two rules are enforced before any workflow node runs:
//! 1. **Path scopes** — every file a node writes, moves or renames must land
//!    inside `Settings::allowed_path_scopes` (or the active Inbox root, which
//!    the app always manages). See [`paths`] for the resolution rules.
//! 2. **Dangerous nodes** — `exec`, `ssh` and `delete` need
//!    `dangerous_nodes_enabled` plus an entry in `allowed_dangerous_nodes`,
//!    and this version ships no executor for them anyway.
//!
//! A blocked run is a normal `failed` run row carrying a `SAFETY_BLOCKED`
//! error payload; it is never auto-retried, but a manual retry works once the
//! user widens the setting.

use anyhow::Result;
use draction_domain::settings::Settings;
use draction_domain::workflow::Workflow;
use draction_engine::node_registry::{NodeContext, NodeExecutor};
use draction_engine::workflow_engine::WriteGuard;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

use crate::store;

mod paths;
pub use paths::{ScopeSet, build_scope_set, resolve_for_compare};

/// Node types that are dangerous and need an explicit opt-in. This version
/// ships no executor for any of them.
pub const DANGEROUS_NODE_TYPES: [&str; 3] = ["exec", "ssh", "delete"];

/// Error code recorded on a run the safety gate blocked.
pub const SAFETY_BLOCKED_CODE: &str = "SAFETY_BLOCKED";

/// Marker file recording that the one-time path-scope migration ran. It lives
/// outside `settings.json` so a Tauri UI round trip (which only knows the
/// typed fields) cannot drop it.
const MIGRATION_MARKER: &str = ".safety-scopes-migrated";

/// The old default scope pair, matched in any order by the migration.
const OLD_DEFAULT_SCOPES: [&str; 2] = ["~/Draction/Inbox", "~/Draction/Work"];

/// Why the safety gate blocked a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyBlockKind {
    PathScope,
    DangerousNode,
    UnsupportedNode,
}

impl SafetyBlockKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SafetyBlockKind::PathScope => "path_scope",
            SafetyBlockKind::DangerousNode => "dangerous_node",
            SafetyBlockKind::UnsupportedNode => "unsupported_node",
        }
    }
}

/// A blocked run: the kind, the subject (a path or a node type) and a readable
/// English message naming the setting that would allow it.
#[derive(Debug, Clone)]
pub struct SafetyBlock {
    pub kind: SafetyBlockKind,
    pub subject: String,
    pub message: String,
}

impl SafetyBlock {
    fn path_scope(subject: String, message: String) -> Self {
        Self { kind: SafetyBlockKind::PathScope, subject, message }
    }
    fn dangerous_node(subject: String, message: String) -> Self {
        Self { kind: SafetyBlockKind::DangerousNode, subject, message }
    }
    fn unsupported_node(subject: String, message: String) -> Self {
        Self { kind: SafetyBlockKind::UnsupportedNode, subject, message }
    }

    /// The `error_json` payload stored on the run row and sent with RUN_FAILED.
    pub fn error_payload(&self) -> Value {
        json!({
            "code": SAFETY_BLOCKED_CODE,
            "kind": self.kind.as_str(),
            "subject": self.subject,
            "message": self.message,
            "retryable": false,
        })
    }
}

impl std::fmt::Display for SafetyBlock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for SafetyBlock {}

/// One-time migration of the saved path scopes (step 7-1).
///
/// If `settings.json` exists, parses, and holds exactly the old default pair
/// (any order), replace it with the new defaults. The migration is recorded in
/// a marker file so it never runs again — **including on a fresh base**, where
/// `settings.json` does not exist yet and `Settings::load` seeds the new
/// defaults. Without that marker a user who later removes the three added
/// folders on purpose (landing back on the old pair) would have them silently
/// re-added on the next start. Custom lists are never touched, and an
/// unparseable file is never overwritten (and is not marked, so a repaired
/// file can still be migrated).
pub async fn migrate_safety_scopes(base_dir: &Path) -> Result<()> {
    let marker = base_dir.join(MIGRATION_MARKER);
    if marker.exists() {
        return Ok(());
    }
    let path = store::settings_path(base_dir);
    if path.exists() {
        let raw = tokio::fs::read_to_string(&path).await?;
        let Ok(mut value) = serde_json::from_str::<Value>(&raw) else {
            return Ok(()); // unparseable: never overwrite, and do not mark
        };
        if is_old_default_scopes(&value) {
            value["allowed_path_scopes"] = json!(Settings::default().allowed_path_scopes);
            let body = serde_json::to_string_pretty(&value)?;
            store::atomic_write(&path, &body).await?;
        }
    }
    tokio::fs::write(&marker, "1\n").await?;
    Ok(())
}

/// True when `allowed_path_scopes` is exactly the old default pair (any order).
fn is_old_default_scopes(value: &Value) -> bool {
    let Some(arr) = value.get("allowed_path_scopes").and_then(|v| v.as_array()) else {
        return false;
    };
    if arr.len() != OLD_DEFAULT_SCOPES.len() {
        return false;
    }
    let items: Vec<&str> = arr.iter().filter_map(|v| v.as_str()).collect();
    if items.len() != arr.len() {
        return false; // a non-string slipped in
    }
    OLD_DEFAULT_SCOPES.iter().all(|old| items.contains(old))
}

/// The safety preflight: check every node of `workflow` before any runs, so a
/// blocked workflow has changed nothing. Returns the first block, or `None`
/// when the workflow is allowed. A `write_targets` error (a node that cannot
/// even state its write targets) is returned as `Err`, which the caller turns
/// into an ordinary failed run before any node executes.
pub fn check_workflow(
    workflow: &Workflow,
    work_dir: &Path,
    settings: &Settings,
    scopes: &ScopeSet,
) -> Result<Option<SafetyBlock>> {
    // 1. Dangerous / unsupported nodes.
    for node in &workflow.nodes {
        if !DANGEROUS_NODE_TYPES.contains(&node.node_type.as_str()) {
            continue;
        }
        if !settings.dangerous_nodes_enabled {
            return Ok(Some(SafetyBlock::dangerous_node(
                node.node_type.clone(),
                format!(
                    "The '{}' node is dangerous and dangerous nodes are disabled. \
                     Turn on 'dangerous_nodes_enabled' in Settings > Safety to allow it.",
                    node.node_type
                ),
            )));
        }
        if !settings.allowed_dangerous_nodes.iter().any(|n| n == &node.node_type) {
            return Ok(Some(SafetyBlock::dangerous_node(
                node.node_type.clone(),
                format!(
                    "The '{}' node is not listed in allowed_dangerous_nodes. \
                     Add it in Settings > Safety to allow it.",
                    node.node_type
                ),
            )));
        }
        // Allowed by settings, but this version ships no executor for it.
        return Ok(Some(SafetyBlock::unsupported_node(
            node.node_type.clone(),
            format!(
                "The '{}' node is allowed, but this version cannot run that node type yet.",
                node.node_type
            ),
        )));
    }

    // 2. Path scopes for every writing node.
    let ctx = NodeContext {
        run_id: String::new(),
        event_id: String::new(),
        work_dir: work_dir.to_string_lossy().into_owned(),
    };
    let registry = draction_engine::default_registry();
    for node in &workflow.nodes {
        let Ok(executor) = registry.get(&node.node_type) else {
            continue; // unknown types fail in the engine with their own error
        };
        if let Err(e) = check_node_writes(&node.node_type, executor, &ctx, &node.params, scopes)
        {
            // A SafetyBlock is a scope violation; anything else (a
            // write_targets error) fails the run as an ordinary workflow error.
            return match e.downcast::<SafetyBlock>() {
                Ok(block) => Ok(Some(block)),
                Err(e) => Err(e),
            };
        }
    }
    Ok(None)
}

/// Check one node's write targets (and, for move/rename, its source folder)
/// against the allowed scopes. Returns `Err(SafetyBlock)` for a scope
/// violation; a `write_targets` error is propagated as-is so the run fails
/// before any node runs (step 7-1b).
fn check_node_writes(
    node_type: &str,
    executor: &dyn NodeExecutor,
    ctx: &NodeContext,
    params: &Value,
    scopes: &ScopeSet,
) -> Result<()> {
    // move and rename remove the source, so its folder must be allowed too.
    if (node_type == "move" || node_type == "rename")
        && let Some(folder) = Path::new(&ctx.work_dir).parent()
        && !scopes.contains(folder)
    {
        return Err(anyhow::Error::new(SafetyBlock::path_scope(
            folder.to_string_lossy().into_owned(),
            format!(
                "The '{}' node removes the source file, but its folder is outside \
                 allowed_path_scopes. Add it in Settings > Safety to allow it.",
                node_type
            ),
        )));
    }
    // A write_targets error fails the run before any node runs.
    let targets = executor.write_targets(ctx, params)?;
    for target in targets {
        if !scopes.contains(&target) {
            return Err(anyhow::Error::new(SafetyBlock::path_scope(
                target.to_string_lossy().into_owned(),
                format!(
                    "The '{}' node would write to {}, which is outside \
                     allowed_path_scopes. Add the destination in Settings > Safety.",
                    node_type,
                    target.to_string_lossy()
                ),
            )));
        }
    }
    Ok(())
}

/// Build the engine write guard: re-check each node's write targets (and the
/// move/rename source folder) directly before the node runs, for targets only
/// knowable during the run.
pub fn write_guard(scopes: ScopeSet) -> WriteGuard {
    Arc::new(move |executor, ctx, params| {
        check_node_writes(executor.kind(), executor, ctx, params, &scopes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_settings(base: &Path, scopes: Value) {
        let mut value = json!({ "theme": "light" });
        value["allowed_path_scopes"] = scopes;
        std::fs::write(
            base.join("settings.json"),
            serde_json::to_string_pretty(&value).unwrap(),
        )
        .unwrap();
    }

    fn read_scopes(base: &Path) -> Vec<String> {
        let value: Value =
            serde_json::from_str(&std::fs::read_to_string(base.join("settings.json")).unwrap())
                .unwrap();
        value["allowed_path_scopes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    }

    #[tokio::test]
    async fn migration_replaces_the_old_default_pair_in_any_order() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        write_settings(base, json!(["~/Draction/Work", "~/Draction/Inbox"]));

        migrate_safety_scopes(base).await.unwrap();

        assert_eq!(read_scopes(base), Settings::default().allowed_path_scopes);
        assert!(base.join(MIGRATION_MARKER).exists(), "the marker records the run");
    }

    #[tokio::test]
    async fn migration_leaves_a_custom_list_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        write_settings(base, json!(["~/Draction/Work", "~/Custom"]));

        migrate_safety_scopes(base).await.unwrap();

        assert_eq!(read_scopes(base), vec!["~/Draction/Work", "~/Custom"]);
    }

    #[tokio::test]
    async fn migration_runs_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        write_settings(base, json!(["~/Draction/Inbox", "~/Draction/Work"]));

        migrate_safety_scopes(base).await.unwrap();
        // The user later removes the three added folders on purpose, landing
        // back on the old pair; the marker must keep the migration away.
        write_settings(base, json!(["~/Draction/Inbox", "~/Draction/Work"]));
        migrate_safety_scopes(base).await.unwrap();

        assert_eq!(
            read_scopes(base),
            vec!["~/Draction/Inbox", "~/Draction/Work"],
            "the user's choice survives the one-time migration"
        );
    }

    /// A fresh base (no `settings.json` yet) must still record the marker, so a
    /// user who later removes the three added folders on purpose is not
    /// silently re-migrated on the next start.
    #[tokio::test]
    async fn migration_marks_a_fresh_base_so_later_edits_survive() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();

        // Fresh base: no settings.json exists yet.
        migrate_safety_scopes(base).await.unwrap();
        assert!(
            base.join(MIGRATION_MARKER).exists(),
            "a fresh base must still record the marker"
        );

        // The user later removes the three added folders on purpose, landing
        // back on exactly the old pair.
        write_settings(base, json!(["~/Draction/Inbox", "~/Draction/Work"]));
        migrate_safety_scopes(base).await.unwrap();

        assert_eq!(
            read_scopes(base),
            vec!["~/Draction/Inbox", "~/Draction/Work"],
            "the user's choice survives the one-time migration"
        );
    }

    #[tokio::test]
    async fn migration_never_overwrites_an_unparseable_file() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        std::fs::write(base.join("settings.json"), "{ not json").unwrap();

        migrate_safety_scopes(base).await.unwrap();

        assert_eq!(std::fs::read_to_string(base.join("settings.json")).unwrap(), "{ not json");
        assert!(!base.join(MIGRATION_MARKER).exists());
    }

    #[test]
    fn old_default_detection_matches_only_the_exact_pair() {
        assert!(is_old_default_scopes(&json!(
            { "allowed_path_scopes": ["~/Draction/Inbox", "~/Draction/Work"] }
        )));
        assert!(is_old_default_scopes(&json!(
            { "allowed_path_scopes": ["~/Draction/Work", "~/Draction/Inbox"] }
        )));
        assert!(!is_old_default_scopes(&json!({ "allowed_path_scopes": ["~/Draction/Inbox"] })));
        assert!(!is_old_default_scopes(&json!(
            { "allowed_path_scopes": ["~/Draction/Inbox", "~/Draction/Work", "~/X"] }
        )));
        assert!(!is_old_default_scopes(&json!(
            { "allowed_path_scopes": ["~/Draction/Inbox", "~/Draction/Inbox"] }
        )));
        assert!(!is_old_default_scopes(&json!({})));
    }
}