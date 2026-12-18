use draction_db::DractionDb;
use draction_events::EventBus;
use draction_inbox::undo::UndoStack;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::mpsc;

/// A boxed, `Send` future. The retry handler is awaited across an HTTP request,
/// so its future must be `'static` and `Send`.
pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Why a retry could not be started. The HTTP handler maps each variant to a
/// status code (404 / 400 / 500); the message is shown to the client.
#[derive(Debug, Clone)]
pub enum RetryError {
    NotFound(String),
    BadRequest(String),
    Internal(String),
}

impl std::fmt::Display for RetryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RetryError::NotFound(m) | RetryError::BadRequest(m) | RetryError::Internal(m) => {
                write!(f, "{m}")
            }
        }
    }
}

impl std::error::Error for RetryError {}

/// The single entry point for re-running a failed workflow, installed by
/// `draction-app-core` during bootstrap. It takes the id of the run to retry
/// and returns the id of the new run; the HTTP handler then reads that run back
/// and serialises it.
///
/// `draction-api` cannot reach `DractionRuntime::execute_run` (app-core depends
/// on this crate, the reverse would be a cycle), so the runtime injects the
/// closure here. The closure captures a `DractionRuntime` clone; the runtime
/// never references `AppState`, so there is no reference cycle — the handler
/// only keeps the runtime's `Arc`s alive until the server shuts down.
///
/// `None` means no runtime installed a handler; the endpoint answers 503.
pub type RetryHandler =
    Arc<dyn Fn(String) -> BoxFuture<Result<String, RetryError>> + Send + Sync>;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<DractionDb>,
    pub base_dir: PathBuf,
    pub auth_token: Arc<RwLock<String>>,
    pub event_bus: Arc<EventBus>,
    pub undo_stack: Arc<Mutex<UndoStack>>,
    pub watcher_flag: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    pub watcher_tx: Arc<Mutex<Option<mpsc::UnboundedSender<Vec<PathBuf>>>>>,
    pub retry_handler: Option<RetryHandler>,
}
