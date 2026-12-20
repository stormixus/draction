//! Task 5 (iced-native-port queue): retry after a workflow already moved the
//! file.
//!
//! The invariants under test:
//! - A run that fails *after* a move/rename node relocated the file records the
//!   partial artifacts, and a manual retry resumes from the failed node against
//!   the file's last known location (not the gone original path).
//! - Retrying twice works (the resume is repeatable).
//! - When the user deleted the file in the meantime, the retry fails with a
//!   clear error instead of a confusing "source file not found" deep in a node.
//!
//! Every runtime here is built against a throwaway directory, so nothing
//! touches `~/Draction`.

use draction_app_core::DractionRuntime;
use draction_domain::rule::{Condition, Op, Rule, ThenAction};
use draction_domain::workflow::{Edge, Workflow, WorkflowNode};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use tempfile::TempDir;

static NEXT_PORT: AtomicU16 = AtomicU16::new(9700);

fn next_test_port() -> u16 {
    NEXT_PORT.fetch_add(1, Ordering::Relaxed)
}

async fn runtime_in(dir: &TempDir) -> DractionRuntime {
    DractionRuntime::bootstrap_with_base_and_port(dir.path().to_path_buf(), next_test_port())
        .await
        .expect("bootstrap against a temp dir must succeed")
}

/// Install a single catch-all rule bound to `workflow_id` and write `workflow`
/// to `workflows.json`, replacing the seeded defaults. Call after bootstrap.
fn install_rule_and_workflow(base: &Path, workflow_id: &str, workflow: Workflow) {
    let rule = Rule {
        id: "rule_all".into(),
        name: "all".into(),
        enabled: true,
        order_index: 0,
        when: Condition::Group {
            mode: draction_domain::rule::GroupMode::All,
            children: vec![],
        },
        then: ThenAction {
            workflow_id: workflow_id.into(),
        },
    };
    std::fs::write(
        base.join("rules.json"),
        serde_json::to_string_pretty(&vec![rule]).unwrap(),
    )
    .unwrap();
    std::fs::write(
        base.join("workflows.json"),
        serde_json::to_string_pretty(&vec![workflow]).unwrap(),
    )
    .unwrap();
}

fn move_node(id: &str, dest: &Path) -> WorkflowNode {
    WorkflowNode {
        id: id.into(),
        node_type: "move".into(),
        params: serde_json::json!({ "dest": dest.to_string_lossy() }),
    }
}

fn rename_node(id: &str, pattern: &str) -> WorkflowNode {
    WorkflowNode {
        id: id.into(),
        node_type: "rename".into(),
        params: serde_json::json!({ "pattern": pattern }),
    }
}

fn failing_node(id: &str) -> WorkflowNode {
    WorkflowNode {
        id: id.into(),
        node_type: "does_not_exist".into(),
        params: serde_json::json!({}),
    }
}

fn edge(from: &str, to: &str) -> Edge {
    Edge {
        from: from.into(),
        to: to.into(),
        edge_type: Default::default(),
    }
}

/// Fail after move: a move node succeeds, then a later node fails. The run is
/// failed, the file survives at the moved location, and the run row records the
/// partial artifact pointing at it.
#[tokio::test]
async fn fail_after_move_records_the_moved_location() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let work = base.join("Work");
    std::fs::create_dir_all(&work).unwrap();

    let runtime = runtime_in(&tmp).await;
    let wf = Workflow {
        id: "wf_test".into(),
        name: "test".into(),
        nodes: vec![move_node("n1", &work), failing_node("n2")],
        edges: vec![edge("n1", "n2")],
    };
    install_rule_and_workflow(&base, "wf_test", wf);

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("move_me.txt");
    std::fs::write(&src, b"retry-payload").unwrap();
    runtime.ingest_paths(vec![src], None).await.unwrap();

    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");

    // The run row must record the moved file as a partial artifact.
    let artifacts: Vec<serde_json::Value> = serde_json::from_str(
        runs[0].artifacts_json.as_deref().unwrap_or("[]"),
    )
    .unwrap();
    assert!(
        !artifacts.is_empty(),
        "a failed run must record its partial artifacts"
    );
    let recorded = artifacts.iter().rev().find_map(|a| a.get("path")).and_then(|p| p.as_str());
    assert!(
        recorded.is_some_and(|p| p.starts_with(work.to_string_lossy().as_ref())),
        "the partial artifact must point at the moved location, got {recorded:?}"
    );

    // The file survived at the moved location.
    let moved = std::fs::read_dir(&work)
        .unwrap()
        .flatten()
        .find(|e| e.path().is_file())
        .expect("the moved file must exist");
    assert_eq!(std::fs::read(moved.path()).unwrap(), b"retry-payload");
}

/// Fail after rename: a rename node succeeds, then a later node fails. The run
/// records the renamed location and a manual retry resumes from the failed node
/// against it (the rename is not re-run, so the file keeps its new name).
#[tokio::test]
async fn fail_after_rename_retry_resumes_from_the_failed_node() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let runtime = runtime_in(&tmp).await;
    // Rename in place to a fixed new name, then fail.
    let wf = Workflow {
        id: "wf_test".into(),
        name: "test".into(),
        nodes: vec![rename_node("n1", "renamed_{name}.{ext}"), failing_node("n2")],
        edges: vec![edge("n1", "n2")],
    };
    install_rule_and_workflow(&base, "wf_test", wf);

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("doc.txt");
    std::fs::write(&src, b"payload").unwrap();
    runtime.ingest_paths(vec![src], None).await.unwrap();

    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");

    // Retry: it must resume from the failed node (n2), not re-run the rename.
    // The rename node is skipped, so the file keeps its renamed location and
    // the retry fails again at n2 (still a deterministic failure) rather than
    // erroring on a missing source.
    let retry = runtime.retry_run(&runs[0].id).await;
    assert!(
        retry.is_ok(),
        "retry must resume from the failed node, not fail on the moved file: {retry:?}"
    );

    let all = runtime.list_runs(10, 0).unwrap();
    assert_eq!(all.len(), 2, "the retry adds a new run row");
    let retried = all.iter().find(|r| r.id != runs[0].id).unwrap();
    assert_eq!(retried.status, "failed", "the retry fails again at n2");
}

/// Retry twice: the resume is repeatable. Each retry adds a run row and the
/// file survives the whole sequence.
#[tokio::test]
async fn retry_twice_is_repeatable() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let work = base.join("Work");
    std::fs::create_dir_all(&work).unwrap();

    let runtime = runtime_in(&tmp).await;
    let wf = Workflow {
        id: "wf_test".into(),
        name: "test".into(),
        nodes: vec![move_node("n1", &work), failing_node("n2")],
        edges: vec![edge("n1", "n2")],
    };
    install_rule_and_workflow(&base, "wf_test", wf);

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("twice.txt");
    std::fs::write(&src, b"twice-payload").unwrap();
    runtime.ingest_paths(vec![src], None).await.unwrap();

    let first = runtime.list_runs(10, 0).unwrap().remove(0);
    assert_eq!(first.status, "failed");

    let second_id = runtime.retry_run(&first.id).await.unwrap();
    let third_id = runtime.retry_run(&second_id).await.unwrap();

    let all = runtime.list_runs(10, 0).unwrap();
    assert_eq!(all.len(), 3, "two retries add two run rows");
    assert!(all.iter().any(|r| r.id == second_id));
    assert!(all.iter().any(|r| r.id == third_id));

    // The file survived all three runs at the moved location.
    let survived = std::fs::read_dir(&work)
        .unwrap()
        .flatten()
        .any(|e| {
            let p = e.path();
            p.is_file() && std::fs::read(&p).map(|b| b == b"twice-payload").unwrap_or(false)
        });
    assert!(survived, "the file must survive repeated retries");
}

/// File deleted by the user meanwhile: when the file is gone before the retry,
/// the retry reports a clear error naming the missing location.
#[tokio::test]
async fn retry_after_user_deleted_the_file_reports_clearly() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let work = base.join("Work");
    std::fs::create_dir_all(&work).unwrap();

    let runtime = runtime_in(&tmp).await;
    let wf = Workflow {
        id: "wf_test".into(),
        name: "test".into(),
        nodes: vec![move_node("n1", &work), failing_node("n2")],
        edges: vec![edge("n1", "n2")],
    };
    install_rule_and_workflow(&base, "wf_test", wf);

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("vanish.txt");
    std::fs::write(&src, b"gone-soon").unwrap();
    runtime.ingest_paths(vec![src], None).await.unwrap();

    let run = runtime.list_runs(10, 0).unwrap().remove(0);
    assert_eq!(run.status, "failed");

    // The user deletes the moved file before retrying.
    for entry in std::fs::read_dir(&work).unwrap().flatten() {
        if entry.path().is_file() {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }

    let err = runtime.retry_run(&run.id).await.unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("no longer exists"),
        "a clear error must name the missing file, got: {msg}"
    );
}