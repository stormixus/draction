//! Subscriptions: window events, the drop-batch timer, the 1s tick and the
//! runtime event bus.
//!
//! Runs and rules update from the event bus, so the only timers are the short
//! drop-batch window and the 1s tick that refreshes relative times and expires
//! toasts.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use draction_app_core::{DractionRuntime, IngestProgress, PendingConfirmation};
use draction_events::EventBus;
use tokio::sync::{broadcast::error::RecvError, mpsc};

use super::app::{App, Message, DROP_BATCH_WINDOW, TEXT_DEBOUNCE, TICK_INTERVAL};
use crate::widgets::nav_item::Pane;

/// The Draky preview's frame interval: 30 fps (~33 ms).
const PREVIEW_FRAME_INTERVAL: Duration = Duration::from_millis(33);

/// How often the settle poll checks whether the overlay window has come to
/// rest after a drag.
const SETTLE_POLL: Duration = Duration::from_millis(100);

/// The corner-snap animation's step interval.
const SNAP_STEP_INTERVAL: Duration = Duration::from_millis(16);

pub fn subscription(state: &App) -> iced::Subscription<Message> {
    use iced::Subscription;

    // Window events: drag-and-drop plus the daemon's own lifecycle. iced
    // requires a non-capturing closure in `map`, so the main and overlay window
    // ids travel alongside the event through `Subscription::with` and the
    // filter below. The overlay's `Opened` is not routed here: the `window::open`
    // task is the reliable trigger (this stream restarts when the overlay id
    // changes).
    let windows = iced::window::events()
        .with((state.window_id, state.overlay.window_id))
        .filter_map(|(ids, (id, event))| {
            let (main_window, overlay_window) = ids;

            // The overlay window's own events drive the overlay.
            if overlay_window.is_some_and(|overlay| overlay == id) {
                return Some(match event {
                    iced::window::Event::FileHovered(_) => Message::OverlayFilesHovered,
                    iced::window::Event::FilesHoveredLeft => {
                        Message::OverlayFilesHoveredLeft
                    }
                    iced::window::Event::FileDropped(path) => {
                        Message::OverlayFileDropped(path)
                    }
                    iced::window::Event::Moved(point) => Message::OverlayMoved(point),
                    iced::window::Event::Closed => Message::OverlayWindowClosed,
                    _ => return None,
                });
            }

            // Only the main window's drag-and-drop reaches the ingest path; an
            // overlay window carries a different id.
            if main_window.is_some_and(|main| main != id) {
                return None;
            }

            Some(match event {
                iced::window::Event::FileHovered(_) => Message::FilesHovered,
                iced::window::Event::FilesHoveredLeft => Message::FilesHoveredLeft,
                iced::window::Event::FileDropped(path) => Message::FileDropped(path),
                // The main window's close button hides it (step 5, item 4);
                // the window was opened with `exit_on_close_request: false`,
                // so the request arrives here instead of closing the window.
                iced::window::Event::CloseRequested => Message::MainCloseRequested,
                _ => Message::Tick,
            })
        });

    let mut subs = vec![windows];

    // A drop batch closes on its own 80ms stream: a 1s tick would overshoot the
    // window badly, and the batch must not wait for the next second.
    if state.drop_batch.closes_at.is_some() {
        subs.push(drop_batch_subscription());
    }

    // A text edit saves 600ms after the last keystroke. The stream ticks on the
    // same interval; `update` compares against the real deadline, so a tick
    // that lands mid-typing is ignored instead of saving early.
    if state.text_edit.is_some() {
        subs.push(text_debounce_subscription());
    }

    // The Draky preview animates at 30 fps while a preview pane is visible. With
    // `reduce_motion` on there is no tick and the view shows a static key frame.
    if matches!(state.pane, Pane::Draky | Pane::About)
        && !state
            .settings
            .as_ref()
            .is_some_and(|s| s.reduce_motion)
    {
        subs.push(draky_preview_subscription());
    }

    // The overlay window animates while it is open and motion is not reduced;
    // the tick rate follows the animation state (60 fps active, 12.5 fps idle,
    // 4 fps sleep) and the sleep-timer check rides the same tick.
    let reduce_motion = state
        .settings
        .as_ref()
        .is_some_and(|s| s.reduce_motion);
    if state.overlay.window_id.is_some() && !reduce_motion {
        subs.push(overlay_tick_subscription(state.overlay.tick_interval()));
    }

    // While the window is being dragged, a stream polls for the moment it comes
    // to rest, at which point the position is persisted and it snaps.
    if state.overlay.move_pending {
        subs.push(overlay_settle_subscription());
    }

    // The corner-snap animation steps toward the target corner.
    if state.overlay.snapping() {
        subs.push(overlay_snap_subscription());
    }

    // The overlay's ingest progress streams while an overlay ingest is active;
    // the generation keys the stream so overlapping ingests do not collide.
    if let Some(generation) = state.overlay_ingest_generation {
        subs.push(progress_subscription(generation));
    }

    // While the setting says "system", the theme follows the OS.
    if state
        .settings
        .as_ref()
        .is_some_and(|s| s.theme == "system")
    {
        subs.push(iced::system::theme_changes().map(Message::SystemTheme));
    }

    // The 1s tick only refreshes relative times and expires toasts.
    // Nothing else polls: runs and rules update from the event bus.
    if !state.toasts.is_empty() {
        subs.push(tick_subscription());
    }

    // Snapshot mode: the contact-sheet window has no animation of its own,
    // but sprite frames load asynchronously (iced's image worker), and a
    // window only draws what is in the cache at draw time. A fast tick keeps
    // every window redrawing so the uploads land before the capture.
    if state.snapshot.is_some() {
        subs.push(snapshot_tick_subscription());
    }

    // The event bus drives live updates.
    if let Some(runtime) = &state.runtime {
        subs.push(event_bus_subscription(runtime));
    }

    // Tray menu events arrive through the channel the tray module registers;
    // the key flip (tray installed) spawns the stream that takes it out.
    subs.push(crate::tray::subscription(state.tray.is_some()));

    // Keyboard shortcuts.
    subs.push(crate::keyboard::subscription().map(Message::KeyPressed));

    Subscription::batch(subs)
}

/// A stream that yields [`Message::Tick`] once per second.
///
/// Built from a loop of `tokio::time::sleep` rather than `IntervalStream`
/// because `IntervalStream` lives in `tokio-stream`, which is not a dependency
/// here, and `Interval` itself is not `Send`.
fn tick_subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(|| {
        futures::stream::unfold((), |_| async {
            tokio::time::sleep(TICK_INTERVAL).await;
            Some((Message::Tick, ()))
        })
    })
}

/// A stream that yields [`Message::Tick`] at the frame rate while snapshot
/// mode runs, so every window redraws while the image worker uploads.
fn snapshot_tick_subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(|| {
        futures::stream::unfold((), |_| async {
            tokio::time::sleep(PREVIEW_FRAME_INTERVAL).await;
            Some((Message::Tick, ()))
        })
    })
}

/// A stream that closes an open drop batch on schedule.
///
/// The batch window is [`DROP_BATCH_WINDOW`], far shorter than the 1s tick, so
/// it gets its own stream. Polling faster than the window keeps the ingest from
/// waiting behind an unrelated second boundary.
fn drop_batch_subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(|| {
        futures::stream::unfold((), |_| async {
            tokio::time::sleep(DROP_BATCH_WINDOW).await;
            Some((Message::DropBatchElapsed, ()))
        })
    })
}

/// A stream that ticks once per [`TEXT_DEBOUNCE`] while a text edit is open.
///
/// It does not know the deadline — `Subscription::run` takes a non-capturing
/// `fn` — so it emits on a fixed cadence and `update` decides whether the
/// window measured from the last keystroke has really closed.
fn text_debounce_subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(|| {
        futures::stream::unfold((), |_| async {
            tokio::time::sleep(TEXT_DEBOUNCE).await;
            Some((Message::TextDebounceElapsed, ()))
        })
    })
}

/// A stream that ticks the Draky preview at 30 fps.
///
/// Only built while a preview pane is visible and motion is not reduced, so the
/// tick stops as soon as the user leaves the pane.
fn draky_preview_subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(|| {
        futures::stream::unfold((), |_| async {
            tokio::time::sleep(PREVIEW_FRAME_INTERVAL).await;
            Some((Message::DrakyPreviewTick, ()))
        })
    })
}

/// A stream that ticks the overlay animation at `interval`.
///
/// Only built while the overlay window is open and motion is not reduced. The
/// `OverlayTick` handler also runs the sleep-timer check. Keyed by the
/// interval, so a state change (idle breathing to an active state) restarts
/// the stream at the new rate.
fn overlay_tick_subscription(interval: Duration) -> iced::Subscription<Message> {
    iced::Subscription::run_with(interval, |&interval| {
        futures::stream::unfold((), move |_| async move {
            tokio::time::sleep(interval).await;
            Some((Message::OverlayTick, ()))
        })
    })
}

/// A stream that polls for the overlay window coming to rest after a drag.
///
/// It does not know when the drag ended — `Subscription::run` takes a
/// non-capturing `fn` — so it emits on a fixed cadence and `update` decides
/// whether the window has really been still long enough.
fn overlay_settle_subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(|| {
        futures::stream::unfold((), |_| async {
            tokio::time::sleep(SETTLE_POLL).await;
            Some((Message::OverlaySettleCheck, ()))
        })
    })
}

/// A stream that steps the corner-snap animation toward the target corner.
fn overlay_snap_subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(|| {
        futures::stream::unfold((), |_| async {
            tokio::time::sleep(SNAP_STEP_INTERVAL).await;
            Some((Message::OverlaySnapStep, ()))
        })
    })
}

/// Subscribe to the runtime event bus, mapping envelopes to refresh triggers.
///
/// Both `Subscription::run` and `run_with` take a `fn` pointer, so neither can
/// capture the runtime. The bridge therefore registers the bus in a process-wide
/// table keyed by the API port, and the subscription's `fn` looks the bus up.
/// The port is unique per bootstrap, which keeps each window's stream distinct.
fn event_bus_subscription(runtime: &DractionRuntime) -> iced::Subscription<Message> {
    register_event_bus(runtime);

    iced::Subscription::run_with(runtime.api_port, |port| {
        // A missing registration yields a stream that produces nothing rather
        // than panicking inside the subscription runtime. `unfold` owns the
        // receiver, so returning `None` ends the stream cleanly.
        let receiver = lookup_event_bus(*port).map(|bus| bus.subscribe());

        futures::stream::unfold(receiver, |state| async move {
            // The unfold state is `Option<Receiver>`: `None` ends the stream,
            // which is both the "no registration" case and the closed channel.
            let mut receiver = state?;

            match receiver.recv().await {
                Ok(envelope) => Some((envelope_to_message(&envelope.payload), Some(receiver))),
                // Missed events mean the list may be stale; reload rather than
                // render a list the bus has moved past.
                Err(RecvError::Lagged(_)) => Some((Message::BusLagged, Some(receiver))),
                Err(RecvError::Closed) => None,
            }
        })
    })
}

/// Map one event-bus envelope to the message the app reacts to.
///
/// Most events are a bare refresh trigger; the inbox-location fallback, the
/// confirm-before-run events and a `RUN_FAILED` reason carry more (step 7-2).
fn envelope_to_message(payload: &serde_json::Value) -> Message {
    let event_type = payload
        .get("type")
        .and_then(|t| t.as_str())
        .unwrap_or_default();

    if event_type == draction_app_core::ingest::INBOX_FALLBACK_EVENT {
        return Message::BusError(
            payload
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("The Inbox location is not usable.")
                .to_string(),
        );
    }
    if event_type == draction_app_core::confirm::CONFIRMATION_REQUIRED_EVENT {
        return serde_json::from_value::<PendingConfirmation>(payload.clone())
            .map(Message::ConfirmationRequired)
            .unwrap_or(Message::BusEvent(event_type.to_string()));
    }
    if event_type == draction_app_core::confirm::CONFIRMATION_RESOLVED_EVENT {
        let id = payload
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let approved = payload.get("approved").and_then(|v| v.as_bool()).unwrap_or(false);
        return Message::ConfirmationResolved(id, approved);
    }
    if event_type == "RUN_FAILED" {
        let error = payload.get("error");
        let field = |name: &str| {
            error
                .and_then(|e| e.get(name))
                .and_then(|v| v.as_str())
                .map(String::from)
        };
        return Message::RunFailed {
            code: field("code"),
            kind: field("kind"),
            subject: field("subject"),
        };
    }
    Message::BusEvent(event_type.to_string())
}

/// Process-wide registry of event buses, keyed by API port.
static EVENT_BUSES: LazyLock<Mutex<HashMap<u16, Arc<EventBus>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Record the bus for `runtime`'s port.
fn register_event_bus(runtime: &DractionRuntime) {
    if let Ok(mut table) = EVENT_BUSES.lock() {
        table.insert(runtime.api_port, runtime.event_bus.clone());
    }
}

/// Look up the bus registered for `port`.
fn lookup_event_bus(port: u16) -> Option<Arc<EventBus>> {
    EVENT_BUSES.lock().ok()?.get(&port).cloned()
}

/// Process-wide registry of overlay ingest progress channels, keyed by the drop
/// generation. The ingest task hands its receiver over here when the batch
/// closes; the subscription takes it out and streams the progress messages.
static PROGRESS_CHANNELS: LazyLock<Mutex<HashMap<u64, mpsc::UnboundedReceiver<IngestProgress>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Record the progress receiver for an overlay ingest.
pub(crate) fn register_progress(generation: u64, rx: mpsc::UnboundedReceiver<IngestProgress>) {
    if let Ok(mut table) = PROGRESS_CHANNELS.lock() {
        table.insert(generation, rx);
    }
}

/// A stream that forwards one overlay ingest's progress to the app.
///
/// Keyed by the drop generation, so each ingest gets its own stream. The stream
/// takes the receiver out of the registry and ends when the ingest drops its
/// sender (`recv` then yields `None`).
fn progress_subscription(generation: u64) -> iced::Subscription<Message> {
    use tokio::sync::mpsc::UnboundedReceiver;
    iced::Subscription::run_with(generation, |&gen_id| {
        let rx: Option<UnboundedReceiver<IngestProgress>> = PROGRESS_CHANNELS
            .lock()
            .ok()
            .and_then(|mut table| table.remove(&gen_id));
        futures::stream::unfold(
            rx,
            move |state: Option<UnboundedReceiver<IngestProgress>>| async move {
                let mut rx = match state {
                    Some(rx) => rx,
                    None => return None,
                };
                match rx.recv().await {
                    Some(progress) => Some((
                        Message::IngestProgress(gen_id, progress.percent),
                        Some(rx),
                    )),
                    // The sender is gone: the ingest finished.
                    None => None,
                }
            },
        )
    })
}