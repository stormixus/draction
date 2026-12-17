//! Message handling: the state transitions behind every [`Message`].
//!
//! Kept apart from [`crate::app`] so the state shape and the transition logic
//! can each be read on their own.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;

use super::app::{
    App, Message, RuleToggle, ToastAction, ToastTone, UndoOutcome,
};
use crate::widgets::nav_item::Pane;

pub fn update(state: &mut App, message: Message) -> iced::Task<Message> {
    match message {
        Message::Bootstrapped(Ok(runtime)) => {
            state.runtime = Some(runtime);
            let task = state.load_settings();
            iced::Task::batch([task, state.refresh()])
        }
        Message::Bootstrapped(Err(error)) => {
            state.boot_error = Some(error);
            iced::Task::none()
        }
        Message::SettingsLoaded(Ok(settings)) => {
            state.settings = Some(*settings);
            state.refresh_tokens();
            iced::Task::none()
        }
        Message::SettingsLoaded(Err(_)) => iced::Task::none(),

        Message::RefreshRuns => state.load_runs(),

        Message::RunsLoaded(Ok(runs)) => {
            state.runs = runs;
            state.runs_loading = false;
            state.runs_error = None;
            iced::Task::none()
        }
        Message::RunsLoaded(Err(error)) => {
            state.runs_loading = false;
            state.runs_error = Some(error);
            iced::Task::none()
        }

        Message::RulesLoaded(Ok(rules)) => {
            state.rules = rules;
            state.rules_loading = false;
            state.rules_error = None;
            iced::Task::none()
        }
        Message::RulesLoaded(Err(error)) => {
            state.rules_loading = false;
            state.rules_error = Some(error);
            iced::Task::none()
        }

        Message::PaneSelected(pane) => {
            state.pane = pane;
            iced::Task::none()
        }
        Message::FilterSelected(filter) => {
            state.filter = filter;
            iced::Task::none()
        }

        Message::OpenRun(id) => {
            state.selected_run = Some(id);
            iced::Task::none()
        }
        Message::CloseDialog => {
            state.selected_run = None;
            iced::Task::none()
        }

        Message::RetryRun(id) => retry_run(state, id),
        Message::RetryFinished(Ok(_new_run_id)) => {
            state.retrying = None;
            state.push_toast(
                tr(state, "Run retried"),
                None,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
            state.load_runs()
        }
        Message::RetryFinished(Err(error)) => {
            state.retrying = None;
            state.push_toast(
                format!("{} {error}", tr(state, "Retry failed:")),
                None,
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }

        Message::ToggleRule { rule_id, enabled } => toggle_rule(state, rule_id, enabled),
        Message::RuleToggled(Ok(())) => {
            state.toggling = None;
            state.load_rules()
        }
        Message::RuleToggled(Err(error)) => {
            // Revert the optimistic flip and say why.
            if let Some(pending) = state.toggling.take() {
                if let Some(rule) = state.rules.iter_mut().find(|r| r.id == pending.rule_id) {
                    rule.enabled = pending.previous;
                }
                state.push_toast(
                    format!("{} {error}", tr(state, "Failed to toggle rule:")),
                    None,
                    ToastTone::Error,
                    Duration::from_millis(6000),
                    None,
                );
            }
            iced::Task::none()
        }

        Message::Undo => undo_last(state),
        Message::UndoFinished(Ok(outcome)) => {
            state.undo_event_id = None;
            let (title, description) = match outcome {
                UndoOutcome::Restored(path) => (
                    tr(state, "Undo restored the file"),
                    Some(path),
                ),
                UndoOutcome::Removed(path) => (
                    tr(state, "Undo removed the Inbox copy"),
                    Some(path),
                ),
            };
            state.push_toast(title, description, ToastTone::Success, Duration::from_millis(3000), None);
            iced::Task::none()
        }
        Message::UndoFinished(Err(error)) => {
            state.undo_event_id = None;
            state.push_toast(
                format!("{} {error}", tr(state, "Undo failed:")),
                None,
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }

        Message::DismissToast(id) => {
            state.toasts.retain(|toast| toast.id != id);
            iced::Task::none()
        }

        Message::FilesHovered => {
            state.drop_hovering = true;
            iced::Task::none()
        }
        Message::FilesHoveredLeft => {
            state.drop_hovering = false;
            iced::Task::none()
        }
        Message::FileDropped(path) => {
            state.drop_hovering = false;
            state.drop_batch.push(path);
            // The batch closes on a tick. Request one immediately so a single
            // file ingests without waiting for the subscription to rebuild.
            iced::Task::none()
        }

        Message::IngestFinished(Ok(results)) => {
            let count = results.len();
            let locale = state.locale();
            let undo_entry = state.runtime.as_ref().and_then(|r| r.latest_undo());

            // Remember the event so the toast's undo button has something to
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

            if count > 0 {
                state.push_toast(
                    format!(
                        "{} {}",
                        count,
                        crate::i18n::tr(locale, "Files added to Inbox")
                    ),
                    None,
                    ToastTone::Success,
                    Duration::from_secs(state.undo_window_secs() as u64),
                    action,
                );
            }

            state.refresh()
        }
        Message::IngestFinished(Err(error)) => {
            state.push_toast(
                error,
                None,
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }

        Message::BusEvent(event_type) if event_type.starts_with("RUN_") || event_type == "UNDO_DONE" => {
            state.refresh()
        }
        Message::BusEvent(_) => iced::Task::none(),

        Message::BusLagged => {
            // Missed events mean the list may be stale; reload from the source.
            state.refresh()
        }

        Message::DropBatchElapsed => ingest_batch_now(state),

        Message::Tick => {
            state.now = Utc::now();
            state.expire_toasts(Instant::now());
            iced::Task::none()
        }

        Message::KeyPressed(shortcut) => handle_shortcut(state, shortcut),
    }
}

impl App {
    /// Load persisted settings.
    fn load_settings(&mut self) -> iced::Task<Message> {
        let Some(runtime) = self.runtime.clone() else {
            return iced::Task::none();
        };

        iced::Task::perform(
            async move {
                runtime
                    .load_settings()
                    .await
                    .map(Box::new)
                    .map_err(|e| e.to_string())
            },
            Message::SettingsLoaded,
        )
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
fn undo_last(state: &mut App) -> iced::Task<Message> {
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
fn ingest_paths(state: &mut App, paths: Vec<PathBuf>) -> iced::Task<Message> {
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };

    iced::Task::perform(
        async move { runtime.ingest_paths(paths, None).await.map_err(|e| e.to_string()) },
        Message::IngestFinished,
    )
}

/// Ingest whatever the drop batch collected, clearing the batch first.
pub(crate) fn ingest_batch_now(state: &mut App) -> iced::Task<Message> {
    let paths = state.drop_batch.take();
    if paths.is_empty() {
        return iced::Task::none();
    }
    ingest_paths(state, paths)
}

/// Apply a keyboard shortcut.
fn handle_shortcut(state: &mut App, shortcut: crate::keyboard::Shortcut) -> iced::Task<Message> {
    match shortcut {
        crate::keyboard::Shortcut::Settings => {
            state.pane = Pane::General;
            iced::Task::none()
        }
        crate::keyboard::Shortcut::Undo => undo_last(state),
    }
}

/// Translate for the current state.
fn tr(state: &App, key: &str) -> String {
    crate::i18n::tr(state.locale(), key)
}
