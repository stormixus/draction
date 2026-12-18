//! The ingest domain: the runs and rules lists, the retry and rule-toggle
//! actions, the undo, the main-window drop batch and the ingest results.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use draction_app_core::IngestResult;

use crate::app::{App, IngestError, Message, RuleToggle, ToastAction, ToastTone, UndoOutcome};

use super::{overlay, tray};

/// The ingest-domain messages.
pub(super) fn handle(state: &mut App, message: &Message) -> Option<iced::Task<Message>> {
    match message {
        Message::RefreshRuns => Some(state.load_runs()),
        Message::RefreshRules => Some(state.load_rules()),
        Message::LoadMoreRuns => Some(state.load_more_runs()),

        Message::RunsLoaded(Ok(page)) => {
            // A first page or a filter change replaces the list; the counts
            // come from SQL and are exact for the whole table (step 9-8a).
            state.runs = page.runs.clone();
            state.runs_counts = page.counts;
            state.runs_loading = false;
            state.runs_loading_more = false;
            state.runs_error = None;
            Some(iced::Task::none())
        }
        Message::RunsLoaded(Err(error)) => {
            state.runs_loading = false;
            state.runs_error = Some(error.clone());
            Some(iced::Task::none())
        }
        Message::RunsMoreLoaded(Ok(runs)) => {
            // A "load more" page appends; the rows already loaded keep their
            // place, so the scroll position does not move (step 9-8a).
            state.runs.extend(runs.iter().cloned());
            state.runs_loading_more = false;
            Some(iced::Task::none())
        }
        Message::RunsMoreLoaded(Err(error)) => {
            state.runs_loading_more = false;
            state.runs_error = Some(error.clone());
            Some(iced::Task::none())
        }

        Message::RulesLoaded(Ok(rules)) => {
            state.rules = rules.clone();
            state.rules_loading = false;
            state.rules_error = None;
            Some(iced::Task::none())
        }
        Message::RulesLoaded(Err(error)) => {
            state.rules_loading = false;
            state.rules_error = Some(error.clone());
            Some(iced::Task::none())
        }

        Message::RetryRun(id) => Some(retry_run(state, id.clone())),
        Message::RetryFinished(Ok(_new_run_id)) => {
            state.retrying = None;
            state.push_toast(
                super::tr(state, "Run retried"),
                None,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
            Some(state.load_runs())
        }
        Message::RetryFinished(Err(error)) => {
            state.retrying = None;
            state.push_toast(
                format!("{} {error}", super::tr(state, "Retry failed:")),
                None,
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            Some(iced::Task::none())
        }

        Message::ToggleRule { rule_id, enabled } => {
            Some(toggle_rule(state, rule_id.clone(), *enabled))
        }
        Message::RuleToggled(Ok(())) => {
            state.toggling = None;
            Some(state.load_rules())
        }
        Message::RuleToggled(Err(error)) => {
            // Revert the optimistic flip and say why.
            if let Some(pending) = state.toggling.take() {
                if let Some(rule) = state.rules.iter_mut().find(|r| r.id == pending.rule_id) {
                    rule.enabled = pending.previous;
                }
                state.push_toast(
                    format!("{} {error}", super::tr(state, "Failed to toggle rule:")),
                    None,
                    ToastTone::Error,
                    Duration::from_millis(6000),
                    None,
                );
            }
            Some(iced::Task::none())
        }

        Message::Undo => Some(undo_last(state)),
        Message::UndoFinished(Ok(outcome)) => {
            state.undo_event_id = None;
            tray::sync_tray(state);
            let (title, description) = match outcome {
                UndoOutcome::Restored(path) => (
                    super::tr(state, "Undo restored the file"),
                    Some(path.clone()),
                ),
                UndoOutcome::Removed(path) => (
                    super::tr(state, "Undo removed the Inbox copy"),
                    Some(path.clone()),
                ),
            };
            state.push_toast(
                title,
                description,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
            Some(iced::Task::none())
        }
        Message::UndoFinished(Err(error)) => {
            state.undo_event_id = None;
            tray::sync_tray(state);
            state.push_toast(
                format!("{} {error}", super::tr(state, "Undo failed:")),
                None,
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            Some(iced::Task::none())
        }

        Message::DismissToast(id) => {
            state.toasts.retain(|toast| toast.id != *id);
            Some(iced::Task::none())
        }

        Message::FilesHovered => {
            state.drop_hovering = true;
            Some(iced::Task::none())
        }
        Message::FilesHoveredLeft => {
            state.drop_hovering = false;
            Some(iced::Task::none())
        }
        Message::FileDropped(path) => {
            state.drop_hovering = false;
            state.drop_batch.push(path.clone());
            // The batch closes on a tick. Request one immediately so a single
            // file ingests without waiting for the subscription to rebuild.
            Some(iced::Task::none())
        }

        Message::IngestFinished(tag, result) => {
            // Only the current overlay ingest's result clears the generation;
            // a stale one (an interrupted drop) leaves the newer ingest's
            // progress subscription alone.
            if let Some((generation, _)) = tag
                && state.overlay_ingest_generation == Some(*generation)
            {
                state.overlay_ingest_generation = None;
            }
            match tag {
                // An overlay drop: the verdict drives Draky's phase and the
                // overlay's own toast bubble, not the main window's stack.
                Some((generation, dropped)) => Some(overlay::ingest_finished(
                    state,
                    *generation,
                    *dropped,
                    result.clone(),
                )),
                // A main-window drop: the shared toast stack, as before, but
                // honouring the two toast toggles.
                None => match result {
                    Ok(results) => Some(main_window_ingest_success(state, results.clone())),
                    Err(error) => {
                        let toast_on_failure = state
                            .settings
                            .as_ref()
                            .map(|s| s.toast_on_failure)
                            .unwrap_or(true);
                        if toast_on_failure {
                            // A user-cancelled batch is information, not an
                            // error: a neutral toast for a decline, the error
                            // treatment for an unavailable confirmation
                            // (step 7-3). The message is built from the
                            // structured refusal, never the core's English.
                            let (message, tone) = match &error {
                                IngestError::ConfirmationRefused {
                                    kind,
                                    code,
                                    file_count,
                                } => {
                                    let declined =
                                        *code == crate::safety_reason::CONFIRMATION_DECLINED;
                                    (
                                        crate::i18n::confirmation_refused_toast(
                                            state.locale(),
                                            kind.as_str(),
                                            code,
                                            *file_count,
                                        ),
                                        if declined {
                                            ToastTone::Default
                                        } else {
                                            ToastTone::Error
                                        },
                                    )
                                }
                                IngestError::Other(msg) => (msg.clone(), ToastTone::Error),
                            };
                            state.push_toast(message, None, tone, Duration::from_millis(6000), None);
                        }
                        Some(iced::Task::none())
                    }
                },
            }
        }
        Message::IngestProgress(generation, percent) => {
            // Only the current drop's progress is shown; a stale channel's
            // tail is ignored.
            if *generation == state.overlay.borrow().flow.generation() {
                state.overlay.borrow_mut().ingest_progress(*percent);
            }
            Some(iced::Task::none())
        }

        Message::DropBatchElapsed => Some(ingest_batch_now(state)),

        _ => None,
    }
}

/// Start a retry, marking the run so its button goes inert.
fn retry_run(state: &mut App, run_id: String) -> iced::Task<Message> {
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };

    state.retrying = Some(run_id.clone());
    iced::Task::perform(
        async move { runtime.retry_run(&run_id).await.map_err(|e| e.to_string()) },
        Message::RetryFinished,
    )
}

/// Flip a rule optimistically, then persist.
fn toggle_rule(state: &mut App, rule_id: String, enabled: bool) -> iced::Task<Message> {
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };

    let previous = state
        .rules
        .iter()
        .find(|r| r.id == rule_id)
        .map(|r| r.enabled);
    let Some(previous) = previous else {
        return iced::Task::none();
    };

    // Optimistic: the switch moves before the write lands.
    if let Some(rule) = state.rules.iter_mut().find(|r| r.id == rule_id) {
        rule.enabled = enabled;
    }
    state.toggling = Some(RuleToggle {
        rule_id: rule_id.clone(),
        previous,
    });

    iced::Task::perform(
        async move {
            runtime
                .set_rule_enabled(&rule_id, enabled)
                .await
                .map_err(|e| e.to_string())
        },
        Message::RuleToggled,
    )
}

/// Undo the ingest the pending toast refers to.
pub(super) fn undo_last(state: &mut App) -> iced::Task<Message> {
    // `undo_available` is the single source of truth for whether there is
    // anything to reverse; the runtime clone follows.
    if !state.undo_available() {
        return iced::Task::none();
    }

    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };
    let Some(event_id) = state.undo_event_id.clone() else {
        return iced::Task::none();
    };

    iced::Task::perform(
        async move {
            runtime
                .undo_event(&event_id)
                .await
                .map(|path| {
                    if path.restored {
                        UndoOutcome::Restored(path.path)
                    } else {
                        UndoOutcome::Removed(path.path)
                    }
                })
                .map_err(|e| e.to_string())
        },
        Message::UndoFinished,
    )
}

/// Start an ingest for a batch of dropped paths.
///
/// `progress` is the overlay's progress channel (only overlay drops get one)
/// and `tag` carries the overlay generation and dropped count so the result can
/// be routed back to the drop-behavior flow.
fn ingest_paths_tagged(
    state: &mut App,
    paths: Vec<PathBuf>,
    progress: Option<draction_app_core::ProgressSender>,
    tag: Option<(u64, usize)>,
) -> iced::Task<Message> {
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };

    iced::Task::perform(
        async move {
            runtime
                .ingest_paths(paths, progress)
                .await
                .map_err(|e| match e.downcast_ref::<draction_app_core::ConfirmationRefused>() {
                    // Keep the structured refusal so the toast is built from
                    // its fields, not the core's English message (step 7-3).
                    Some(refused) => IngestError::ConfirmationRefused {
                        kind: refused.kind,
                        code: refused.code,
                        file_count: refused.file_count,
                    },
                    None => IngestError::Other(e.to_string()),
                })
        },
        move |result| Message::IngestFinished(tag, result),
    )
}

/// Ingest whatever the drop batch collected, clearing the batch first.
///
/// An overlay drop opens a progress channel (so the overlay can show the
/// percent and ring) and tags the result with its generation; a main-window
/// drop ingests without progress.
pub(crate) fn ingest_batch_now(state: &mut App) -> iced::Task<Message> {
    let (paths, generation) = state.drop_batch.take();
    if paths.is_empty() {
        return iced::Task::none();
    }
    let dropped = paths.len();

    match generation {
        Some(drop_gen) => {
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            crate::app_subscription::register_progress(drop_gen, rx);
            state.overlay_ingest_generation = Some(drop_gen);
            ingest_paths_tagged(state, paths, Some(tx), Some((drop_gen, dropped)))
        }
        None => ingest_paths_tagged(state, paths, None, None),
    }
}

/// The main-window success toast: the count plus the undo action, as before,
/// but only when `toast_on_success` is on. The undo event is remembered either
/// way, so the keyboard shortcut still works with the toast suppressed.
fn main_window_ingest_success(state: &mut App, results: Vec<IngestResult>) -> iced::Task<Message> {
    let count = results.len();
    let locale = state.locale();
    let undo_entry = state.runtime.as_ref().and_then(|r| r.latest_undo());

    // Remember the event so the undo button (or shortcut) has something to
    // reverse, then build the action from the same entry.
    let action = match &undo_entry {
        Some(entry) => {
            state.undo_event_id = Some(entry.event_id.clone());
            Some(ToastAction {
                label: crate::i18n::tr(locale, "Undo"),
                message: Arc::new(Message::Undo),
            })
        }
        None => None,
    };

    let toast_on_success = state
        .settings
        .as_ref()
        .map(|s| s.toast_on_success)
        .unwrap_or(true);

    if count > 0 && toast_on_success {
        state.push_toast(
            crate::i18n::files_added_to_inbox(locale, count),
            None,
            ToastTone::Success,
            Duration::from_secs(state.undo_window_secs() as u64),
            action,
        );
    }

    state.refresh()
}