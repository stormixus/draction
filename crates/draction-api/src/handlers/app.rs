use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use draction_events::Envelope;
use serde_json::json;

use crate::state::AppState;

/// `POST /api/v1/app/show`: a second instance asks the running one to show its
/// window. The `UI_SHOW` event reaches every bus subscriber (the native shell
/// reacts by focusing the main window).
pub async fn show(State(state): State<AppState>) -> impl IntoResponse {
    state.event_bus.emit(Envelope {
        channel: "events".to_string(),
        payload: json!({ "type": "UI_SHOW" }),
    });
    (StatusCode::OK, Json(json!({ "status": "shown" }))).into_response()
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use draction_db::DractionDb;
    use draction_events::EventBus;
    use draction_inbox::undo::UndoStack;
    use std::sync::{Arc, Mutex, RwLock};
    use tower::ServiceExt;

    use crate::router::build_router;
    use crate::state::AppState;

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

    /// The show endpoint sits behind the bearer gate: no token, no show.
    #[tokio::test]
    async fn show_requires_auth() {
        let tmp = tempfile::tempdir().unwrap();
        let app = build_router(test_state(tmp.path()));

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/app/show")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    /// With the token the endpoint answers 200 and emits UI_SHOW on the bus.
    #[tokio::test]
    async fn show_emits_ui_show_with_auth() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let mut rx = state.event_bus.subscribe();
        let app = build_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/app/show")
                    .header("authorization", "Bearer test-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let envelope = rx.recv().await.unwrap();
        assert_eq!(envelope.payload["type"], "UI_SHOW");
    }
}