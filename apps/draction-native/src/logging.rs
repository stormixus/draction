//! Runtime log level control.
//!
//! [`init`] installs the fmt subscriber with a reloadable [`EnvFilter`]; every
//! settings change that can carry a new `log_level` pushes the value through
//! [`apply`], so the setting takes effect without a restart.

use std::sync::{LazyLock, Mutex};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::reload::{Handle, Layer};
use tracing_subscriber::util::SubscriberInitExt;

/// The reload handle of the process-wide filter, installed by [`init`].
///
/// A static rather than an `App` field because the subscriber outlives every
/// state rebuild, and the tests run `update` without ever calling [`init`].
static FILTER: LazyLock<Mutex<Option<Handle<EnvFilter, tracing_subscriber::Registry>>>> =
    LazyLock::new(|| Mutex::new(None));

/// Install the fmt subscriber with a reloadable filter.
///
/// The initial filter comes from `RUST_LOG`, exactly as before; the first
/// settings load replaces it with the persisted `log_level`.
pub fn init() {
    let (layer, handle) = Layer::new(EnvFilter::from_default_env());
    tracing_subscriber::registry()
        .with(layer)
        .with(tracing_subscriber::fmt::layer())
        .init();

    if let Ok(mut guard) = FILTER.lock() {
        *guard = Some(handle);
    }
}

/// Push `level` into the installed filter, if there is one.
///
/// An unparsable level falls back to `info` rather than silencing the log.
/// Without [`init`] — the tests — this is a no-op.
pub fn apply(level: &str) {
    let filter = EnvFilter::try_new(level).unwrap_or_else(|_| EnvFilter::new("info"));
    if let Ok(mut guard) = FILTER.lock()
        && let Some(handle) = guard.as_mut()
    {
        let _ = handle.reload(filter);
    }
}