//! The event bus: the messages the in-process bus subscription feeds into the
//! app — list refreshes, the overlay's reactions, the second instance's show
//! request, the core's configuration errors, and the confirm-before-run queue
//! (step 7-2).

use std::time::Duration;

use crate::app::{App, Message, ToastTone};
use crate::overlay::behavior::Phase;
use crate::safety_reason;

use super::{overlay, window};

/// The bus-domain messages.
pub(super) fn handle(state: &mut App, message: &Message) -> Option<iced::Task<Message>> {
    match message {
        Message::BusEvent(event_type) => {
            // Any bus message counts as activity: React resets the sleep
            // timer on every WebSocket message, so a watched-folder ingest
            // or a run finishing elsewhere wakes Draky.
            mark_activity(state);
            let mut task = iced::Task::none();
            if event_type.starts_with("RUN_") || event_type == "UNDO_DONE" {
                task = state.refresh();
            }
            // A second instance asked the running one to show its window.
            if event_type == "UI_SHOW" {
                tracing::info!("UI_SHOW received: bringing the main window forward");
                task = window::show_main_window(state);
            }
            // The overlay reacts to the bus while its window is open. A
            // `RUN_FAILED` arrives as `Message::RunFailed` (it carries the
            // reason), so it is not handled here.
            let (overlay_open, flow_idle) = {
                let overlay = state.overlay.borrow();
                (
                    overlay.window_id.is_some(),
                    overlay.flow.phase() == Phase::Idle,
                )
            };
            if overlay_open && event_type == "EVENT_INGESTED" && flow_idle {
                state.overlay.borrow_mut().watched_ingest();
            }
            Some(task)
        }

        // A run failed. The overlay plays its fail reaction; a safety- or
        // confirmation-blocked run also puts a localized reason in the main
        // window's toast stack, honouring the failure-toast toggle (step 7-2).
        Message::RunFailed { code, kind, subject } => {
            mark_activity(state);
            let task = state.refresh();
            let toast_on_failure = state
                .settings
                .as_ref()
                .map(|s| s.toast_on_failure)
                .unwrap_or(true);
            if state.overlay.borrow().window_id.is_some() {
                let (personality, locale) = overlay::overlay_voice(state);
                state.overlay.borrow_mut().run_failed(personality, locale, toast_on_failure);
            }
            if toast_on_failure
                && safety_reason::is_safety_code(code.as_deref())
                && let Some(reason) = safety_reason::localized_reason(
                    state.locale(),
                    code.as_deref(),
                    kind.as_deref(),
                    subject.as_deref(),
                )
            {
                state.push_toast(
                    reason,
                    None,
                    ToastTone::Error,
                    Duration::from_millis(6000),
                    None,
                );
            }
            Some(task)
        }

        // A confirm-before-run request: it joins the queue, Draky waits in his
        // normal pose, and the main window comes forward so the modal is seen.
        Message::ConfirmationRequired(confirmation) => {
            mark_activity(state);
            if !state
                .pending_confirmations
                .iter()
                .any(|c| c.id == confirmation.id)
            {
                state.pending_confirmations.push(confirmation.clone());
            }
            state.overlay.borrow_mut().set_waiting_confirmation(true);
            Some(window::show_main_window(state))
        }

        // A confirmation was answered (approved, declined or timed out): it
        // leaves the queue; when the queue empties Draky stops waiting.
        Message::ConfirmationResolved(id, _approved) => {
            mark_activity(state);
            state
                .pending_confirmations
                .retain(|confirmation| confirmation.id != *id);
            if state.pending_confirmations.is_empty() {
                state.overlay.borrow_mut().set_waiting_confirmation(false);
            }
            Some(iced::Task::none())
        }

        Message::BusError(message) => {
            // A configuration error from the core (the inbox-location
            // fallback); the toast stack shows it like any other failure,
            // honouring the failure-toast toggle.
            let toast_on_failure = state
                .settings
                .as_ref()
                .map(|s| s.toast_on_failure)
                .unwrap_or(true);
            if toast_on_failure {
                state.push_toast(
                    message.clone(),
                    None,
                    ToastTone::Error,
                    Duration::from_millis(6000),
                    None,
                );
            }
            Some(iced::Task::none())
        }

        Message::BusLagged => {
            // Missed events mean the list may be stale; reload from the source.
            // A missed CONFIRMATION_REQUIRED would otherwise lose a pending
            // confirmation, so the queue is reloaded from the runtime too.
            load_pending_confirmations(state);
            Some(state.refresh())
        }

        _ => None,
    }
}

/// Any bus message counts as activity for the overlay's sleep timer.
fn mark_activity(state: &mut App) {
    if state.overlay.borrow().window_id.is_some() {
        state.overlay.borrow_mut().mark_activity();
    }
}

/// Answer the front confirmation: remove it from the queue and tell the
/// runtime. `resolve_confirmation` is synchronous; the `CONFIRMATION_RESOLVED`
/// event the waiting task emits then confirms the removal (deduplicated).
pub(super) fn answer_confirmation(state: &mut App, id: &str, approved: bool) {
    state
        .pending_confirmations
        .retain(|confirmation| confirmation.id != id);
    if state.pending_confirmations.is_empty() {
        state.overlay.borrow_mut().set_waiting_confirmation(false);
    }
    if let Some(runtime) = state.runtime.clone() {
        runtime.resolve_confirmation(id, approved);
    }
}

/// Load `pending_confirmations()` so a missed event cannot lose one. Called
/// when the main window opens; the runtime list is the source of truth.
pub(super) fn load_pending_confirmations(state: &mut App) {
    if let Some(runtime) = state.runtime.clone() {
        state.pending_confirmations = runtime.pending_confirmations();
        state
            .overlay
            .borrow_mut()
            .set_waiting_confirmation(!state.pending_confirmations.is_empty());
    }
}
