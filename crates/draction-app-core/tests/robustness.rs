//! Step 9-6 robustness tests for the embeddable core.
//!
//! The invariants under test: a large batch survives at any concurrency in
//! both copy and move mode, awkward on-disk states (broken settings/rules/
//! workflows, symlink loops, concurrent drops of one file) never crash the
//! runtime, undo copes with moved/renamed/deleted/changed files and double
//! undo, and a restart recovers pending runs and confirmations cleanly.
//!
//! Every runtime here is built against a throwaway directory, so nothing
//! touches `~/Draction`.

use draction_app_core::confirm::ConfirmState;
use draction_app_core::DractionRuntime;
use draction_db::DractionDb;
use draction_domain::settings::Settings;
use draction_events::EventBus;
use draction_inbox::undo::{UndoEntry, UndoStack};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tempfile::TempDir;

/// Distinct starting ports keep parallel bootstraps from colliding.
static NEXT_PORT: AtomicU16 = AtomicU16::new(9600);

fn next_test_port() -> u16 {
    NEXT_PORT.fetch_add(1, Ordering::Relaxed)
}

/// A lightweight runtime (no API server, no watcher) against a throwaway
/// directory, with `rules.json`/`workflows.json` emptied so no seeded rule
/// interferes and `date_subfolders` off so the inbox path is stable.
fn robust_runtime(apply: impl FnOnce(&mut Settings)) -> (TempDir, DractionRuntime, PathBuf) {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let base = tmp.path().join("base");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&base).unwrap();

    let db = Arc::new(DractionDb::open(&base.join("draction.db")).expect("open test db"));
    let lock_file = Arc::new(std::fs::File::create(base.join(".lock-test")).expect("lock file"));
    let runtime = DractionRuntime {
        base_dir: base.clone(),
        api_port: 0,
        db,
        event_bus: Arc::new(EventBus::new(256)),
        undo_stack: Arc::new(Mutex::new(UndoStack::new())),
        auth_token: "test-token".to_string(),
        auth_token_cell: Arc::new(RwLock::new("test-token".to_string())),
        lock_file,
        confirmations: Arc::new(Mutex::new(ConfirmState::default())),
        home_dir: home.clone(),
    };

    let mut settings = Settings {
        date_subfolders: false,
        ..Default::default()
    };
    apply(&mut settings);
    std::fs::write(
        base.join("settings.json"),
        serde_json::to_string_pretty(&settings).unwrap(),
    )
    .unwrap();
    std::fs::write(base.join("rules.json"), "[]").unwrap();
    std::fs::write(base.join("workflows.json"), "[]").unwrap();

    (tmp, runtime, base)
}

/// Every regular file under `root`, mapped to its contents.
fn read_tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut map = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                let bytes = std::fs::read(&path).unwrap();
                map.insert(path, bytes);
            }
        }
    }
    map
}

/// Poll `pending_confirmations()` until it holds `count` entries.
async fn wait_for_confirmations(
    runtime: &DractionRuntime,
    count: usize,
) -> Vec<draction_app_core::PendingConfirmation> {
    for _ in 0..200_000 {
        let pending = runtime.pending_confirmations();
        if pending.len() >= count {
            return pending;
        }
        tokio::task::yield_now().await;
    }
    panic!("no confirmation appeared after 200000 rounds");
}

// ---------------------------------------------------------------------------
// 1000 files in one call, concurrency 1 and 8, copy and move mode.
// ---------------------------------------------------------------------------

/// Ingest 1000 uniquely-contented files in one call and assert every content
/// survives exactly once. The batch is over the confirmation threshold, so a
/// resolver task approves it (the task's "after an approved confirmation").
async fn thousand_files(concurrency: u32, delete_source: bool) {
    let (_tmp, runtime, base) = robust_runtime(|s| {
        s.concurrency = concurrency;
        s.delete_source_after_ingest = delete_source;
    });
    runtime.enable_confirmations();

    let src_dir = TempDir::new().unwrap();
    let mut paths = Vec::new();
    for i in 0..1000u32 {
        let file = src_dir.path().join(format!("f{i:04}.txt"));
        std::fs::write(&file, format!("content-{i:04}")).unwrap();
        paths.push(file);
    }

    let resolver_runtime = runtime.clone();
    let resolver = tokio::spawn(async move {
        let pending = wait_for_confirmations(&resolver_runtime, 1).await;
        assert_eq!(
            pending[0].kind,
            draction_app_core::confirm::ConfirmationKind::BatchIngest
        );
        assert_eq!(pending[0].file_count, Some(1000));
        resolver_runtime.resolve_confirmation(&pending[0].id, true);
    });

    let results = runtime.ingest_paths(paths, None).await.unwrap();
    resolver.await.unwrap();

    assert_eq!(results.len(), 1000, "every file must be ingested");

    let mut found = BTreeMap::<Vec<u8>, usize>::new();
    for (_, bytes) in read_tree(&base) {
        *found.entry(bytes).or_insert(0) += 1;
    }
    for i in 0..1000u32 {
        let content = format!("content-{i:04}").into_bytes();
        assert_eq!(
            found.get(&content).copied().unwrap_or(0),
            1,
            "content {i:04} must exist exactly once (concurrency={concurrency}, \
             delete_source={delete_source})"
        );
    }
}

#[tokio::test]
async fn thousand_files_concurrency_1_copy_mode() {
    thousand_files(1, false).await;
}

#[tokio::test]
async fn thousand_files_concurrency_8_copy_mode() {
    thousand_files(8, false).await;
}

#[tokio::test]
async fn thousand_files_concurrency_1_move_mode() {
    thousand_files(1, true).await;
}

#[tokio::test]
async fn thousand_files_concurrency_8_move_mode() {
    thousand_files(8, true).await;
}

// ---------------------------------------------------------------------------
// Zero-byte files in move mode.
// ---------------------------------------------------------------------------

/// A zero-byte file in move mode is a real move like any other: the source goes
/// away and the empty file rests in the inbox. The `src_size > 0` guard used to
/// keep the source, which contradicted `delete_source_after_ingest`.
#[tokio::test]
async fn zero_byte_file_in_move_mode_removes_the_source() {
    let (_tmp, runtime, base) = robust_runtime(|s| {
        s.delete_source_after_ingest = true;
    });

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("empty.txt");
    std::fs::write(&src, b"").unwrap();

    let results = runtime.ingest_paths(vec![src.clone()], None).await.unwrap();
    assert_eq!(results.len(), 1);

    assert!(
        !src.exists(),
        "move mode must remove a zero-byte source like any other file"
    );
    let inbox = base.join("Inbox");
    assert!(
        read_tree(&inbox).values().any(|bytes| bytes.is_empty()),
        "the empty file must rest in the inbox"
    );
}

// ---------------------------------------------------------------------------
// Two ingests of the same file at once.
// ---------------------------------------------------------------------------

/// Two concurrent `ingest_paths` calls for one file: at least one must succeed
/// and the content must survive; a lost race may fail cleanly but never
/// corrupt or lose the file.
#[tokio::test]
async fn two_concurrent_ingests_of_one_file_keep_the_content() {
    let (_tmp, runtime, base) = robust_runtime(|s| {
        s.delete_source_after_ingest = true;
        s.concurrency = 4;
    });

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("same.txt");
    std::fs::write(&src, b"payload").unwrap();

    let runtime_a = runtime.clone();
    let runtime_b = runtime.clone();
    let (res_a, res_b) = tokio::join!(
        runtime_a.ingest_paths(vec![src.clone()], None),
        runtime_b.ingest_paths(vec![src.clone()], None),
    );

    assert!(
        res_a.is_ok() || res_b.is_ok(),
        "at least one ingest must succeed: {res_a:?} / {res_b:?}"
    );

    let survived = read_tree(&base).values().any(|bytes| bytes == b"payload");
    assert!(survived, "the file content must survive a concurrent drop");
}

// ---------------------------------------------------------------------------
// Broken settings / rules / workflows files.
// ---------------------------------------------------------------------------

/// An empty or broken settings.json falls back to the defaults instead of
/// failing the load.
#[tokio::test]
async fn broken_settings_file_falls_back_to_defaults() {
    for body in ["", "{ not json", "{\"concurrency\": "] {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("settings.json"), body).unwrap();
        let settings = Settings::load(tmp.path()).await.unwrap();
        assert_eq!(
            settings.concurrency,
            Settings::default().concurrency,
            "settings body {body:?} must fall back to defaults"
        );
    }
}

/// A broken or half-written rules.json / workflows.json must not brick the
/// runtime: bootstrap succeeds and the built-in defaults are used.
#[tokio::test]
async fn broken_rules_and_workflows_do_not_block_bootstrap() {
    let tmp = TempDir::new().unwrap();
    std::fs::write(tmp.path().join("rules.json"), "{ half written").unwrap();
    std::fs::write(tmp.path().join("workflows.json"), "").unwrap();

    let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), next_test_port())
        .await
        .expect("bootstrap must survive broken rules/workflows files");

    let rules = draction_app_core::store::ensure_rules(&runtime.base_dir)
        .await
        .unwrap();
    let workflows = draction_app_core::store::ensure_workflows(&runtime.base_dir)
        .await
        .unwrap();
    assert_eq!(rules.len(), 3, "the default rules must be used");
    assert_eq!(workflows.len(), 3, "the default workflows must be used");
}

// ---------------------------------------------------------------------------
// Undo after move, rename, deleted file, changed file, and twice.
// ---------------------------------------------------------------------------

fn push_undo(runtime: &DractionRuntime, event_id: &str, src: &Path, dst: &Path, is_copy: bool) {
    let mut stack = runtime.undo_stack.lock().unwrap();
    stack.push(UndoEntry {
        event_id: event_id.to_string(),
        src_path: src.to_string_lossy().into_owned(),
        dst_path: dst.to_string_lossy().into_owned(),
        is_copy,
        created_at: chrono::Utc::now(),
    });
}

/// Undo of a move ingest restores the file to its original location.
#[tokio::test]
async fn undo_after_move_restores_the_file() {
    let (_tmp, runtime, base) = robust_runtime(|_| {});
    let src = base.join("original").join("file.txt");
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    let inbox = base.join("Inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let dst = inbox.join("file.txt");
    std::fs::write(&dst, b"payload").unwrap();

    push_undo(&runtime, "evt_move", &src, &dst, false);
    let result = runtime.undo_event("evt_move").await.unwrap();

    assert!(result.restored);
    assert_eq!(std::fs::read(&src).unwrap(), b"payload");
    assert!(!dst.exists(), "the inbox copy must be consumed");
}

/// Undo after a workflow renamed the file: the undo entry was re-pointed at the
/// new name, and undo restores from there.
#[tokio::test]
async fn undo_after_rename_restores_from_the_new_location() {
    let (_tmp, runtime, base) = robust_runtime(|_| {});
    let src = base.join("original").join("file.txt");
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    let inbox = base.join("Inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let renamed = inbox.join("renamed.txt");
    std::fs::write(&renamed, b"payload").unwrap();

    push_undo(&runtime, "evt_rename", &src, &inbox.join("file.txt"), false);
    {
        let mut stack = runtime.undo_stack.lock().unwrap();
        assert!(stack.update_dst("evt_rename", &renamed.to_string_lossy()));
    }

    let result = runtime.undo_event("evt_rename").await.unwrap();
    assert!(result.restored);
    assert_eq!(std::fs::read(&src).unwrap(), b"payload");
    assert!(!renamed.exists());
}

/// Undo of an ingest whose file was deleted in the meantime fails clearly and
/// leaves nothing behind.
#[tokio::test]
async fn undo_after_the_file_was_deleted_fails_clearly() {
    let (_tmp, runtime, base) = robust_runtime(|_| {});
    let src = base.join("original").join("file.txt");
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    let dst = base.join("Inbox").join("gone.txt");
    std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
    // The destination was deleted; do not create it.

    push_undo(&runtime, "evt_gone", &src, &dst, false);
    let result = runtime.undo_event("evt_gone").await;

    assert!(result.is_err(), "undo of a deleted file must fail");
    assert!(!src.exists(), "a failed undo must not create the original");
}

/// Undo of an ingest whose file was changed after ingesting still restores the
/// (changed) file to its original location.
#[tokio::test]
async fn undo_after_the_file_was_changed_restores_the_changed_file() {
    let (_tmp, runtime, base) = robust_runtime(|_| {});
    let src = base.join("original").join("file.txt");
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    let inbox = base.join("Inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let dst = inbox.join("file.txt");
    std::fs::write(&dst, b"original").unwrap();

    push_undo(&runtime, "evt_changed", &src, &dst, false);
    // The user edits the ingested file before undoing.
    std::fs::write(&dst, b"changed content").unwrap();

    let result = runtime.undo_event("evt_changed").await.unwrap();
    assert!(result.restored);
    assert_eq!(std::fs::read(&src).unwrap(), b"changed content");
}

/// Undoing twice: the first undo consumes the entry, the second fails.
#[tokio::test]
async fn undo_twice_fails_the_second_time() {
    let (_tmp, runtime, base) = robust_runtime(|_| {});
    let src = base.join("original").join("file.txt");
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    let inbox = base.join("Inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let dst = inbox.join("file.txt");
    std::fs::write(&dst, b"payload").unwrap();

    push_undo(&runtime, "evt_twice", &src, &dst, false);
    runtime.undo_event("evt_twice").await.unwrap();
    let second = runtime.undo_event("evt_twice").await;

    assert!(second.is_err(), "the second undo must fail");
    assert_eq!(std::fs::read(&src).unwrap(), b"payload");
}

// ---------------------------------------------------------------------------
// Restart while a run or a confirmation is pending.
// ---------------------------------------------------------------------------

/// A run left in `running` by a crash is marked `failed` when the next
/// instance boots.
#[tokio::test]
async fn restart_marks_a_pending_run_as_failed() {
    let tmp = TempDir::new().unwrap();
    {
        let db = DractionDb::open(&tmp.path().join("draction.db")).unwrap();
        db.insert_event("evt_1", &chrono::Utc::now().to_rfc3339(), "{}", "[]")
            .unwrap();
        db.insert_run(
            "run_1",
            "evt_1",
            "rule_1",
            "wf_1",
            "running",
            &chrono::Utc::now().to_rfc3339(),
        )
        .unwrap();
    }

    let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), next_test_port())
        .await
        .unwrap();
    let run = runtime.db.get_run("run_1").unwrap().unwrap();
    assert_eq!(run.status, "failed", "a crashed run must be marked failed");
}

/// Confirmations live only in memory: a fresh instance starts with none
/// pending, so a restart never leaves a confirmation stuck.
#[tokio::test]
async fn restart_starts_with_no_pending_confirmations() {
    let (_tmp, runtime, _base) = robust_runtime(|_| {});
    runtime.enable_confirmations();
    assert!(
        runtime.pending_confirmations().is_empty(),
        "a fresh runtime must have no pending confirmations"
    );
}

// ---------------------------------------------------------------------------
// Folders with nested folders, symlinks and loops.
// ---------------------------------------------------------------------------

/// A dropped folder is walked recursively, but a symlink loop must not hang or
/// blow up memory: the real files are ingested and the symlink is skipped.
#[tokio::test]
async fn a_symlink_loop_in_a_dropped_folder_is_skipped() {
    let (_tmp, runtime, base) = robust_runtime(|_| {});

    let drop_dir = TempDir::new().unwrap();
    let nested = drop_dir.path().join("a").join("b");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("deep.txt"), b"deep").unwrap();
    std::fs::write(drop_dir.path().join("top.txt"), b"top").unwrap();
    // A symlink pointing back at the drop root: following it would loop.
    std::os::unix::fs::symlink(drop_dir.path(), drop_dir.path().join("loop")).unwrap();

    let results = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        runtime.ingest_paths(vec![drop_dir.path().to_path_buf()], None),
    )
    .await
    .expect("a symlink loop must not hang the ingest")
    .unwrap();

    assert_eq!(results.len(), 2, "the two real files must be ingested");
    let contents: Vec<Vec<u8>> = read_tree(&base).values().cloned().collect();
    assert!(contents.contains(&b"deep".to_vec()));
    assert!(contents.contains(&b"top".to_vec()));
}

// ---------------------------------------------------------------------------
// Retry after the file moved.
// ---------------------------------------------------------------------------

/// Step 9-6: a workflow that moves the file and then fails must not lose the
/// file. The automatic retry fires, and the moved file survives the whole
/// sequence.
#[tokio::test]
async fn retry_after_the_file_was_moved_keeps_the_file() {
    let (_tmp, runtime, base) = robust_runtime(|s| {
        s.auto_retry = true;
        s.date_subfolders = false;
    });

    use draction_domain::rule::{Condition, Op, Rule, ThenAction};
    use draction_domain::workflow::{Edge, Workflow, WorkflowNode};

    let work = base.join("Work");
    let rule = Rule {
        id: "rule_txt".into(),
        name: "txt".into(),
        enabled: true,
        order_index: 0,
        when: Condition::Predicate {
            field: "ext".into(),
            op: Op::In,
            value: serde_json::json!(["txt"]),
        },
        then: ThenAction {
            workflow_id: "wf_test".into(),
        },
    };
    // The move node relocates the file, then an unknown node type fails the run.
    let workflow = Workflow {
        id: "wf_test".into(),
        name: "test".into(),
        nodes: vec![
            WorkflowNode {
                id: "n1".into(),
                node_type: "move".into(),
                params: serde_json::json!({ "dest": work.to_string_lossy() }),
            },
            WorkflowNode {
                id: "n2".into(),
                node_type: "does_not_exist".into(),
                params: serde_json::json!({}),
            },
        ],
        edges: vec![Edge {
            from: "n1".into(),
            to: "n2".into(),
            edge_type: Default::default(),
        }],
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

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("move_me.txt");
    std::fs::write(&src, b"retry-payload").unwrap();

    runtime.ingest_paths(vec![src], None).await.unwrap();

    // The first run failed at the unknown node, after the move succeeded.
    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");

    // The automatic retry fires after its delay.
    let mut retry_runs = runs;
    for _ in 0..100 {
        if retry_runs.len() >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        retry_runs = runtime.list_runs(10, 0).unwrap();
    }
    assert_eq!(retry_runs.len(), 2, "the failed run must be retried once");

    // The moved file must survive the whole sequence.
    let survived = read_tree(&base)
        .values()
        .any(|bytes| bytes == b"retry-payload");
    assert!(
        survived,
        "the moved file must survive a failed run and its retry"
    );
}
