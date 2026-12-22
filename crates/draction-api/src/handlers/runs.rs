use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::json;

use crate::state::{AppState, RetryError};

fn err(status: StatusCode, code: &str, message: &str) -> (StatusCode, Json<serde_json::Value>) {
    (status, Json(json!({ "error": { "code": code, "message": message } })))
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub status: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

pub async fn list(
    Query(q): Query<ListQuery>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(50);
    let offset = q.offset.unwrap_or(0);
    match state.db.list_runs(q.status.as_deref(), limit, offset) {
        Ok(runs) => {
            let total = state.db.count_runs(q.status.as_deref()).unwrap_or(0);
            (StatusCode::OK, Json(json!({
                "items": runs,
                "total": total,
                "limit": limit,
                "offset": offset,
            }))).into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR", &e.to_string()).into_response(),
    }
}

pub async fn get_one(
    Path(id): Path<String>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    match state.db.get_run(&id) {
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR", &e.to_string()).into_response(),
        Ok(Some(run)) => (StatusCode::OK, Json(json!(run))).into_response(),
        Ok(None) => err(StatusCode::NOT_FOUND, "NOT_FOUND", "Run not found").into_response(),
    }
}

/// `POST /api/v1/runs/{id}/retry`: re-run a failed workflow as a NEW run.
///
/// The workflow is never executed here. `draction-api` cannot reach
/// `DractionRuntime::execute_run` (the safety gate and parameter expansion live
/// in app-core), so the runtime installs a [`RetryHandler`] in `AppState`
/// during bootstrap and this handler only delegates to it. With no handler
/// installed the endpoint answers 503 rather than running anything ungated.
pub async fn retry(
    Path(id): Path<String>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let Some(handler) = state.retry_handler.clone() else {
        return err(
            StatusCode::SERVICE_UNAVAILABLE,
            "SERVICE_UNAVAILABLE",
            "Retry is not available: no runtime handler is installed",
        )
            .into_response();
    };

    match handler(id).await {
        Ok(new_run_id) => match state.db.get_run(&new_run_id) {
            Ok(Some(run)) => (StatusCode::OK, Json(json!(run))).into_response(),
            Ok(None) => {
                err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "Run not found after retry",
                )
                    .into_response()
            }
            Err(e) => {
                err(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR", &e.to_string()).into_response()
            }
        },
        Err(RetryError::NotFound(m)) => err(StatusCode::NOT_FOUND, "NOT_FOUND", &m).into_response(),
        Err(RetryError::BadRequest(m)) => err(StatusCode::BAD_REQUEST, "BAD_REQUEST", &m).into_response(),
        Err(RetryError::Internal(m)) => {
            err(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR", &m).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use draction_db::DractionDb;
    use draction_events::EventBus;
    use draction_inbox::undo::UndoStack;
    use std::sync::{Arc, Mutex, RwLock};
    use tower::ServiceExt;

    use crate::router::build_router;
    use crate::state::RetryHandler;

    fn test_state(base: &std::path::Path) -> AppState {
        AppState {
            db: Arc::new(DractionDb::open(&base.join("draction.db")).unwrap()),
            base_dir: base.to_path_buf(),
            auth_token: Arc::new(RwLock::new("test-token".to_string())),
            event_bus: Arc::new(EventBus::new(8)),
            undo_stack: Arc::new(Mutex::new(UndoStack::new())),
            watcher_flag: Arc::new(Mutex::new(None)),
            watcher_tx: Arc::new(Mutex::new(None)),
            retry_handler: None,
        }
    }

    /// With no runtime handler installed the endpoint answers 503 and runs
    /// nothing (step 7-1a).
    #[tokio::test]
    async fn retry_returns_503_when_no_handler_is_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let app = build_router(test_state(tmp.path()));

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/runs/run_x/retry")
                    .header("authorization", "Bearer test-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    /// With a handler installed the endpoint delegates to it and returns the
    /// new run as JSON; the engine never runs in this crate (step 7-1a).
    #[tokio::test]
    async fn retry_delegates_to_the_installed_handler() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());

        // The "new" run the mock handler will report.
        state
            .db
            .insert_run(
                "run_new",
                "evt_1",
                "rule_1",
                "wf_1",
                "completed",
                "2026-01-01T00:00:00Z",
            )
            .unwrap();

        // A mock handler that records the requested id and returns the new id.
        let seen = Arc::new(Mutex::new(None));
        let seen_clone = seen.clone();
        let handler: RetryHandler = Arc::new(move |run_id: String| {
            let seen = seen_clone.clone();
            Box::pin(async move {
                *seen.lock().unwrap() = Some(run_id);
                Ok("run_new".to_string())
            })
        });
        state.retry_handler = Some(handler);

        let app = build_router(state.clone());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/runs/run_old/retry")
                    .header("authorization", "Bearer test-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        // The handler was called with the requested run id.
        assert_eq!(*seen.lock().unwrap(), Some("run_old".to_string()));

        // The response body is the new run.
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["id"], "run_new");
        assert_eq!(json["status"], "completed");
    }

    /// A handler that reports a missing run maps to 404, a bad request to 400.
    #[tokio::test]
    async fn retry_maps_handler_errors_to_status_codes() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());

        let handler: RetryHandler = Arc::new(|_run_id: String| {
            Box::pin(async move { Err(RetryError::NotFound("Run not found".to_string())) })
        });
        state.retry_handler = Some(handler);
        let app = build_router(state.clone());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/runs/run_x/retry")
                    .header("authorization", "Bearer test-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let handler: RetryHandler = Arc::new(|_run_id: String| {
            Box::pin(async move { Err(RetryError::BadRequest("Only failed runs".to_string())) })
        });
        state.retry_handler = Some(handler);
        let app = build_router(state.clone());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/runs/run_x/retry")
                    .header("authorization", "Bearer test-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}
