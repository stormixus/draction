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
            // The RUN_* events arrive as `RunLiveUpdate`/`RunFailed` (they
            // carry the run id), so they do not land here. An undo changes
            // no run row, but the refresh is the conservative fallback.
            if event_type == "UNDO_DONE" {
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

        // A run changed on the bus (RUN_STARTED/RUN_FINISHED, step 9-8a).
        // The list updates the row in place — it never reloads everything,
        // so the scroll position never moves.
        Message::RunLiveUpdate { run_id, status } => {
            mark_activity(state);
            Some(update_run_live(state, run_id, status))
        }

        // The fetched detail of a brand-new run that was not loaded yet:
        // prepend it when the filter still matches and it is not loaded.
        Message::RunLiveFetched(Ok(Some(detail))) => {
            let matches = state
                .filter
                .sql_status()
                .is_none_or(|s| s == detail.summary.status);
            if matches && !state.runs.iter().any(|r| r.summary.id == detail.summary.id) {
                state.runs.insert(0, detail.clone());
            }
            Some(iced::Task::none())
        }
        // The run is gone or the fetch failed: the counts refresh covers it.
        Message::RunLiveFetched(Ok(None)) | Message::RunLiveFetched(Err(_)) => {
            Some(state.load_runs_counts())
        }

        // The SQL counts refreshed after a live update (step 9-8a).
        Message::RunsCountsLoaded(Ok(counts)) => {
            state.runs_counts = *counts;
            Some(iced::Task::none())
        }
        Message::RunsCountsLoaded(Err(_)) => Some(iced::Task::none()),

        // A run failed. The overlay plays its fail reaction; a safety- or
        // confirmation-blocked run also puts a localized reason in the main
        // window's toast stack, honouring the failure-toast toggle (step 7-2).
        // The list updates the row in place (step 9-8a).
        Message::RunFailed {
            run_id,
            code,
            kind,
            subject,
        } => {
            mark_activity(state);
            let task = update_run_live(state, run_id, "failed");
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

/// Update the runs list for a run that changed on the bus (step 9-8a).
///
/// The row keeps its place when it is loaded, so the scroll position never
/// moves and nothing is reloaded whole. A brand-new run (`RUN_STARTED`,
/// status `running`) that was not loaded is fetched and prepended when the
/// filter matches; an older run outside the loaded pages only refreshes the
/// SQL counts — its row shows the new status when the page is (re)loaded.
fn update_run_live(state: &mut App, run_id: &str, status: &str) -> iced::Task<Message> {
    if let Some(run) = state
        .runs
        .iter_mut()
        .find(|run| run.summary.id == run_id)
    {
        run.summary.status = status.to_string();
        // The status moved between counts, so refresh them (one SQL query).
        return state.load_runs_counts();
    }
    if status != "running" {
        // Not loaded and not new: an old run outside the loaded pages.
        return state.load_runs_counts();
    }
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };
    let id = run_id.to_string();
    iced::Task::perform(
        async move { runtime.run_detail(&id).await.map_err(|e| e.to_string()) },
        Message::RunLiveFetched,
    )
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
