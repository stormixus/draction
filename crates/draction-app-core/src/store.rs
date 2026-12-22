use anyhow::{Context, Result};
use draction_domain::rule::{Condition, Op, Rule, ThenAction};
use draction_domain::settings::Settings;
use draction_domain::workflow::Workflow;
use std::path::{Path, PathBuf};

const RUN_BASE_DIR_PLACEHOLDER: &str = "~/Draction";

/// Rewrite `~/Draction` (and anything below it) to the runtime's base dir.
///
/// Other `~/...` paths resolve against the real home directory, and anything
/// else is returned unchanged. Mirrors the Tauri `expand_runtime_path`.
pub fn expand_path(base_dir: &Path, path: &str) -> PathBuf {
    if path == RUN_BASE_DIR_PLACEHOLDER {
        return base_dir.to_path_buf();
    }
    if let Some(rest) = path.strip_prefix("~/Draction/") {
        return base_dir.join(rest);
    }
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(path)
}

/// Clone `workflow`, replacing every string parameter that points inside
/// `~/Draction` with the runtime's base dir.
///
/// Node parameters can nest objects and arrays, so the rewrite walks the whole
/// JSON tree. Non-string values are left untouched.
pub fn expand_workflow_params(base_dir: &Path, workflow: &Workflow) -> Workflow {
    let mut expanded = workflow.clone();
    for node in &mut expanded.nodes {
        node.params = rewrite_values(base_dir, node.params.clone());
    }
    expanded
}

fn rewrite_values(base_dir: &Path, value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) => {
            serde_json::Value::String(expand_path(base_dir, &text).to_string_lossy().into_owned())
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(|v| rewrite_values(base_dir, v)).collect())
        }
        serde_json::Value::Object(map) => {
            let rewritten = map
                .into_iter()
                .map(|(k, v)| (k, rewrite_values(base_dir, v)))
                .collect();
            serde_json::Value::Object(rewritten)
        }
        other => other,
    }
}

pub fn rules_path(base: &Path) -> PathBuf {
    base.join("rules.json")
}

pub fn workflows_path(base: &Path) -> PathBuf {
    base.join("workflows.json")
}

pub fn settings_path(base: &Path) -> PathBuf {
    base.join("settings.json")
}

/// Load rules, seeding the built-in defaults on first run.
///
/// A file that exists but cannot be parsed (empty, broken or half written)
/// must not brick the app: the built-in defaults are used instead and the
/// unreadable file is left untouched so the user's data is not destroyed.
pub async fn ensure_rules(base: &Path) -> Result<Vec<Rule>> {
    let path = rules_path(base);
    if !path.exists() {
        let defaults = default_rules();
        tokio::fs::write(&path, serde_json::to_string_pretty(&defaults)?).await?;
        return Ok(defaults);
    }

    let data = tokio::fs::read_to_string(&path).await?;
    match serde_json::from_str(&data) {
        Ok(rules) => Ok(rules),
        Err(e) => {
            tracing::warn!(
                path = %path.display(),
                error = %e,
                "rules.json is unreadable; falling back to the default rules"
            );
            Ok(default_rules())
        }
    }
}

/// Load workflows, seeding the built-in defaults on first run.
///
/// Like [`ensure_rules`], an unreadable file falls back to the defaults
/// instead of failing, and the file is left untouched.
pub async fn ensure_workflows(base: &Path) -> Result<Vec<Workflow>> {
    let path = workflows_path(base);
    if !path.exists() {
        let defaults = default_workflows();
        tokio::fs::write(&path, serde_json::to_string_pretty(&defaults)?).await?;
        return Ok(defaults);
    }

    let data = tokio::fs::read_to_string(&path).await?;
    match serde_json::from_str(&data) {
        Ok(workflows) => Ok(workflows),
        Err(e) => {
            tracing::warn!(
                path = %path.display(),
                error = %e,
                "workflows.json is unreadable; falling back to the default workflows"
            );
            Ok(default_workflows())
        }
    }
}

/// Write `rules` to rules.json through a temp file + rename so a crash cannot
/// leave a half-written file behind.
pub async fn write_rules_atomic(base: &Path, rules: &[Rule]) -> Result<()> {
    let path = rules_path(base);
    let body = serde_json::to_string_pretty(rules)?;
    atomic_write(&path, &body).await
}

/// Write `body` to `path` atomically: temp file in the same directory, then rename.
pub async fn atomic_write(path: &Path, body: &str) -> Result<()> {
    let dir = path.parent().context("path has no parent directory")?;
    tokio::fs::create_dir_all(dir).await?;

    let file_name = path
        .file_name()
        .context("path has no file name")?
        .to_string_lossy();
    let tmp = dir.join(format!(".{file_name}.tmp-{}", uuid::Uuid::new_v4().simple()));

    tokio::fs::write(&tmp, body).await?;
    match tokio::fs::rename(&tmp, path).await {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp).await;
            Err(anyhow::Error::new(e).context(format!("Replace {}", path.display())))
        }
    }
}

pub fn default_rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "rule_images_to_photos".to_string(),
            name: "Images -> Photos".to_string(),
            enabled: true,
            order_index: 0,
            when: Condition::Predicate {
                field: "ext".to_string(),
                op: Op::In,
                value: serde_json::json!([
                    "jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "tiff", "heic"
                ]),
            },
            then: ThenAction {
                workflow_id: "wf_move_to_photos".to_string(),
            },
        },
        Rule {
            id: "rule_videos_to_videos".to_string(),
            name: "Videos -> Videos".to_string(),
            enabled: true,
            order_index: 1,
            when: Condition::Predicate {
                field: "ext".to_string(),
                op: Op::In,
                value: serde_json::json!(["mp4", "mov", "avi", "mkv", "webm", "m4v"]),
            },
            then: ThenAction {
                workflow_id: "wf_move_to_videos".to_string(),
            },
        },
        Rule {
            id: "rule_docs_to_documents".to_string(),
            name: "Documents -> Documents".to_string(),
            enabled: true,
            order_index: 2,
            when: Condition::Predicate {
                field: "ext".to_string(),
                op: Op::In,
                value: serde_json::json!([
                    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv"
                ]),
            },
            then: ThenAction {
                workflow_id: "wf_move_to_documents".to_string(),
            },
        },
    ]
}

pub fn default_workflows() -> Vec<Workflow> {
    use draction_domain::workflow::WorkflowNode;
    vec![
        Workflow {
            id: "wf_move_to_photos".to_string(),
            name: "Move to Photos".to_string(),
            nodes: vec![WorkflowNode {
                id: "n1".to_string(),
                node_type: "move".to_string(),
                params: serde_json::json!({ "dest": "~/Draction/Photos" }),
            }],
            edges: vec![],
        },
        Workflow {
            id: "wf_move_to_videos".to_string(),
            name: "Move to Videos".to_string(),
            nodes: vec![WorkflowNode {
                id: "n1".to_string(),
                node_type: "move".to_string(),
                params: serde_json::json!({ "dest": "~/Draction/Videos" }),
            }],
            edges: vec![],
        },
        Workflow {
            id: "wf_move_to_documents".to_string(),
            name: "Move to Documents".to_string(),
            nodes: vec![WorkflowNode {
                id: "n1".to_string(),
                node_type: "move".to_string(),
                params: serde_json::json!({ "dest": "~/Draction/Documents" }),
            }],
            edges: vec![],
        },
    ]
}

/// Apply the undo stack limits held by the persisted settings.
pub fn undo_limits_for(settings: &Settings) -> (usize, i64) {
    (
        settings.undo_history_depth as usize,
        settings.undo_window_seconds.max(1) as i64,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_path_maps_draction_root_to_base_dir() {
        let base = Path::new("/tmp/runtime");
        assert_eq!(expand_path(base, "~/Draction"), PathBuf::from("/tmp/runtime"));
    }

    #[test]
    fn expand_path_maps_draction_children_to_base_dir() {
        let base = Path::new("/tmp/runtime");
        assert_eq!(
            expand_path(base, "~/Draction/Documents"),
            PathBuf::from("/tmp/runtime/Documents")
        );
    }

    #[test]
    fn expand_path_leaves_other_home_paths_on_the_real_home() {
        let base = Path::new("/tmp/runtime");
        if let Some(home) = dirs::home_dir() {
            assert_eq!(expand_path(base, "~/Downloads/x"), home.join("Downloads/x"));
        }
    }

    #[test]
    fn expand_path_passes_absolute_paths_through() {
        let base = Path::new("/tmp/runtime");
        assert_eq!(
            expand_path(base, "/var/folders/x"),
            PathBuf::from("/var/folders/x")
        );
    }

    #[test]
    fn expand_workflow_params_rewrites_nested_string_params() {
        let wf = Workflow {
            id: "wf".into(),
            name: "wf".into(),
            nodes: vec![draction_domain::workflow::WorkflowNode {
                id: "n1".into(),
                node_type: "move".into(),
                params: serde_json::json!({
                    "dest": "~/Draction/Documents",
                    "root": "~/Draction",
                    "keep": "~/Other",
                    "count": 3,
                    "list": ["~/Draction/Photos", "plain"],
                    "nested": { "inner": "~/Draction/Work" },
                }),
            }],
            edges: vec![],
        };

        let expanded = expand_workflow_params(Path::new("/tmp/runtime"), &wf);
        let params = &expanded.nodes[0].params;

        assert_eq!(params["dest"], serde_json::json!("/tmp/runtime/Documents"));
        assert_eq!(params["root"], serde_json::json!("/tmp/runtime"));
        assert_eq!(params["count"], serde_json::json!(3));
        assert_eq!(params["list"][0], serde_json::json!("/tmp/runtime/Photos"));
        assert_eq!(params["list"][1], serde_json::json!("plain"));
        assert_eq!(params["nested"]["inner"], serde_json::json!("/tmp/runtime/Work"));

        if let Some(home) = dirs::home_dir() {
            assert_eq!(params["keep"], serde_json::json!(home.join("Other")));
        }
    }

    #[test]
    fn expand_workflow_params_does_not_mutate_the_original() {
        let wf = Workflow {
            id: "wf".into(),
            name: "wf".into(),
            nodes: vec![draction_domain::workflow::WorkflowNode {
                id: "n1".into(),
                node_type: "move".into(),
                params: serde_json::json!({ "dest": "~/Draction/Documents" }),
            }],
            edges: vec![],
        };

        let _ = expand_workflow_params(Path::new("/tmp/runtime"), &wf);
        assert_eq!(wf.nodes[0].params["dest"], serde_json::json!("~/Draction/Documents"));
    }

    #[test]
    fn undo_limits_come_from_settings_and_ttl_never_zero() {
        let mut settings = Settings::default();
        assert_eq!(undo_limits_for(&settings), (5, 10));

        settings.undo_history_depth = 12;
        settings.undo_window_seconds = 0;
        assert_eq!(undo_limits_for(&settings), (12, 1));
    }

    #[tokio::test]
    async fn ensure_rules_seeds_defaults_then_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();

        let seeded = ensure_rules(base).await.unwrap();
        assert_eq!(seeded.len(), 3);
        assert!(rules_path(base).exists());

        let again = ensure_rules(base).await.unwrap();
        assert_eq!(again.len(), 3);
    }

    #[tokio::test]
    async fn atomic_write_replaces_existing_file_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("out.json");

        atomic_write(&target, "first").await.unwrap();
        atomic_write(&target, "second").await.unwrap();

        assert_eq!(tokio::fs::read_to_string(&target).await.unwrap(), "second");
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(leftovers, vec!["out.json".to_string()]);
    }

    #[tokio::test]
    async fn write_rules_atomic_persists_enabled_flag() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let mut rules = ensure_rules(base).await.unwrap();
        rules[0].enabled = false;

        write_rules_atomic(base, &rules).await.unwrap();

        let reloaded = ensure_rules(base).await.unwrap();
        assert!(!reloaded[0].enabled);
        assert!(reloaded[1].enabled);
    }
}
