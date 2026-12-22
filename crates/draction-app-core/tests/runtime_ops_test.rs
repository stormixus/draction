use draction_app_core::DractionRuntime;
use draction_domain::rule::{Condition, Op, Rule, ThenAction};
use draction_domain::settings::Settings;
use draction_domain::workflow::{Workflow, WorkflowNode};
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

/// Step 6-2: append a rule that also matches `.txt` files and moves them to
/// `<base>/Custom`, plus its workflow. Call after bootstrap has seeded the
/// defaults.
fn add_txt_to_custom_rule(base: &Path) {
    let mut rules: Vec<Rule> =
        serde_json::from_str(&std::fs::read_to_string(base.join("rules.json")).unwrap())
            .unwrap();
    rules.push(Rule {
        id: "rule_txt_to_custom".to_string(),
        name: "TXT -> Custom".to_string(),
        enabled: true,
        order_index: 3,
        when: Condition::Predicate {
            field: "ext".to_string(),
            op: Op::In,
            value: serde_json::json!(["txt"]),
        },
        then: ThenAction {
            workflow_id: "wf_move_to_custom".to_string(),
        },
    });
    std::fs::write(
        base.join("rules.json"),
        serde_json::to_string_pretty(&rules).unwrap(),
    )
    .unwrap();

    let mut workflows: Vec<Workflow> =
        serde_json::from_str(&std::fs::read_to_string(base.join("workflows.json")).unwrap())
            .unwrap();
    workflows.push(Workflow {
        id: "wf_move_to_custom".to_string(),
        name: "Move to Custom".to_string(),
        nodes: vec![WorkflowNode {
            id: "n1".to_string(),
            node_type: "move".to_string(),
            params: serde_json::json!({ "dest": base.join("Custom").to_string_lossy() }),
        }],
        edges: vec![],
    });
    std::fs::write(
        base.join("workflows.json"),
        serde_json::to_string_pretty(&workflows).unwrap(),
    )
    .unwrap();
}

/// Wait until `rx` yields an `INBOX_LOCATION_FALLBACK` envelope; returns its
/// message. Panics when the event never arrives.
async fn await_inbox_fallback(
    rx: &mut tokio::sync::broadcast::Receiver<draction_events::Envelope>,
) -> String {
    for _ in 0..8 {
        match rx.recv().await {
            Ok(envelope) if envelope.payload["type"].as_str() == Some("INBOX_LOCATION_FALLBACK") => {
                return envelope.payload["message"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
            }
            Ok(_) => continue,
            Err(_) => break,
        }
    }
    panic!("the INBOX_LOCATION_FALLBACK event was never emitted");
}

/// Step 6-2: a custom `inbox_location` receives the files, with and without
/// date subfolders.
#[tokio::test]
async fn custom_inbox_location_receives_the_files() {
    for date_subfolders in [false, true] {
        let tmp = TempDir::new().unwrap();
        let base = tmp.path().to_path_buf();
        let custom = TempDir::new().unwrap();
        let custom_inbox = custom.path().join("my-inbox");

        let settings = settings_with(|s| {
            s.inbox_location = custom_inbox.to_string_lossy().to_string();
            s.date_subfolders = date_subfolders;
        });
        settings.save(&base).await.unwrap();

        let runtime = runtime_in(&tmp).await;

        let src_dir = TempDir::new().unwrap();
        // `.xyz` matches no default rule, so the file stays in the inbox.
        let src = src_dir.path().join("note.xyz");
        write_file(&src, "hello");

        let results = runtime.ingest_paths(vec![src], None).await.unwrap();
        assert_eq!(results.len(), 1);

        let mut expected = custom_inbox.clone();
        if date_subfolders {
            expected = expected.join(chrono::Utc::now().format("%Y-%m-%d").to_string());
        }
        expected = expected.join("note.xyz");
        assert_eq!(results[0].inbox_path, expected.to_string_lossy());
        assert!(expected.exists(), "the file must land in the custom location");
        assert!(
            !base.join("Inbox").join("note.xyz").exists(),
            "the default location must not be used"
        );
    }
}

/// Step 6-2: a relative `inbox_location` is not absolute after expansion, so
/// the ingest falls back to `<base>/Inbox` and emits an error event.
#[tokio::test]
async fn relative_inbox_location_falls_back_with_an_error_event() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let settings = settings_with(|s| {
        s.inbox_location = "relative/inbox".to_string();
        s.date_subfolders = false;
    });
    settings.save(&base).await.unwrap();

    let runtime = runtime_in(&tmp).await;
    let mut rx = runtime.subscribe();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("note.xyz");
    write_file(&src, "hello");

    runtime.ingest_paths(vec![src], None).await.unwrap();

    assert!(
        base.join("Inbox").join("note.xyz").exists(),
        "the file must land in the fallback inbox"
    );
    let message = await_inbox_fallback(&mut rx).await;
    assert!(
        message.contains("not an absolute path"),
        "the event message must explain the reason: {message}"
    );
}

/// Step 6-2: an `inbox_location` that cannot be created (its parent is a
/// regular file) falls back with an error event.
#[tokio::test]
async fn uncreatable_inbox_location_falls_back_with_an_error_event() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    // A regular file where a directory would have to be.
    let blocker = tmp.path().join("blocker");
    write_file(&blocker, "not a directory");

    let settings = settings_with(|s| {
        s.inbox_location = blocker.join("Inbox").to_string_lossy().to_string();
        s.date_subfolders = false;
    });
    settings.save(&base).await.unwrap();

    let runtime = runtime_in(&tmp).await;
    let mut rx = runtime.subscribe();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("note.xyz");
    write_file(&src, "hello");

    runtime.ingest_paths(vec![src], None).await.unwrap();

    assert!(base.join("Inbox").join("note.xyz").exists());
    let message = await_inbox_fallback(&mut rx).await;
    assert!(
        message.contains("could not be created"),
        "the event message must explain the reason: {message}"
    );
}

/// Step 6-2: an existing but read-only `inbox_location` falls back with an
/// error event.
#[cfg(unix)]
#[tokio::test]
async fn unwritable_inbox_location_falls_back_with_an_error_event() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let locked = tmp.path().join("locked");
    std::fs::create_dir_all(&locked).unwrap();

    let settings = settings_with(|s| {
        s.inbox_location = locked.to_string_lossy().to_string();
        s.date_subfolders = false;
    });
    settings.save(&base).await.unwrap();

    let runtime = runtime_in(&tmp).await;
    let mut rx = runtime.subscribe();

    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("note.xyz");
    write_file(&src, "hello");

    runtime.ingest_paths(vec![src], None).await.unwrap();

    // Restore the permissions so the temp dir can be cleaned up.
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(base.join("Inbox").join("note.xyz").exists());
    let message = await_inbox_fallback(&mut rx).await;
    assert!(
        message.contains("not writable"),
        "the event message must explain the reason: {message}"
    );
}

/// Step 6-2: undo still works when the files went through a custom inbox.
#[tokio::test]
async fn undo_works_with_a_custom_inbox_location() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let custom = TempDir::new().unwrap();
    let custom_inbox = custom.path().join("my-inbox");

    let settings = settings_with(|s| {
        s.inbox_location = custom_inbox.to_string_lossy().to_string();
        s.date_subfolders = false;
    });
    settings.save(&base).await.unwrap();

    let runtime = runtime_in(&tmp).await;

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("undo_me.txt");
    write_file(&src, "to be undone");

    runtime.ingest_paths(vec![src.clone()], None).await.unwrap();

    // The documents rule moved the file from the custom inbox to Documents.
    let moved = base.join("Documents").join("undo_me.txt");
    assert!(moved.exists(), "the move node must have relocated the file");

    let undo = runtime
        .undo_event(&runtime.latest_undo().unwrap().event_id)
        .await
        .unwrap();

    assert!(!moved.exists(), "undo must delete the moved copy");
    assert!(!undo.restored);
    assert_eq!(undo.path, moved.to_string_lossy());
    assert!(src.exists(), "the user's original must survive undo");
}

/// Step 6-2: `all_matches` runs every matching enabled rule in order, one run
/// row each; after the first rule moved the file, the second works on the new
/// path. `first_match` (the default) runs only the first.
#[tokio::test]
async fn match_policy_controls_how_many_rules_run() {
    for (policy, expected_runs) in [("first_match", 1usize), ("all_matches", 2)] {
        let tmp = TempDir::new().unwrap();
        let base = tmp.path().to_path_buf();

        let runtime = runtime_in(&tmp).await;
        add_txt_to_custom_rule(&base);

        // The custom rule moves into `<base>/Custom`, which is not one of the
        // default path scopes, so allow it for this chaining test.
        let settings = settings_with(|s| {
            s.match_policy = policy.to_string();
            s.allowed_path_scopes
                .push(base.join("Custom").to_string_lossy().to_string());
        });
        settings.save(&base).await.unwrap();

        let src_dir = TempDir::new().unwrap();
        let src = src_dir.path().join("chain.txt");
        write_file(&src, "chain");

        runtime.ingest_paths(vec![src], None).await.unwrap();

        let runs = runtime.list_runs(10, 0).unwrap();
        assert_eq!(
            runs.len(),
            expected_runs,
            "{policy} must produce {expected_runs} run row(s)"
        );
        assert!(
            runs.iter().all(|r| r.status == "completed"),
            "{policy}: every run must complete"
        );

        if expected_runs == 1 {
            assert!(base.join("Documents").join("chain.txt").exists());
        } else {
            // The second rule received the path the first rule moved the file
            // to; had it seen the stale inbox path it would have failed.
            assert!(base.join("Custom").join("chain.txt").exists());
            assert!(!base.join("Documents").join("chain.txt").exists());
        }
    }
}

/// Step 6-2: a failed run is retried once after 2 s when `auto_retry` is on;
/// the retry itself is never retried again.
#[tokio::test]
async fn auto_retry_retries_a_failed_run_once() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let runtime = runtime_in(&tmp).await;
    break_documents_workflow(&base);

    let settings = settings_with(|s| s.auto_retry = true);
    settings.save(&base).await.unwrap();

    let src_dir = TempDir::new().unwrap();
    let src = src_dir.path().join("retry_me.txt");
    write_file(&src, "x");

    runtime.ingest_paths(vec![src], None).await.unwrap();

    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 1, "the first run must have failed");
    assert_eq!(runs[0].status, "failed");

    // After the 2 s delay the retry fired: a second run row. The workflow is
    // still broken, so the retry failed too.
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 2, "the failed run must be retried once");

    // The retry must not trigger another retry.
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 2, "the retry must not be retried again");
}

/// Step 6-2: the `concurrency` setting sizes the ingest semaphore; a batch
/// still ingests completely with a non-default value.
#[tokio::test]
async fn concurrency_setting_lets_a_batch_ingest() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    let settings = settings_with(|s| {
        s.concurrency = 3;
        s.date_subfolders = false;
    });
    settings.save(&base).await.unwrap();

    let runtime = runtime_in(&tmp).await;

    let mut paths = Vec::new();
    let dirs: Vec<TempDir> = (0..5)
        .map(|i| {
            let dir = TempDir::new().unwrap();
            let file = dir.path().join(format!("f{i}.xyz"));
            write_file(&file, "x");
            paths.push(file);
            dir
        })
        .collect();

    let results = runtime.ingest_paths(paths, None).await.unwrap();
    assert_eq!(results.len(), 5, "every file must be ingested");
    drop(dirs);
}
