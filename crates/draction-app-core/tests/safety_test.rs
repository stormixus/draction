//! Step 7-1 safety-gate integration tests. Each test builds a minimal runtime
//! (no API server) against a throwaway directory, so nothing touches `~/Draction`.

use draction_app_core::DractionRuntime;
use draction_app_core::store;
use draction_db::DractionDb;
use draction_domain::rule::{Condition, GroupMode, Op, Rule, ThenAction};
use draction_domain::settings::Settings;
use draction_domain::workflow::{Edge, EdgeType, Workflow, WorkflowNode};
use draction_events::EventBus;
use draction_inbox::undo::UndoStack;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use tempfile::TempDir;

/// A runtime without bootstrap: no API server, just the pieces the gate uses.
fn test_runtime(base: &Path) -> DractionRuntime {
    let db = Arc::new(DractionDb::open(&base.join("draction.db")).expect("open test db"));
    let lock_file = Arc::new(
        std::fs::File::create(base.join(".lock-test")).expect("create the test lock file"),
    );
    DractionRuntime {
        base_dir: base.to_path_buf(),
        api_port: 0,
        db,
        event_bus: Arc::new(EventBus::new(8)),
        undo_stack: Arc::new(Mutex::new(UndoStack::new())),
        auth_token: "test-token".to_string(),
        auth_token_cell: Arc::new(RwLock::new("test-token".to_string())),
        lock_file,
        confirmations: Arc::new(Mutex::new(draction_app_core::confirm::ConfirmState::default())),
        // Empty: the system-folder check treats every folder outside base_dir
        // as a system folder. The confirmation tests inject a throwaway home.
        home_dir: PathBuf::new(),
    }
}

/// A runtime plus its throwaway dir, with `allowed_path_scopes` set.
fn scoped_runtime(scopes: &[&str]) -> (TempDir, DractionRuntime, PathBuf) {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let runtime = test_runtime(&base);
    write_settings(&base, |s| {
        s.allowed_path_scopes = scopes.iter().map(|s| s.to_string()).collect();
        s.date_subfolders = false;
    });
    (tmp, runtime, base)
}

fn write_settings(base: &Path, f: impl FnOnce(&mut Settings)) {
    let mut settings = Settings::default();
    f(&mut settings);
    std::fs::write(
        base.join("settings.json"),
        serde_json::to_string_pretty(&settings).unwrap(),
    )
    .unwrap();
}

fn test_rule() -> Rule {
    Rule {
        id: "rule_test".to_string(),
        name: "test".to_string(),
        enabled: true,
        order_index: 0,
        when: Condition::Group { mode: GroupMode::All, children: vec![] },
        then: ThenAction { workflow_id: "wf_test".to_string() },
    }
}

fn node_workflow(node_type: &str, params: Value) -> Workflow {
    Workflow {
        id: "wf_test".to_string(),
        name: "test".to_string(),
        nodes: vec![WorkflowNode {
            id: "n1".to_string(),
            node_type: node_type.to_string(),
            params,
        }],
        edges: vec![],
    }
}

fn move_workflow(dest: &Path) -> Workflow {
    node_workflow("move", json!({ "dest": dest.to_string_lossy() }))
}

/// A file inside the (default) inbox, which the gate always allows.
fn inbox_file(base: &Path, name: &str) -> PathBuf {
    let inbox = base.join("Inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let p = inbox.join(name);
    std::fs::write(&p, b"x").unwrap();
    p
}

/// A file inside a folder that is not one of the scopes.
fn outside_file(base: &Path, name: &str) -> PathBuf {
    let dir = base.join("Outside");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, b"x").unwrap();
    p
}

fn error_payload(runtime: &DractionRuntime, run_id: &str) -> Value {
    let run = runtime.db.get_run(run_id).unwrap().expect("run row");
    serde_json::from_str(&run.error_json.clone().expect("error_json")).unwrap()
}

/// Append a rule that moves `.txt` files to `dest`, plus its workflow.
fn add_txt_rule_to(base: &Path, dest: &Path) {
    let mut rules: Vec<Rule> =
        serde_json::from_str(&std::fs::read_to_string(base.join("rules.json")).unwrap()).unwrap();
    rules.push(Rule {
        id: "rule_txt_to_work".to_string(),
        name: "TXT -> Work".to_string(),
        enabled: true,
        order_index: 99,
        when: Condition::Predicate {
            field: "ext".to_string(),
            op: Op::In,
            value: json!(["txt"]),
        },
        then: ThenAction { workflow_id: "wf_txt_to_work".to_string() },
    });
    std::fs::write(base.join("rules.json"), serde_json::to_string_pretty(&rules).unwrap()).unwrap();

    let mut workflows: Vec<Workflow> =
        serde_json::from_str(&std::fs::read_to_string(base.join("workflows.json")).unwrap())
            .unwrap();
    workflows.push(Workflow {
        id: "wf_txt_to_work".to_string(),
        name: "Move to Work".to_string(),
        nodes: vec![WorkflowNode {
            id: "n1".to_string(),
            node_type: "move".to_string(),
            params: json!({ "dest": dest.to_string_lossy() }),
        }],
        edges: vec![],
    });
    std::fs::write(
        base.join("workflows.json"),
        serde_json::to_string_pretty(&workflows).unwrap(),
    )
    .unwrap();
}

/// The default rules move `.txt` into `~/Draction/Documents`, which the new
/// default scopes allow, so a fresh base ingests cleanly.
#[tokio::test]
async fn default_rules_work_on_fresh_settings() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let runtime = test_runtime(&base);
    store::ensure_rules(&base).await.unwrap();
    store::ensure_workflows(&base).await.unwrap();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("notes.txt");
    std::fs::write(&src, b"hello").unwrap();

    runtime.ingest_paths(vec![src], None).await.unwrap();

    assert!(
        base.join("Documents").join("notes.txt").exists(),
        "the default move-to-Documents rule must run under the default scopes"
    );
    let runs = runtime.list_runs(10, 0).unwrap();
    assert!(runs.iter().all(|r| r.status == "completed"));
}

/// After the one-time migration replaces the old default pair, the default
/// rules still land their files.
#[tokio::test]
async fn default_rules_work_on_migrated_settings() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    // An old settings file holding exactly the old default pair.
    let mut old = json!({});
    old["allowed_path_scopes"] = json!(["~/Draction/Work", "~/Draction/Inbox"]);
    std::fs::write(
        base.join("settings.json"),
        serde_json::to_string_pretty(&old).unwrap(),
    )
    .unwrap();
    draction_app_core::safety::migrate_safety_scopes(&base).await.unwrap();

    let runtime = test_runtime(&base);
    store::ensure_rules(&base).await.unwrap();
    store::ensure_workflows(&base).await.unwrap();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("notes.txt");
    std::fs::write(&src, b"hello").unwrap();
    runtime.ingest_paths(vec![src], None).await.unwrap();

    assert!(base.join("Documents").join("notes.txt").exists());
}

/// A move whose destination is outside the scopes is blocked, the run row is a
/// normal failed SAFETY_BLOCKED row, and the source file is untouched.
#[tokio::test]
async fn a_move_outside_the_scopes_is_blocked_and_leaves_the_source() {
    let (_tmp, runtime, base) = scoped_runtime(&["~/Draction/Work"]);
    let src = inbox_file(&base, "note.txt");
    let outside = base.join("Outside");

    let outcome = runtime
        .execute_run("run_1", "evt_1", &test_rule(), &move_workflow(&outside), &src)
        .await
        .unwrap();
    assert!(outcome.failed && outcome.safety_blocked);

    let err = error_payload(&runtime, "run_1");
    assert_eq!(err["code"], "SAFETY_BLOCKED");
    assert_eq!(err["kind"], "path_scope");
    assert!(err["message"].as_str().unwrap().contains("allowed_path_scopes"));

    assert!(src.exists(), "the source must be untouched");
    assert_eq!(std::fs::read(&src).unwrap(), b"x");
    assert!(!outside.join("note.txt").exists(), "nothing may be written outside");
}

/// Every writing node type is scope-checked.
#[tokio::test]
async fn each_writing_node_type_is_scope_checked() {
    // move: destination outside
    let (_tmp, runtime, base) = scoped_runtime(&["~/Draction/Work"]);
    let src = inbox_file(&base, "move.txt");
    let wf = move_workflow(&base.join("Outside"));
    let o = runtime.execute_run("r", "e", &test_rule(), &wf, &src).await.unwrap();
    assert!(o.failed && o.safety_blocked, "move outside the scopes must be blocked");
    assert!(src.exists());

    // copy: destination outside
    let (_tmp, runtime, base) = scoped_runtime(&["~/Draction/Work"]);
    let src = inbox_file(&base, "copy.txt");
    let wf = node_workflow("copy", json!({ "dest": base.join("Outside").to_string_lossy() }));
    let o = runtime.execute_run("r", "e", &test_rule(), &wf, &src).await.unwrap();
    assert!(o.failed && o.safety_blocked, "copy outside the scopes must be blocked");
    assert!(src.exists());

    // rename: the source folder is outside, so the renamed file lands outside
    let (_tmp, runtime, base) = scoped_runtime(&["~/Draction/Work"]);
    let src = outside_file(&base, "rename.txt");
    let wf = node_workflow("rename", json!({ "pattern": "{name}.{ext}" }));
    let o = runtime.execute_run("r", "e", &test_rule(), &wf, &src).await.unwrap();
    assert!(o.failed && o.safety_blocked, "rename with an outside source must be blocked");

    // transcode: the output sits next to an outside source
    let (_tmp, runtime, base) = scoped_runtime(&["~/Draction/Work"]);
    let src = outside_file(&base, "movie.mov");
    let wf = node_workflow("transcode", json!({ "preset": "h264_720p" }));
    let o = runtime.execute_run("r", "e", &test_rule(), &wf, &src).await.unwrap();
    assert!(o.failed && o.safety_blocked, "transcode outside the scopes must be blocked");
}

/// exec, ssh and delete are blocked unless the flag is on and the type is
/// listed; once allowed, this version still cannot run them.
#[tokio::test]
async fn dangerous_nodes_are_gated_by_the_flag_and_the_list() {
    for node_type in ["exec", "ssh", "delete"] {
        let (_tmp, runtime, base) = scoped_runtime(&["~/Draction/Work"]);
        let src = inbox_file(&base, "f.txt");
        let wf = node_workflow(node_type, json!({ "command": "true" }));

        // flag off -> dangerous_node
        let o = runtime
            .execute_run("r1", "e", &test_rule(), &wf, &src)
            .await
            .unwrap();
        assert!(o.failed && o.safety_blocked, "{node_type} off must be blocked");
        let err = error_payload(&runtime, "r1");
        assert_eq!(err["kind"], "dangerous_node");
        assert_eq!(err["subject"], node_type);

        // flag on but not listed -> dangerous_node
        write_settings(&base, |s| s.dangerous_nodes_enabled = true);
        runtime
            .execute_run("r2", "e", &test_rule(), &wf, &src)
            .await
            .unwrap();
        assert_eq!(error_payload(&runtime, "r2")["kind"], "dangerous_node");

        // flag on and listed -> unsupported_node (no executor in this version)
        write_settings(&base, |s| {
            s.dangerous_nodes_enabled = true;
            s.allowed_dangerous_nodes = vec![node_type.to_string()];
        });
        runtime
            .execute_run("r3", "e", &test_rule(), &wf, &src)
            .await
            .unwrap();
        let err = error_payload(&runtime, "r3");
        assert_eq!(err["kind"], "unsupported_node");
        assert!(
            err["message"]
                .as_str()
                .unwrap()
                .contains("cannot run that node type yet"),
            "the message must say the version cannot run it: {}",
            err["message"]
        );
    }
}

/// An empty scope list allows nothing except the inbox root.
#[tokio::test]
async fn an_empty_scope_list_allows_nothing_except_the_inbox() {
    let (_tmp, runtime, base) = scoped_runtime(&[]);
    let src = inbox_file(&base, "note.txt");

    // outside the inbox -> blocked
    let wf = move_workflow(&base.join("Elsewhere"));
    let o = runtime.execute_run("r1", "e", &test_rule(), &wf, &src).await.unwrap();
    assert!(o.failed && o.safety_blocked, "an empty list must block non-inbox writes");

    // inside the inbox -> allowed
    let src2 = inbox_file(&base, "note2.txt");
    let wf2 = move_workflow(&base.join("Inbox").join("sub"));
    let o2 = runtime.execute_run("r2", "e", &test_rule(), &wf2, &src2).await.unwrap();
    assert!(!o2.failed, "the inbox root must stay writable: {:?}", o2.action);
}

/// A custom inbox location is always allowed even when it is not listed.
#[tokio::test]
async fn a_custom_inbox_is_always_allowed() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let runtime = test_runtime(&base);
    let custom_inbox = base.join("MyInbox");
    write_settings(&base, |s| {
        s.inbox_location = custom_inbox.to_string_lossy().to_string();
        s.date_subfolders = false;
        s.allowed_path_scopes = vec![];
    });

    std::fs::create_dir_all(&custom_inbox).unwrap();
    let src = custom_inbox.join("note.txt");
    std::fs::write(&src, b"x").unwrap();

    // a move inside the custom inbox is allowed
    let wf = move_workflow(&custom_inbox.join("sub"));
    let o = runtime.execute_run("r1", "e", &test_rule(), &wf, &src).await.unwrap();
    assert!(!o.failed, "the custom inbox must stay writable: {:?}", o.action);

    // a move out of it is blocked
    let src2 = custom_inbox.join("note2.txt");
    std::fs::write(&src2, b"y").unwrap();
    let wf2 = move_workflow(&base.join("Elsewhere"));
    let o2 = runtime.execute_run("r2", "e", &test_rule(), &wf2, &src2).await.unwrap();
    assert!(o2.failed && o2.safety_blocked);
}

/// A safety-blocked run is never auto-retried, even with `auto_retry` on.
#[tokio::test]
async fn a_safety_blocked_run_is_not_auto_retried() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let runtime = test_runtime(&base);
    store::ensure_rules(&base).await.unwrap();
    store::ensure_workflows(&base).await.unwrap();

    // empty scopes: the default move-to-Documents rule is blocked
    write_settings(&base, |s| {
        s.auto_retry = true;
        s.allowed_path_scopes = vec![];
        s.date_subfolders = false;
    });

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("note.txt");
    std::fs::write(&src, b"x").unwrap();
    runtime.ingest_paths(vec![src], None).await.unwrap();

    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");
    let err: Value = serde_json::from_str(&runs[0].error_json.clone().unwrap()).unwrap();
    assert_eq!(err["code"], "SAFETY_BLOCKED");

    // wait past the 2 s auto-retry delay; no retry may fire
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 1, "a safety-blocked run must not be auto-retried");
}

/// A manual retry still works once the user widens the scope.
#[tokio::test]
async fn manual_retry_works_after_widening_the_scope() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let runtime = test_runtime(&base);
    store::ensure_rules(&base).await.unwrap();
    store::ensure_workflows(&base).await.unwrap();

    write_settings(&base, |s| {
        s.allowed_path_scopes = vec![];
        s.date_subfolders = false;
    });

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("note.txt");
    std::fs::write(&src, b"x").unwrap();
    runtime.ingest_paths(vec![src], None).await.unwrap();

    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");
    let run_id = runs[0].id.clone();

    // widen the scope to include Documents, then retry by hand
    write_settings(&base, |s| s.allowed_path_scopes = vec!["~/Draction/Documents".into()]);
    let new_run_id = runtime.retry_run(&run_id).await.unwrap();
    let new_run = runtime.db.get_run(&new_run_id).unwrap().unwrap();
    assert_eq!(new_run.status, "completed");
    assert!(base.join("Documents").join("note.txt").exists());
}

/// With `all_matches`, a rule blocked by the safety gate does not stop the
/// next matching rule from running.
#[tokio::test]
async fn all_matches_continues_after_a_safety_block() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let runtime = test_runtime(&base);
    store::ensure_rules(&base).await.unwrap();
    store::ensure_workflows(&base).await.unwrap();
    add_txt_rule_to(&base, &base.join("Work"));

    // only Work is allowed: the default move-to-Documents rule is blocked
    write_settings(&base, |s| {
        s.match_policy = "all_matches".into();
        s.allowed_path_scopes = vec!["~/Draction/Work".into()];
        s.date_subfolders = false;
    });

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("note.txt");
    std::fs::write(&src, b"x").unwrap();
    runtime.ingest_paths(vec![src], None).await.unwrap();

    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 2, "both matching rules must run");
    assert_eq!(runs.iter().filter(|r| r.status == "failed").count(), 1);
    assert_eq!(runs.iter().filter(|r| r.status == "completed").count(), 1);
    assert!(
        base.join("Work").join("note.txt").exists(),
        "the allowed rule must still move the file"
    );
}

/// Step 7-1e: a node that cannot state its write targets (`write_targets`
/// error) fails the run in the preflight, before any node runs. The move node
/// before the broken copy node must therefore not move the file.
#[tokio::test]
async fn a_write_targets_error_fails_the_run_before_any_node_runs() {
    let (_tmp, runtime, base) = scoped_runtime(&["~/Draction/Work"]);
    let src = inbox_file(&base, "note.txt");
    let dest = base.join("Work");

    // move (valid dest) then copy (no dest -> write_targets error).
    let wf = Workflow {
        id: "wf_test".to_string(),
        name: "test".to_string(),
        nodes: vec![
            WorkflowNode {
                id: "n1".to_string(),
                node_type: "move".to_string(),
                params: json!({ "dest": dest.to_string_lossy() }),
            },
            WorkflowNode {
                id: "n2".to_string(),
                node_type: "copy".to_string(),
                params: json!({}),
            },
        ],
        edges: vec![Edge {
            from: "n1".to_string(),
            to: "n2".to_string(),
            edge_type: EdgeType::default(),
        }],
    };

    let outcome = runtime
        .execute_run("r1", "e1", &test_rule(), &wf, &src)
        .await
        .unwrap();
    assert!(outcome.failed);
    assert!(
        !outcome.safety_blocked,
        "a write_targets error is an ordinary workflow error, not a safety block"
    );

    // The move node must NOT have run: the file is still in the inbox.
    assert!(
        src.exists(),
        "the move node must not run when a later node fails preflight"
    );
    assert!(
        !dest.join("note.txt").exists(),
        "nothing may be written to the destination"
    );
}

/// Step 7-1f: a failure between `insert_run("running")` and the result must not
/// leave the run row in "running". A `write_targets` error in the preflight is
/// such a failure.
#[tokio::test]
async fn a_failure_between_insert_and_result_leaves_no_running_row() {
    let (_tmp, runtime, base) = scoped_runtime(&["~/Draction/Work"]);
    let src = inbox_file(&base, "note.txt");

    // A move node with no dest: write_targets errors in the preflight.
    let wf = node_workflow("move", json!({}));

    let outcome = runtime
        .execute_run("r1", "e1", &test_rule(), &wf, &src)
        .await
        .unwrap();
    assert!(outcome.failed);

    // No run row may be left "running".
    let running = runtime.db.list_runs(Some("running"), 100, 0).unwrap();
    assert!(
        running.is_empty(),
        "a failed run must not be left 'running': {:?}",
        running
    );
    let run = runtime.db.get_run("r1").unwrap().unwrap();
    assert_eq!(run.status, "failed");
}