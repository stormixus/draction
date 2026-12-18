//! The tray and the macOS app menu: the install message, the menu actions,
//! the graceful quit and the menu sync/rebuild helpers the other domains call.

use std::time::Duration;

use crate::app::{App, Message, SettingsField};
use crate::widgets::nav_item::Pane;

use super::{ingest, settings, window};

/// The tray-domain messages.
pub(super) fn handle(state: &mut App, message: &Message) -> Option<iced::Task<Message>> {
    match message {
        Message::DesktopIntegration => {
            // The tray needs the event loop running on the main thread, which
            // `update` is; a failure here (no system tray) is not fatal.
            if state.tray.is_none() {
                let draky_visible = state
                    .settings
                    .as_ref()
                    .is_some_and(|s| s.draky_overlay_visible);
                match crate::tray::install(state.locale(), draky_visible, state.undo_available()) {
                    Ok(tray) => {
                        state.tray = Some(tray);
                        // The Dock handler forwards through the tray's channel,
                        // so it is installed only once the tray exists (step 5,
                        // item 4). A failure here is not fatal.
                        #[cfg(target_os = "macos")]
                        if let Err(error) = crate::platform::dock::install() {
                            tracing::warn!(%error, "the Dock reopen handler is unavailable");
                        }
                    }
                    Err(error) => tracing::warn!(%error, "the system tray is unavailable"),
                }
            }
            Some(iced::Task::none())
        }
        Message::Tray(action) => Some(tray_action(state, *action)),
        Message::QuitFinished => Some(iced::exit()),
        _ => None,
    }
}

/// What a tray menu click does.
fn tray_action(state: &mut App, action: crate::tray::TrayAction) -> iced::Task<Message> {
    match action {
        crate::tray::TrayAction::Open => window::show_main_window(state),
        crate::tray::TrayAction::ToggleDraky => {
            let visible = state
                .settings
                .as_ref()
                .is_some_and(|s| s.draky_overlay_visible);
            settings::setting_changed(state, SettingsField::DrakyOverlayVisible(!visible))
        }
        crate::tray::TrayAction::Undo => ingest::undo_last(state),
        crate::tray::TrayAction::Settings => {
            state.pane = Pane::General;
            window::show_main_window(state)
        }
        crate::tray::TrayAction::Quit => quit_gracefully(state),
    }
}

/// Quit: drain the active runs through the lifecycle shutdown (capped at 5 s),
/// then exit. Without a runtime there is nothing to drain, so the process just
/// exits.
pub(super) fn quit_gracefully(state: &mut App) -> iced::Task<Message> {
    let Some(runtime) = state.runtime.clone() else {
        return iced::exit();
    };
    iced::Task::perform(
        async move {
            let _ = tokio::time::timeout(
                Duration::from_secs(5),
                draction_lifecycle::shutdown::graceful_shutdown(
                    runtime.db.clone(),
                    runtime.base_dir.join(".lock"),
                ),
            )
            .await;
        },
        |_| Message::QuitFinished,
    )
}

/// Refresh the tray menu's state-driven labels and enabled flags.
pub(super) fn sync_tray(state: &mut App) {
    let draky_visible = state
        .settings
        .as_ref()
        .is_some_and(|s| s.draky_overlay_visible);
    let undo_enabled = state.undo_available();
    let locale = state.locale();
    if let Some(tray) = state.tray.as_mut() {
        crate::tray::sync(tray, locale, draky_visible, undo_enabled);
    }
}

/// Rebuild the tray and app menus after a language change.
pub(super) fn rebuild_tray(state: &mut App) {
    let draky_visible = state
        .settings
        .as_ref()
        .is_some_and(|s| s.draky_overlay_visible);
    let undo_enabled = state.undo_available();
    let locale = state.locale();
    if let Some(tray) = state.tray.as_mut()
        && let Err(error) = crate::tray::rebuild(tray, locale, draky_visible, undo_enabled)
    {
        tracing::warn!(%error, "the tray menu could not be rebuilt");
    }
}