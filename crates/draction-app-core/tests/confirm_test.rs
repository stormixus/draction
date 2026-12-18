//! Step 7-2 confirm-before-run integration tests. Each test builds a minimal
//! runtime (no API server) against a throwaway directory with an injected home
//! dir, so nothing touches `~/Draction` and the system-folder check is
//! controllable.
//!
//! The confirmation wait blocks the calling task, so a test that needs an
//! answer spawns a small resolver task that waits for the confirmation and
//! answers it, while the main task drives the run or ingest.

use draction_app_core::DractionRuntime;
use draction_app_core::confirm::{self, ConfirmationKind, ConfirmationRefused, PendingConfirmation};
use draction_db::DractionDb;
use draction_domain::rule::{Condition, GroupMode, Rule, ThenAction};
use draction_domain::settings::Settings;
use draction_domain::workflow::{Workflow, WorkflowNode};
use draction_events::EventBus;
use draction_inbox::undo::UndoStack;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use tempfile::TempDir;

/// A runtime without bootstrap, with an injected home dir and the given
/// `allowed_path_scopes`. The home is a throwaway folder, so the system-folder
/// check is fully controllable (no special case for temp dirs). An empty
/// `rules.json` is written so no seeded rule interferes.
fn confirm_runtime(scopes: &[PathBuf]) -> (TempDir, DractionRuntime, PathBuf, PathBuf) {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let base = tmp.path().join("base");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&base).unwrap();

    let db = Arc::new(DractionDb::open(&base.join("draction.db")).expect("open test db"));
    let lock_file = Arc::new(
        std::fs::File::create(base.join(".lock-test")).expect("create the test lock file"),
    );
    let runtime = DractionRuntime {
        base_dir: base.clone(),
        api_port: 0,
        db,
        event_bus: Arc::new(EventBus::new(64)),
        undo_stack: Arc::new(Mutex::new(UndoStack::new())),
        auth_token: "test-token".to_string(),
        auth_token_cell: Arc::new(RwLock::new("test-token".to_string())),
        lock_file,
        confirmations: Arc::new(Mutex::new(confirm::ConfirmState::default())),
        home_dir: home.clone(),
    };

    let settings = Settings {
        allowed_path_scopes: scopes
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        date_subfolders: false,
        ..Default::default()
    };
    std::fs::write(
        base.join("settings.json"),
        serde_json::to_string_pretty(&settings).unwrap(),
    )
    .unwrap();
    // No rules: the files are only copied, no workflow runs.
    std::fs::write(base.join("rules.json"), "[]").unwrap();
    std::fs::write(base.join("workflows.json"), "[]").unwrap();

    (tmp, runtime, base, home)
}

fn test_rule() -> Rule {
    Rule {
        id: "rule_test".to_string(),
        name: "test".to_string(),
        enabled: true,
        order_index: 0,
        when: Condition::Group {
            mode: GroupMode::All,
            children: vec![],
        },
        then: ThenAction {
            workflow_id: "wf_test".to_string(),
        },
    }
}

fn move_workflow(dest: &Path) -> Workflow {
    Workflow {
        id: "wf_test".to_string(),
        name: "test".to_string(),
        nodes: vec![WorkflowNode {
            id: "n1".to_string(),
            node_type: "move".to_string(),
            params: json!({ "dest": dest.to_string_lossy() }),
        }],
        edges: vec![],
    }
}

fn error_payload(runtime: &DractionRuntime, run_id: &str) -> Value {
    let run = runtime.db.get_run(run_id).unwrap().expect("run row");
    serde_json::from_str(&run.error_json.clone().expect("error_json")).unwrap()
}

/// A file inside the (default) inbox.
fn inbox_file(base: &Path, name: &str) -> PathBuf {
    let inbox = base.join("Inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let p = inbox.join(name);
    std::fs::write(&p, b"x").unwrap();
    p
}

/// Poll `pending_confirmations()` until it holds `count` entries, yielding to
/// the runtime. Panics after a bounded number of rounds so a bug fails fast
/// instead of hanging.
async fn wait_for_confirmations(
    runtime: &DractionRuntime,
    count: usize,
) -> Vec<PendingConfirmation> {
    for _ in 0..50_000 {
        let pending = runtime.pending_confirmations();
        if pending.len() >= count {
            return pending;
        }
        tokio::task::yield_now().await;
    }
    panic!("no confirmation appeared after 50000 rounds");
}

/// The system-folder setup: a `system` folder outside the injected home and
/// base dir, allowed by the scopes so the step 7-1 gate passes and the step 7-2
/// confirmation is what stops the run. Both temp dirs (the one holding
/// `system` and the one holding home/base) are kept alive for the test.
struct SystemSetup {
    _system_tmp: TempDir,
    _base_tmp: TempDir,
    runtime: DractionRuntime,
    system: PathBuf,
    src: PathBuf,
}

fn system_setup() -> SystemSetup {
    let system_tmp = TempDir::new().unwrap();
    let system = system_tmp.path().join("system");
    std::fs::create_dir_all(&system).unwrap();
    let (base_tmp, runtime, base, _home) = confirm_runtime(std::slice::from_ref(&system));
    let src = inbox_file(&base, "note.txt");
    SystemSetup {
        _system_tmp: system_tmp,
        _base_tmp: base_tmp,
        runtime,
        system,
        src,
    }
}

/// Approving the confirmation lets the run proceed: the file lands in the
/// system folder.
#[tokio::test]
async fn approving_the_confirmation_runs_the_workflow() {
    let setup = system_setup();
    setup.runtime.enable_confirmations();

    let resolver_runtime = setup.runtime.clone();
    let resolver = tokio::spawn(async move {
        let pending = wait_for_confirmations(&resolver_runtime, 1).await;
        assert_eq!(pending[0].kind, ConfirmationKind::SystemFolders);
        assert_eq!(pending[0].rule_name.as_deref(), Some("test"));
        assert!(!pending[0].paths.is_empty(), "the system path is listed");
        resolver_runtime.resolve_confirmation(&pending[0].id, true);
    });

    let outcome = setup
        .runtime
        .execute_run("run_1", "evt_1", &test_rule(), &move_workflow(&setup.system), &setup.src)
        .await
        .unwrap();
    resolver.await.unwrap();

    assert!(!outcome.failed, "an approved run must not fail");
    assert!(setup.system.join("note.txt").exists(), "the file must be moved");
    assert!(!setup.src.exists(), "the source must be gone after the move");
}

/// Declining leaves the run failed with CONFIRMATION_DECLINED and the file
/// untouched in the Inbox.
#[tokio::test]
async fn declining_fails_the_run_and_leaves_the_file() {
    let setup = system_setup();
    setup.runtime.enable_confirmations();

    let resolver_runtime = setup.runtime.clone();
    let resolver = tokio::spawn(async move {
        let pending = wait_for_confirmations(&resolver_runtime, 1).await;
        resolver_runtime.resolve_confirmation(&pending[0].id, false);
    });

    let outcome = setup
        .runtime
        .execute_run("run_1", "evt_1", &test_rule(), &move_workflow(&setup.system), &setup.src)
        .await
        .unwrap();
    resolver.await.unwrap();

    assert!(outcome.failed, "a declined run must fail");
    assert!(outcome.safety_blocked, "a declined run is never auto-retried");

    let err = error_payload(&setup.runtime, "run_1");
    assert_eq!(err["code"], confirm::CONFIRMATION_DECLINED_CODE);
    assert_eq!(err["kind"], "system_folders");
    assert!(err["message"].as_str().unwrap().contains("declined"));

    assert!(setup.src.exists(), "the declined run must leave the file");
    assert!(!setup.system.join("note.txt").exists(), "nothing may be moved");
}

/// No frontend registered: the action is refused at once with
/// CONFIRMATION_UNAVAILABLE, naming the Safety setting.
#[tokio::test]
async fn without_a_frontend_the_run_is_refused_at_once() {
    let setup = system_setup();
    // No enable_confirmations(): the Tauri app / HTTP API case.

    let outcome = setup
        .runtime
        .execute_run("run_1", "evt_1", &test_rule(), &move_workflow(&setup.system), &setup.src)
        .await
        .unwrap();
    assert!(outcome.failed);
    assert!(
        setup.runtime.pending_confirmations().is_empty(),
        "nothing is left pending"
    );

    let err = error_payload(&setup.runtime, "run_1");
    assert_eq!(err["code"], confirm::CONFIRMATION_UNAVAILABLE_CODE);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("Settings > Safety"),
        "the refusal must name the Safety setting"
    );
    assert!(setup.src.exists(), "the refused run must leave the file");
}

/// A confirmation with no answer within five minutes is declined. The clock is
/// paused, so the test advances it past the window instead of waiting.
#[tokio::test(start_paused = true)]
async fn a_timeout_declines_the_confirmation() {
    let setup = system_setup();
    setup.runtime.enable_confirmations();
    let runtime_task = setup.runtime.clone();
    let system = setup.system.clone();
    let src = setup.src.clone();

    let handle = tokio::spawn(async move {
        runtime_task
            .execute_run("run_1", "evt_1", &test_rule(), &move_workflow(&system), &src)
            .await
    });
    // The confirmation appears without any timer (yield only).
    wait_for_confirmations(&setup.runtime, 1).await;

    // No answer: advance past the five-minute window.
    tokio::time::advance(confirm::CONFIRMATION_TIMEOUT).await;
    let outcome = handle.await.unwrap().unwrap();

    assert!(outcome.failed, "a timed-out confirmation must decline");
    let err = error_payload(&setup.runtime, "run_1");
    assert_eq!(err["code"], confirm::CONFIRMATION_DECLINED_CODE);
    assert!(
        setup.runtime.pending_confirmations().is_empty(),
        "the entry is removed"
    );
}

/// The setting off means no prompt: the run proceeds without asking.
#[tokio::test]
async fn the_setting_off_means_no_prompt() {
    let tmp = TempDir::new().unwrap();
    let system = tmp.path().join("system");
    std::fs::create_dir_all(&system).unwrap();
    let (_tmp2, runtime, base, _home) = confirm_runtime(std::slice::from_ref(&system));
    let mut settings: Settings =
        serde_json::from_str(&std::fs::read_to_string(base.join("settings.json")).unwrap())
            .unwrap();
    settings.require_confirmation_for = Vec::new();
    std::fs::write(
        base.join("settings.json"),
        serde_json::to_string_pretty(&settings).unwrap(),
    )
    .unwrap();

    let src = inbox_file(&base, "note.txt");
    let outcome = runtime
        .execute_run("run_1", "evt_1", &test_rule(), &move_workflow(&system), &src)
        .await
        .unwrap();
    assert!(!outcome.failed, "with the setting off the run must proceed");
    assert!(runtime.pending_confirmations().is_empty());
    assert!(system.join("note.txt").exists());
}

/// A batch of exactly 100 files needs no confirmation.
#[tokio::test]
async fn exactly_100_files_need_no_confirmation() {
    let (_tmp, runtime, _base, _home) = confirm_runtime(&[]);
    runtime.enable_confirmations();
    let src_dir = TempDir::new().unwrap();
    for i in 0..100 {
        std::fs::write(src_dir.path().join(format!("f{i:03}.txt")), b"x").unwrap();
    }

    let results = runtime
        .ingest_paths(vec![src_dir.path().to_path_buf()], None)
        .await
        .unwrap();
    assert_eq!(results.len(), 100);
    assert!(
        runtime.pending_confirmations().is_empty(),
        "100 files need no confirmation"
    );
}

/// 101 files need ONE confirmation before the first copy; declining leaves
/// every original file untouched.
#[tokio::test]
async fn exactly_101_files_need_one_confirmation() {
    let (_tmp, runtime, _base, _home) = confirm_runtime(&[]);
    runtime.enable_confirmations();
    let src_dir = TempDir::new().unwrap();
    for i in 0..101 {
        std::fs::write(src_dir.path().join(format!("f{i:03}.txt")), b"x").unwrap();
    }

    let resolver_runtime = runtime.clone();
    let resolver = tokio::spawn(async move {
        let pending = wait_for_confirmations(&resolver_runtime, 1).await;
        assert_eq!(pending[0].kind, ConfirmationKind::BatchIngest);
        assert_eq!(pending[0].file_count, Some(101));
        assert!(pending[0].paths.is_empty(), "a batch confirmation lists no paths");
        resolver_runtime.resolve_confirmation(&pending[0].id, false);
    });

    let error = runtime
        .ingest_paths(vec![src_dir.path().to_path_buf()], None)
        .await
        .unwrap_err();
    resolver.await.unwrap();

    let refused = error
        .downcast_ref::<ConfirmationRefused>()
        .expect("a structured refusal");
    assert_eq!(refused.kind, ConfirmationKind::BatchIngest);
    assert_eq!(refused.code, confirm::CONFIRMATION_DECLINED_CODE);
    assert_eq!(refused.file_count, Some(101));

    // Every original file is still where it was.
    let originals = std::fs::read_dir(src_dir.path()).unwrap().count();
    assert_eq!(originals, 101, "the originals must be untouched");
}

/// An approved batch of 101 files is ingested.
#[tokio::test]
async fn an_approved_batch_proceeds() {
    let (_tmp, runtime, _base, _home) = confirm_runtime(&[]);
    runtime.enable_confirmations();
    let src_dir = TempDir::new().unwrap();
    for i in 0..101 {
        std::fs::write(src_dir.path().join(format!("f{i:03}.txt")), b"x").unwrap();
    }

    let resolver_runtime = runtime.clone();
    let resolver = tokio::spawn(async move {
        let pending = wait_for_confirmations(&resolver_runtime, 1).await;
        resolver_runtime.resolve_confirmation(&pending[0].id, true);
    });

    let results = runtime
        .ingest_paths(vec![src_dir.path().to_path_buf()], None)
        .await
        .unwrap();
    resolver.await.unwrap();
    assert_eq!(results.len(), 101, "an approved batch is ingested");
}

/// The confirmation wait does not hold the ingest permit: with concurrency 1,
/// two files that both need a confirmation reach it one after another, so both
/// confirmations are pending at once.
#[tokio::test]
async fn the_permit_is_not_held_while_waiting() {
    let tmp = TempDir::new().unwrap();
    let system = tmp.path().join("system");
    std::fs::create_dir_all(&system).unwrap();
    let (_tmp2, runtime, base, _home) = confirm_runtime(std::slice::from_ref(&system));
    runtime.enable_confirmations();

    // A rule that moves every file to the system folder.
    std::fs::write(
        base.join("rules.json"),
        serde_json::to_string_pretty(&vec![test_rule()]).unwrap(),
    )
    .unwrap();
    std::fs::write(
        base.join("workflows.json"),
        serde_json::to_string_pretty(&vec![move_workflow(&system)]).unwrap(),
    )
    .unwrap();

    let src_dir = TempDir::new().unwrap();
    std::fs::write(src_dir.path().join("a.txt"), b"a").unwrap();
    std::fs::write(src_dir.path().join("b.txt"), b"b").unwrap();

    let resolver_runtime = runtime.clone();
    let resolver = tokio::spawn(async move {
        // With concurrency 1 the permit is released during the first wait, so
        // the second file reaches its own confirmation: two pending at once.
        let pending = wait_for_confirmations(&resolver_runtime, 2).await;
        for confirmation in &pending {
            resolver_runtime.resolve_confirmation(&confirmation.id, true);
        }
    });

    let results = runtime
        .ingest_paths(vec![src_dir.path().to_path_buf()], None)
        .await
        .unwrap();
    resolver.await.unwrap();
    assert_eq!(results.len(), 2, "both files must be ingested");
}
