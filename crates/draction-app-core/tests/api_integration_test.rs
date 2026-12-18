use draction_app_core::DractionRuntime;
use draction_domain::settings::Settings;
use reqwest::StatusCode;
use tempfile::TempDir;

#[tokio::test]
async fn test_health_returns_ok() {
    let tmp = TempDir::new().unwrap();
    let runtime = DractionRuntime::bootstrap_with_base(tmp.path().to_path_buf())
        .await
        .unwrap();

    // Health should return 200 without auth
    let resp = reqwest::get(format!("http://127.0.0.1:{}/api/v1/health", runtime.api_port))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn test_rules_requires_auth() {
    let tmp = TempDir::new().unwrap();
    let runtime = DractionRuntime::bootstrap_with_base(tmp.path().to_path_buf())
        .await
        .unwrap();

    let base = format!("http://127.0.0.1:{}", runtime.api_port);

    // Without auth → 401
    let resp = reqwest::get(format!("{}/api/v1/rules", base))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // With auth → 200
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("{}/api/v1/rules", base))
        .bearer_auth(&runtime.auth_token)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let rules: Vec<serde_json::Value> = resp.json().await.unwrap();
    assert_eq!(rules.len(), 3); // 3 default rules
}

#[tokio::test]
async fn test_ingest_creates_event() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    // Create a test file
    let test_file = base.join("test.txt");
    std::fs::write(&test_file, "hello world").unwrap();

    let runtime = DractionRuntime::bootstrap_with_base(base).await.unwrap();

    // Ingest the file
    let results = runtime
        .ingest_paths(vec![test_file], None)
        .await
        .unwrap();

    assert_eq!(results.len(), 1);
    assert!(results[0].inbox_path.contains("Inbox"));

    // Verify event exists in DB
    let runs = runtime.list_runs(10, 0).unwrap();
    assert!(!runs.is_empty());
}

#[tokio::test]
async fn test_undo_after_ingest() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();

    // Create a test file
    let test_file = base.join("undo_me.txt");
    std::fs::write(&test_file, "to be undone").unwrap();

    let runtime = DractionRuntime::bootstrap_with_base(base).await.unwrap();

    // Ingest the file
    runtime
        .ingest_paths(vec![test_file], None)
        .await
        .unwrap();

    // Try undo (the entry should be in the stack)
    let client = reqwest::Client::new();
    let events_resp = client
        .get(format!(
            "http://127.0.0.1:{}/api/v1/events",
            runtime.api_port
        ))
        .bearer_auth(&runtime.auth_token)
        .send()
        .await
        .unwrap();

    let events: serde_json::Value = events_resp.json().await.unwrap();
    let items = events["items"].as_array().cloned().unwrap_or_default();
    if let Some(event) = items.first() {
        let event_id = event["id"].as_str().unwrap();

        let undo_url = format!(
            "http://127.0.0.1:{}/api/v1/events/{}/undo",
            runtime.api_port, event_id
        );
        let undo_resp = client
            .post(&undo_url)
            .bearer_auth(&runtime.auth_token)
            .send()
            .await
            .unwrap();

        let status = undo_resp.status();
        let body: serde_json::Value = undo_resp.json().await.unwrap();
        // Should not return 501 (the old stub)
        assert!(status.is_success(), "Undo failed: {status} - {body:?}");
        // Verifies undo endpoint is wired, not stubbed
    }
}

/// Step 7-1a end to end: `POST /api/v1/runs/{id}/retry` must go through the
/// runtime handler (and therefore `execute_run`, the safety gate and parameter
/// expansion), not run the engine in the API crate. The default workflow moves
/// to `~/Draction/Documents`; only `execute_run` expands that to the runtime
/// base dir, so the retried file must land in `<base>/Documents`, never in the
/// real home directory.
#[tokio::test]
async fn test_api_retry_runs_through_the_runtime_handler() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_path_buf();
    let runtime = DractionRuntime::bootstrap_with_base(base.clone()).await.unwrap();

    // Empty scopes: the default move-to-Documents rule is safety-blocked, so
    // the ingest leaves a failed run and the file in the Inbox.
    let mut settings = Settings::load(&base).await.unwrap();
    settings.allowed_path_scopes = vec![];
    settings.date_subfolders = false;
    settings.save(&base).await.unwrap();

    let test_file = base.join("note.txt");
    std::fs::write(&test_file, "hello").unwrap();
    runtime.ingest_paths(vec![test_file], None).await.unwrap();

    let runs = runtime.list_runs(10, 0).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");
    let failed_run_id = runs[0].id.clone();

    // Widen the scope so a retry can succeed.
    let mut settings = Settings::load(&base).await.unwrap();
    settings.allowed_path_scopes = vec!["~/Draction/Documents".into()];
    settings.save(&base).await.unwrap();

    // Retry through the API: the installed handler must run execute_run.
    let client = reqwest::Client::new();
    let resp = client
        .post(format!(
            "http://127.0.0.1:{}/api/v1/runs/{}/retry",
            runtime.api_port, failed_run_id
        ))
        .bearer_auth(&runtime.auth_token)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    let new_run_id = body["id"].as_str().unwrap().to_string();
    assert_ne!(new_run_id, failed_run_id, "retry creates a NEW run");
    assert_eq!(body["status"], "completed");

    // The file landed in the base dir's Documents via the gated execute_run.
    assert!(
        base.join("Documents").join("note.txt").exists(),
        "the retry must expand ~/Draction against the runtime base dir"
    );
}
