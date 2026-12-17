use draction_app_core::DractionRuntime;
use draction_domain::settings::Settings;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use tempfile::TempDir;

/// Each test bootstraps its own runtime, and the API server binds a real port.
/// Handing out distinct starting ports keeps parallel tests from colliding on
/// the 9400..9409 window.
static NEXT_PORT: AtomicU16 = AtomicU16::new(9500);

fn next_test_port() -> u16 {
    NEXT_PORT.fetch_add(1, Ordering::Relaxed)
}

/// Bootstrap a runtime against a throwaway directory so tests never touch
/// the real `~/Draction`.
async fn runtime_in(dir: &TempDir) -> DractionRuntime {
    DractionRuntime::bootstrap_with_base_and_port(dir.path().to_path_buf(), next_test_port())
        .await
        .expect("bootstrap against a temp dir must succeed")
}

fn write_file(path: &Path, body: &str) {
    std::fs::write(path, body).expect("test file write");
}

/// Build a settings value from defaults, overriding a few fields.
fn settings_with(overrides: impl FnOnce(&mut Settings)) -> Settings {
    let mut settings = Settings::default();
    overrides(&mut settings);
    settings
}

/// Swap the documents workflow's node for a type the registry does not know,
/// so the run fails deterministically. Call after bootstrap has seeded defaults.
fn break_documents_workflow(base: &Path) {
    let workflows: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(base.join("workflows.json")).unwrap())
            .unwrap();
    let broken: Vec<serde_json::Value> = workflows
        .into_iter()
        .map(|mut wf| {
            if wf["id"] == serde_json::json!("wf_move_to_documents") {
                wf["nodes"][0]["type"] = serde_json::json!("does_not_exist");
            }
            wf
        })
        .collect();
    std::fs::write(
        base.join("workflows.json"),
        serde_json::to_string_pretty(&broken).unwrap(),
    )
    .unwrap();
}

/// Item 1: workflow params pointing at `~/Draction` resolve under base_dir.
#[tokio::test]
async fn txt_ingest_lands_under_base_dir_documents() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("notes.txt");
    write_file(&src, "hello draction");

    let runtime = runtime_in(&tmp).await;
    let results = runtime
        .ingest_paths(vec![src.clone()], None)
        .await
        .unwrap();

    assert_eq!(results.len(), 1);
    assert!(
        results[0].action.is_some(),
        "a matching rule must report an action"
    );

    let landed = base.join("Documents").join("notes.txt");
    assert!(
        landed.exists(),
        "expected the move node to land at {}",
        landed.display()
    );
    assert_eq!(std::fs::read(&landed).unwrap(), b"hello draction");

    // The real home directory must not have been touched.
    if let Some(home) = dirs::home_dir() {
        assert!(!home.join("Draction/Documents/notes.txt").exists());
    }
}

/// Item 2: undo follows the file after a move node relocated it.
#[tokio::test]
async fn undo_after_rule_move_removes_the_moved_copy() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("undo_me.txt");
    write_file(&src, "to be undone");

    let runtime = runtime_in(&tmp).await;
    runtime.ingest_paths(vec![src.clone()], None).await.unwrap();

    let moved = base.join("Documents").join("undo_me.txt");
    assert!(moved.exists(), "the move node must have relocated the file");

    let undo = runtime
        .undo_event(&runtime.latest_undo().unwrap().event_id)
        .await
        .unwrap();

    assert!(!moved.exists(), "undo must delete the moved copy");
    assert!(!undo.restored);
    assert_eq!(undo.path, moved.to_string_lossy());
    // The user's original is never touched by a copy-mode undo.
    assert!(src.exists(), "the user's original must survive undo");
}

/// Item 2: undo of a vanished file is a clear error, not a panic.
#[tokio::test]
async fn undo_of_missing_file_returns_clear_error() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    // Keep the file in the Inbox: disabling the documents rule means no move
    // node runs, so dst_path stays where the ingest put it.
    let settings = settings_with(|s| s.date_subfolders = false);
    settings.save(&base).await.unwrap();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("gone.txt");
    write_file(&src, "x");

    let runtime = runtime_in(&tmp).await;
    runtime
        .set_rule_enabled("rule_docs_to_documents", false)
        .await
        .unwrap();

    runtime.ingest_paths(vec![src], None).await.unwrap();

    let entry = runtime.latest_undo().expect("an undo entry must exist");
    std::fs::remove_file(&entry.dst_path).unwrap();

    let err = runtime.undo_event(&entry.event_id).await.unwrap_err();
    assert!(
        err.to_string().contains("already gone"),
        "error should explain the file is gone: {err}"
    );
}

/// Item 3: undo limits come from settings, not hard-coded constants.
#[tokio::test]
async fn undo_limits_follow_settings_on_bootstrap_and_save() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let settings = settings_with(|s| {
        s.undo_history_depth = 2;
        s.undo_window_seconds = 60;
    });
    settings.save(&base).await.unwrap();

    let runtime = runtime_in(&tmp).await;
    let limits = runtime.undo_stack.lock().unwrap().limits();
    assert_eq!((limits.depth, limits.ttl_secs), (2, 60));

    let updated = settings_with(|s| {
        s.undo_history_depth = 7;
        s.undo_window_seconds = 3;
    });
    runtime.save_settings(&updated).await.unwrap();

    let limits = runtime.undo_stack.lock().unwrap().limits();
    assert_eq!((limits.depth, limits.ttl_secs), (7, 3));
}

/// Item 4: the event bus is reachable from the runtime.
#[tokio::test]
async fn subscribe_receives_runtime_events() {
    let tmp = TempDir::new().unwrap();
    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("subscribed.txt");
    write_file(&src, "x");

    let runtime = runtime_in(&tmp).await;
    let mut rx = runtime.subscribe();

    runtime.ingest_paths(vec![src], None).await.unwrap();

    let mut saw_ingest = false;
    let mut saw_run_finished = false;
    for _ in 0..8 {
        match rx.recv().await {
            Ok(envelope) => match envelope.payload["type"].as_str() {
                Some("EVENT_INGESTED") => saw_ingest = true,
                Some("RUN_FINISHED") => saw_run_finished = true,
                _ => {}
            },
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
        }
        if saw_ingest && saw_run_finished {
            break;
        }
    }

    assert!(saw_ingest, "EVENT_INGESTED must reach subscribers");
    assert!(saw_run_finished, "RUN_FINISHED must reach subscribers");
}

/// Item 4: detailed runs carry the file and rule names.
#[tokio::test]
async fn list_runs_detailed_joins_file_and_rule_names() {
    let tmp = TempDir::new().unwrap();
    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("detailed.txt");
    write_file(&src, "x");

    let runtime = runtime_in(&tmp).await;
    runtime.ingest_paths(vec![src], None).await.unwrap();

    let details = runtime.list_runs_detailed(10, 0).await.unwrap();
    assert_eq!(details.len(), 1);

    let detail = &details[0];
    assert_eq!(detail.file_name.as_deref(), Some("detailed.txt"));
    assert!(detail
        .file_path
        .as_deref()
        .unwrap()
        .contains("Inbox"));
    assert_eq!(detail.rule_name.as_deref(), Some("Documents -> Documents"));
    assert_eq!(detail.summary.status, "completed");

    // Artifacts are now persisted instead of "[]".
    let artifacts = detail.summary.artifacts_json.clone().unwrap();
    assert_ne!(artifacts, "[]");
    assert!(artifacts.contains("Documents"));
}

/// Item 4: toggling a rule persists atomically and rejects unknown ids.
#[tokio::test]
async fn set_rule_enabled_persists_and_validates_id() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let runtime = runtime_in(&tmp).await;
    runtime.set_rule_enabled("rule_docs_to_documents", false).await.unwrap();

    let rules = runtime.list_rules().await.unwrap();
    let docs = rules
        .iter()
        .find(|r| r.id == "rule_docs_to_documents")
        .unwrap();
    assert!(!docs.enabled);

    // The file on disk reflects the change and no temp file is left behind.
    let on_disk: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(base.join("rules.json")).unwrap())
            .unwrap();
    assert_eq!(on_disk.len(), 3);
    let leftovers: Vec<String> = std::fs::read_dir(&base)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with(".rules.json"))
        .collect();
    assert!(leftovers.is_empty(), "temp files must be renamed away");

    let err = runtime
        .set_rule_enabled("rule_does_not_exist", true)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("Rule not found"));
}

/// Item 4: retry only works on failed runs and creates a new run row.
#[tokio::test]
async fn retry_run_creates_a_new_run_for_failed_only() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("retry_me.txt");
    write_file(&src, "x");

    let runtime = runtime_in(&tmp).await;

    // Bootstrap seeds the defaults; now point the documents workflow at a node
    // type the registry does not know so the first run fails deterministically.
    break_documents_workflow(&base);

    runtime.ingest_paths(vec![src], None).await.unwrap();

    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");

    let new_run_id = runtime.retry_run(&runs[0].id).await.unwrap();
    assert_ne!(new_run_id, runs[0].id);

    let all = runtime.list_runs(10, 0).unwrap();
    assert_eq!(all.len(), 2, "retry must add a new run row");
    assert!(all.iter().any(|r| r.id == new_run_id));

    // The retry re-ran the same broken workflow, so it failed too; that makes
    // it retryable again. A completed run is what must be rejected.
    let retried = all.iter().find(|r| r.id == new_run_id).unwrap();
    assert_eq!(retried.status, "failed");
    let second = runtime.retry_run(&new_run_id).await.unwrap();
    assert_ne!(second, new_run_id);
}

/// A completed run is rejected by retry_run.
#[tokio::test]
async fn retry_run_rejects_completed_runs() {
    let tmp = TempDir::new().unwrap();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("done.txt");
    write_file(&src, "x");

    let runtime = runtime_in(&tmp).await;
    runtime.ingest_paths(vec![src], None).await.unwrap();

    let run = runtime.list_runs(10, 0).unwrap().remove(0);
    assert_eq!(run.status, "completed");

    let err = runtime.retry_run(&run.id).await.unwrap_err();
    assert!(err.to_string().contains("Only failed runs"));
}

/// Item 4: retry reports a missing file clearly.
#[tokio::test]
async fn retry_run_errors_when_file_is_gone() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("vanish.txt");
    write_file(&src, "x");

    let runtime = runtime_in(&tmp).await;
    break_documents_workflow(&base);

    runtime.ingest_paths(vec![src], None).await.unwrap();

    let run = runtime.list_runs(10, 0).unwrap().remove(0);
    let event = runtime.db.get_event(&run.event_id).unwrap().unwrap();
    let files: Vec<serde_json::Value> = serde_json::from_str(&event.files_json).unwrap();
    let inbox_copy = PathBuf::from(files[0]["path"].as_str().unwrap());
    std::fs::remove_file(&inbox_copy).unwrap();

    let err = runtime.retry_run(&run.id).await.unwrap_err();
    assert!(
        err.to_string().contains("no longer exists"),
        "clear error expected, got: {err}"
    );
}

/// Item 4: undo emits UNDO_DONE and restores a moved file.
#[tokio::test]
async fn undo_event_emits_done_and_restores_moved_file() {
    let tmp = TempDir::new().unwrap();
    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("restore.txt");
    write_file(&src, "payload");

    let runtime = runtime_in(&tmp).await;

    // delete_source_after_ingest makes the ingest a verified move.
    let settings = settings_with(|s| s.delete_source_after_ingest = true);
    runtime.save_settings(&settings).await.unwrap();

    let mut rx = runtime.subscribe();
    runtime.ingest_paths(vec![src.clone()], None).await.unwrap();

    assert!(!src.exists(), "verified move must remove the source");
    let entry = runtime.latest_undo().expect("undo entry must exist");
    assert!(!entry.is_copy, "move mode must be recorded");

    let done = runtime.undo_event(&entry.event_id).await.unwrap();
    assert!(done.restored);
    assert!(src.exists(), "the file must be back at its original path");
    assert_eq!(std::fs::read(&src).unwrap(), b"payload");

    let mut saw_done = false;
    for _ in 0..4 {
        match rx.recv().await {
            Ok(envelope) if envelope.payload["type"].as_str() == Some("UNDO_DONE") => {
                saw_done = true;
                break;
            }
            Ok(_) => continue,
            Err(_) => break,
        }
    }
    assert!(saw_done, "UNDO_DONE must be emitted");
}

/// Item 5: settings-driven conflict resolution and date subfolders.
#[tokio::test]
async fn conflict_resolution_and_date_subfolders_are_honoured() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let settings = settings_with(|s| {
        s.date_subfolders = false;
        s.conflict_resolution = "rename".into();
    });
    settings.save(&base).await.unwrap();

    let runtime = runtime_in(&tmp).await;

    let inbox = base.join("Inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    write_file(&inbox.join("clash.txt"), "existing");

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("clash.txt");
    write_file(&src, "new");

    let results = runtime.ingest_paths(vec![src], None).await.unwrap();
    assert_eq!(results.len(), 1);

    // date_subfolders = false keeps everything directly under Inbox/
    assert!(
        Path::new(&results[0].inbox_path).starts_with(&inbox),
        "{}",
        results[0].inbox_path
    );
    assert_eq!(results[0].inbox_path, inbox.join("clash_1.txt").to_string_lossy());
    assert_eq!(std::fs::read(inbox.join("clash.txt")).unwrap(), b"existing");
}

#[tokio::test]
async fn skip_conflict_resolution_leaves_the_source_alone() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let settings = settings_with(|s| {
        s.date_subfolders = false;
        s.conflict_resolution = "skip".into();
    });
    settings.save(&base).await.unwrap();

    let runtime = runtime_in(&tmp).await;

    let inbox = base.join("Inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    write_file(&inbox.join("kept.txt"), "existing");

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("kept.txt");
    write_file(&src, "new");

    let results = runtime.ingest_paths(vec![src.clone()], None).await.unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].inbox_path.is_empty());
    assert!(src.exists(), "skipped source must stay in place");
    assert_eq!(std::fs::read(inbox.join("kept.txt")).unwrap(), b"existing");
}

/// Item 5: delete_source_after_ingest only fires when the hashes match.
#[tokio::test]
async fn delete_source_requires_matching_hash() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let settings = settings_with(|s| {
        s.date_subfolders = false;
        s.delete_source_after_ingest = true;
    });
    settings.save(&base).await.unwrap();

    let runtime = runtime_in(&tmp).await;

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("hashed.txt");
    write_file(&src, "same bytes");

    runtime.ingest_paths(vec![src.clone()], None).await.unwrap();

    // The move node relocated the verified copy, so the source is gone and undo
    // restores it to the original location.
    assert!(!src.exists());
    let entry = runtime.latest_undo().unwrap();
    assert!(!entry.is_copy);
    runtime.undo_event(&entry.event_id).await.unwrap();
    assert!(src.exists());
    assert_eq!(std::fs::read(&src).unwrap(), b"same bytes");
}
