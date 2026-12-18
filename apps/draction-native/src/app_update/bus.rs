//! The event bus: the messages the in-process bus subscription feeds into the
//! app — list refreshes, the overlay's reactions, the second instance's show
//! request and the core's configuration errors.

use std::time::Duration;

use crate::app::{App, Message, ToastTone};
use crate::overlay::behavior::Phase;

use super::{overlay, window};

/// The bus-domain messages.
pub(super) fn handle(state: &mut App, message: &Message) -> Option<iced::Task<Message>> {
    match message {
        Message::BusEvent(event_type) => {
            // Any bus message counts as activity: React resets the sleep
            // timer on every WebSocket message, so a watched-folder ingest
            // or a run finishing elsewhere wakes Draky.
            if state.overlay.window_id.is_some() {
                state.overlay.mark_activity();
            }
            let mut task = iced::Task::none();
            if event_type.starts_with("RUN_") || event_type == "UNDO_DONE" {
                task = state.refresh();
            }
            // A second instance asked the running one to show its window.
            if event_type == "UI_SHOW" {
                tracing::info!("UI_SHOW received: bringing the main window forward");
                task = window::show_main_window(state);
            }
            // The overlay reacts to the bus while its window is open.
            if state.overlay.window_id.is_some() {
                match event_type.as_str() {
                    // RUN_FAILED overrides a success (the spec).
                    "RUN_FAILED" => {
                        let (personality, locale) = overlay::overlay_voice(state);
                        let toast_on_failure = state
                            .settings
                            .as_ref()
                            .map(|s| s.toast_on_failure)
                            .unwrap_or(true);
                        state.overlay.run_failed(personality, locale, toast_on_failure);
                    }
                    // A watched-folder ingest: a short eat+burp, but only when
                    // no local drop owns the animator.
                    "EVENT_INGESTED" if state.overlay.flow.phase() == Phase::Idle => {
                        state.overlay.watched_ingest();
                    }
                    _ => {}
                }
            }
            Some(task)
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
            Some(state.refresh())
        }

        _ => None,
    }
}