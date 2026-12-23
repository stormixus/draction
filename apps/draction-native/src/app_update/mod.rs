//! Message handling: the state transitions behind every [`Message`].
//!
//! Kept apart from [`crate::app`] so the state shape and the transition logic
//! can each be read on their own. The handlers are grouped by domain —
//! settings, system actions, the overlay window, ingest, the tray, the main
//! window and the event bus — and [`update`] dispatches to them in turn; the
//! arms that belong to no domain (pane selection, the tick, the shortcuts,
//! the snapshot messages) stay here.

use std::time::Instant;

use super::app::{App, Message, SettingsField};
use crate::overlay::anim::State as DrakyState;
use crate::widgets::nav_item::Pane;

mod bus;
mod ingest;
mod overlay;
mod settings;
mod system;
mod tray;
mod window;

// Crate-visible for the snapshot flow (the overlay screenshot) and the state
// tests (the drop batch); the dispatcher itself calls the ingest module
// directly.
pub(crate) use overlay::open_overlay;
#[cfg(test)]
pub(crate) use ingest::ingest_batch_now;

/// Translate for the current state.
pub(super) fn tr(state: &App, key: &str) -> String {
    crate::i18n::tr(state.locale(), key)
}

pub fn update(state: &mut App, message: Message) -> iced::Task<Message> {
    if let Some(task) = settings::handle(state, &message) {
        return task;
    }
    if let Some(task) = system::handle(state, &message) {
        return task;
    }
    if let Some(task) = overlay::handle(state, &message) {
        return task;
    }
    if let Some(task) = ingest::handle(state, &message) {
        return task;
    }
    if let Some(task) = tray::handle(state, &message) {
        return task;
    }
    if let Some(task) = window::handle(state, &message) {
        return task;
    }
    if let Some(task) = bus::handle(state, &message) {
        return task;
    }

    match message {
        Message::PaneSelected(pane) => {
            state.pane = pane;
            // The Draky and About panes show an animated preview; restart it in
            // the state each pane greets with — Draky idle, About waving.
            match pane {
                Pane::Draky => state.draky_preview.reset(DrakyState::Idle),
                Pane::About => state.draky_preview.reset(DrakyState::Wave),
                _ => {}
            }
            iced::Task::none()
        }
        Message::FilterSelected(filter) => {
            // The filter runs in SQL now (step 9-8a): a filter change is a
            // new list, so the loaded pages reset and the first page loads.
            state.filter = filter;
            state.runs.clear();
            state.load_runs()
        }
        Message::OpenRun(id) => {
            state.selected_run = Some(id);
            iced::Task::none()
        }
        Message::CloseDialog => {
            state.selected_run = None;
            // The confirm dialog's backdrop and close button are its Cancel.
            state.confirm = None;
            // The confirm-before-run modal's backdrop, close button and Escape
            // are its Cancel too: the front confirmation is declined (7-2).
            if let Some(front) = state.pending_confirmations.first() {
                let id = front.id.clone();
                bus::answer_confirmation(state, &id, false);
            }
            iced::Task::none()
        }
        Message::AnswerConfirmation { id, approved } => {
            bus::answer_confirmation(state, &id, approved);
            iced::Task::none()
        }
        Message::OpenSafetySettings => {
            // The run detail's path-scope block points at the Safety pane.
            state.pane = Pane::Safety;
            state.selected_run = None;
            iced::Task::none()
        }
        Message::Tick => {
            state.now = chrono::Utc::now();
            state.expire_toasts(Instant::now());
            iced::Task::none()
        }
        Message::KeyPressed(shortcut) => handle_shortcut(state, shortcut),

        Message::SnapshotCapture => crate::snapshot::capture(state),
        Message::SnapshotShot(screenshot) => crate::snapshot::shot(state, &screenshot),
        Message::SnapshotSheetOpened => crate::snapshot::sheet_opened(),
        Message::SnapshotAnimOpened => crate::snapshot::anim_opened(),
        Message::SnapshotGifEncoded(result) => crate::snapshot::gif_encoded(state, result),
        Message::SnapshotFlickerOpened => crate::snapshot_flicker::opened(state),
        Message::SnapshotFlickerCapture => {
            let window = state
                .snapshot
                .as_ref()
                .and_then(|run| run.flicker.as_ref())
                .and_then(|flicker| flicker.window);
            match window {
                Some(id) => iced::window::screenshot(id).map(Message::SnapshotFlickerShot),
                None => iced::Task::none(),
            }
        }
        Message::SnapshotFlickerShot(screenshot) => {
            crate::snapshot_flicker::shot(state, &screenshot)
        }
        Message::SnapshotFlickerLottieOpened => crate::snapshot_flicker_lottie::opened(state),
        Message::SnapshotFlickerLottieCapture => {
            let window = state
                .snapshot
                .as_ref()
                .and_then(|run| run.flicker_lottie.as_ref())
                .and_then(|flicker| flicker.window);
            match window {
                Some(id) => iced::window::screenshot(id).map(Message::SnapshotFlickerLottieShot),
                None => iced::Task::none(),
            }
        }
        Message::SnapshotFlickerLottieShot(screenshot) => {
            crate::snapshot_flicker_lottie::shot(state, &screenshot)
        }


        // Every other variant is handled by a domain module above; listing
        // them here keeps the match exhaustive, so a new variant cannot slip
        // through unnoticed.
        Message::Bootstrapped(_)
        | Message::SettingsLoaded(_)
        | Message::SettingChanged(_)
        | Message::SettingsSaved(_)
        | Message::TextChanged(_)
        | Message::TextCommit
        | Message::TextDebounceElapsed
        | Message::DrakyPositionReset
        | Message::DrakyWave
        | Message::DrakyPreviewTick
        | Message::AnimationStyleChanged(_)
        | Message::DrakyReloadLottie
        | Message::OverlayPressed
        | Message::OverlayOpenMain
        | Message::OverlayFilesHovered
        | Message::OverlayFilesHoveredLeft
        | Message::OverlayFileDropped(_)
        | Message::OverlayWindowOpened
        | Message::OverlayWindowClosed
        | Message::OverlayMoved(_)
        | Message::OverlayViewRefresh
        | Message::OverlaySettleCheck
        | Message::OverlaySnapStep
        | Message::OverlayMonitorSize(_)
        | Message::ScopeDraftChanged(_)
        | Message::AddScope
        | Message::SystemTheme(_)
        | Message::RotateToken
        | Message::TokenRotated(_)
        | Message::RevealPath(_)
        | Message::RevealFinished(_)
        | Message::OpenPath(_)
        | Message::OpenFinished(_)
        | Message::ViewOnGitHub
        | Message::GitHubOpened(_)
        | Message::ResetDefaults
        | Message::ResetFinished(_)
        | Message::ConfirmRequested(_)
        | Message::ConfirmCancel
        | Message::ConfirmProceed
        | Message::DangerFinished(_)
        | Message::CheckUpdates
        | Message::UpdateChecked(_)
        | Message::OpenReleasePage(_)
        | Message::ShowReleaseNotes
        | Message::RunsLoaded(_)
        | Message::RunsMoreLoaded(_)
        | Message::RunsCountsLoaded(_)
        | Message::RunLiveFetched(_)
        | Message::LoadMoreRuns
        | Message::RunLiveUpdate { .. }
        | Message::RulesLoaded(_)
        | Message::RefreshRuns
        | Message::RefreshRules
        | Message::RetryRun(_)
        | Message::RetryFinished(_)
        | Message::ToggleRule { .. }
        | Message::RuleToggled(_)
        | Message::Undo
        | Message::UndoFinished(_)
        | Message::DismissToast(_)
        | Message::FilesHovered
        | Message::FilesHoveredLeft
        | Message::FileDropped(_)
        | Message::IngestFinished(_, _)
        | Message::IngestProgress(_, _)
        | Message::BusEvent(_)
        | Message::BusError(_)
        | Message::BusLagged
        | Message::RunFailed { .. }
        | Message::ConfirmationRequired(_)
        | Message::ConfirmationResolved(_, _)
        | Message::DropBatchElapsed
        | Message::DesktopIntegration
        | Message::Tray(_)
        | Message::MainCloseRequested
        | Message::QuitFinished => iced::Task::none(),
    }
}

/// Apply a keyboard shortcut.
fn handle_shortcut(state: &mut App, shortcut: crate::keyboard::Shortcut) -> iced::Task<Message> {
    match shortcut {
        crate::keyboard::Shortcut::Settings => {
            state.pane = Pane::General;
            iced::Task::none()
        }
        crate::keyboard::Shortcut::Undo => ingest::undo_last(state),
        crate::keyboard::Shortcut::CloseDialog => update(state, Message::CloseDialog),
        crate::keyboard::Shortcut::ToggleOverlay => {
            // Flip the setting; `setting_changed` opens or closes the window
            // and persists the new value, mirroring the React shortcut.
            let current = state
                .settings
                .as_ref()
                .is_some_and(|s| s.draky_overlay_visible);
            settings::setting_changed(state, SettingsField::DrakyOverlayVisible(!current))
        }
        // Cmd+W closes the window the same way the close button does: it hides
        // it (the daemon stays alive with the overlay and the tray).
        crate::keyboard::Shortcut::CloseWindow => window::hide_main_window(state),
        crate::keyboard::Shortcut::Quit => tray::quit_gracefully(state),
        crate::keyboard::Shortcut::Refresh => state.refresh(),
        // Route through `PaneSelected` so the Draky/About preview reset runs.
        crate::keyboard::Shortcut::SelectPane(digit) => match Pane::from_shortcut_digit(digit) {
            Some(pane) => update(state, Message::PaneSelected(pane)),
            None => iced::Task::none(),
        },
        // iced 0.14 only makes text inputs focusable, so Tab cycles the text
        // fields; buttons and switches are not reachable by keyboard.
        crate::keyboard::Shortcut::FocusNext => iced::widget::operation::focus_next(),
        crate::keyboard::Shortcut::FocusPrevious => iced::widget::operation::focus_previous(),
    }
}