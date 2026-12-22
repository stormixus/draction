//! Settings handling: the boot arms that load the runtime and the settings,
//! the field edits, and the debounced save pipeline.

use std::time::Instant;

use draction_domain::settings::Settings;

use crate::app::{App, Message, SettingsField, TextEdit, ToastTone, draky_config, TEXT_DEBOUNCE};

use super::{bus, overlay, tray, window};

/// The settings-domain messages.
pub(super) fn handle(state: &mut App, message: &Message) -> Option<iced::Task<Message>> {
    match message {
        Message::Bootstrapped(Ok(runtime)) => {
            // The Connections pane masks this token; rotation replaces it.
            state.token = Some(runtime.current_auth_token());
            // Snapshot mode against a temp base dir seeds realistic runs so the
            // Runs pane, the detail modal and the undo toast have content.
            if crate::snapshot_seed::should_seed() {
                crate::snapshot_seed::seed(runtime);
            }
            // The native app can show the confirm-before-run modal, so it
            // registers that it can ask (step 7-2).
            runtime.enable_confirmations();
            state.runtime = Some(runtime.clone());
            // The native app's own UI state (overlay position, animation style)
            // lives in `<base_dir>/ui_state.json` (step 8-3).
            state.ui_state = crate::overlay::position::load(&runtime.base_dir);
            let task = state.load_settings();
            Some(iced::Task::batch([task, state.refresh()]))
        }
        Message::Bootstrapped(Err(error)) => {
            state.boot_error = Some(error.clone());
            Some(iced::Task::none())
        }
        Message::SettingsLoaded(Ok(settings)) => {
            let loaded = (**settings).clone();
            state.settings_persisted = Some(loaded.clone());
            state.settings = Some(loaded.clone());
            state.refresh_tokens();
            state.draky_preview.set_config(draky_config(&loaded));
            state.overlay.borrow_mut().set_config(draky_config(&loaded));
            // Install the Draky Lottie (or fall back to sprites) now that the
            // runtime and settings are in memory (step 8-3).
            state.apply_lottie();
            // Undo limits and the log level take effect at boot, not only
            // after the first save.
            if let Some(runtime) = state.runtime.as_ref() {
                runtime.apply_undo_limits(&loaded);
            }
            sync_log_level(state);
            tray::sync_tray(state);
            // Load any pending confirmations at window open, so a missed event
            // cannot lose one (step 7-2).
            bus::load_pending_confirmations(state);

            // The main window opens here rather than at boot, so
            // `run_minimized` can start with only the overlay and the tray.
            // Snapshot mode always needs it to capture the panes.
            let mut tasks: Vec<iced::Task<Message>> = Vec::new();
            let snapshot_dir = crate::snapshot::dir_from_env();
            if snapshot_dir.is_some() || !loaded.run_minimized {
                tasks.push(window::open_main_window(state));
            }

            // Snapshot mode takes over once the settings are in memory: the
            // first shot is applied and the capture sequence starts. After the
            // pane shots it renders the Draky contact sheet and screenshots
            // the overlay window. The flicker checks need no output directory.
            let flicker_only = matches!(
                crate::snapshot::only_from_env(),
                Some(crate::snapshot::Only::Flicker)
                    | Some(crate::snapshot::Only::FlickerLottie)
            );
            if let Some(dir) = snapshot_dir {
                tracing::info!(dir = %dir.display(), "snapshot mode starting");
                tasks.push(crate::snapshot::start(state, dir));
                return Some(iced::Task::batch(tasks));
            } else if flicker_only {
                tasks.push(crate::snapshot::start(state, std::path::PathBuf::new()));
                return Some(iced::Task::batch(tasks));
            }

            // The overlay opens at start when the settings ask for it.
            if loaded.show_draky_on_launch && loaded.draky_overlay_visible {
                tasks.push(overlay::open_overlay(state));
            }
            Some(iced::Task::batch(tasks))
        }
        Message::SettingsLoaded(Err(_)) => Some(iced::Task::none()),

        Message::SettingChanged(field) => Some(setting_changed(state, field.clone())),
        Message::SettingsSaved(result) => Some(settings_saved(state, result.clone())),
        Message::TextChanged(field) => Some(text_changed(state, field.clone())),
        Message::TextCommit => Some(text_commit(state)),
        Message::TextDebounceElapsed => {
            // The stream ticks every `TEXT_DEBOUNCE` from the moment the edit
            // opened, so it can fire while the user is still typing. Commit
            // only once the window measured from the *last* keystroke closed.
            let closed = state
                .text_edit
                .as_ref()
                .is_some_and(|edit| Instant::now() >= edit.closes_at);
            if closed {
                Some(text_commit(state))
            } else {
                Some(iced::Task::none())
            }
        }
        Message::DrakyPositionReset => Some(draky_position_reset(state)),
        Message::AnimationStyleChanged(style) => Some(animation_style_changed(state, *style)),
        Message::DrakyReloadLottie => {
            // Re-read the Lottie override file and re-apply the backend.
            state.apply_lottie();
            Some(iced::Task::none())
        }
        Message::ScopeDraftChanged(value) => {
            state.scope_draft = value.clone();
            Some(iced::Task::none())
        }
        Message::AddScope => Some(add_scope(state)),
        Message::SystemTheme(mode) => {
            state.system_mode = Some(*mode);
            state.refresh_tokens();
            Some(iced::Task::none())
        }
        _ => None,
    }
}

/// Apply a settings change optimistically, then persist it.
///
/// Mirrors `updateSetting` in the React settings store: the UI moves before
/// the write lands, and a failed write reverts to the last persisted state.
pub(super) fn setting_changed(state: &mut App, field: SettingsField) -> iced::Task<Message> {
    // Launch at login touches the platform login item: the platform call runs
    // first, so a failure leaves the switch where it was and shows the error,
    // and nothing is saved.
    if let SettingsField::LaunchAtLogin(value) = &field {
        return launch_at_login_changed(state, *value);
    }

    let Some(settings) = state.settings.as_mut() else {
        return iced::Task::none();
    };

    // The overlay visibility flag opens or closes the overlay window; the
    // run-minimized flag hides or shows the main window.
    let overlay_visible = match &field {
        SettingsField::DrakyOverlayVisible(value) => Some(*value),
        _ => None,
    };
    let run_minimized = match &field {
        SettingsField::RunMinimized(value) => Some(*value),
        _ => None,
    };

    field.apply(settings);
    // Theme and accent drive the tokens; language drives every label.
    state.refresh_tokens();
    state.settings_dirty = true;
    sync_log_level(state);
    // The Draky flags feed the preview and the overlay engines.
    if let Some(settings) = &state.settings {
        state.draky_preview.set_config(draky_config(settings));
        state.overlay.borrow_mut().set_config(draky_config(settings));
    }

    // The tray and app menu labels follow the language; the Draky label and
    // the undo flag follow the state.
    if matches!(field, SettingsField::Language(_)) {
        tray::rebuild_tray(state);
    } else {
        tray::sync_tray(state);
    }

    let overlay_task = match overlay_visible {
        Some(true) => overlay::open_overlay(state),
        Some(false) => overlay::close_overlay(state),
        None => iced::Task::none(),
    };
    let window_task = match run_minimized {
        Some(true) => window::hide_main_window(state),
        Some(false) => window::show_main_window(state),
        None => iced::Task::none(),
    };
    let save = maybe_start_save(state);
    iced::Task::batch([overlay_task, window_task, save])
}

/// Apply the launch-at-login switch: the platform login item changes first, so
/// a failure reverts nothing (the switch never moved) and shows the error.
fn launch_at_login_changed(state: &mut App, value: bool) -> iced::Task<Message> {
    if let Err(error) = crate::platform::login_item::apply(value) {
        state.push_toast(
            super::tr(state, "Launch at login could not be changed"),
            Some(error),
            ToastTone::Error,
            std::time::Duration::from_millis(6000),
            None,
        );
        return iced::Task::none();
    }
    let Some(settings) = state.settings.as_mut() else {
        return iced::Task::none();
    };
    settings.launch_at_login = value;
    state.settings_dirty = true;
    maybe_start_save(state)
}

/// Apply a keystroke in a text settings field, but do not save yet.
///
/// The value lands in `settings` at once so the input keeps tracking it, and
/// the save waits for [`Message::TextCommit`] (Enter) or the debounce window.
fn text_changed(state: &mut App, field: SettingsField) -> iced::Task<Message> {
    let Some(settings) = state.settings.as_mut() else {
        return iced::Task::none();
    };
    field.apply(settings);
    state.refresh_tokens();
    state.settings_dirty = true;
    state.text_edit = Some(TextEdit {
        closes_at: Instant::now() + TEXT_DEBOUNCE,
    });
    iced::Task::none()
}

/// Save a pending text edit now, clearing the debounce window.
fn text_commit(state: &mut App) -> iced::Task<Message> {
    if state.text_edit.is_none() {
        return iced::Task::none();
    }
    state.text_edit = None;
    maybe_start_save(state)
}

/// The Draky hero card's "Reset position": the React pane writes three fields
/// at once, so this applies them together and saves once.
fn draky_position_reset(state: &mut App) -> iced::Task<Message> {
    let Some(settings) = state.settings.as_mut() else {
        return iced::Task::none();
    };
    settings.draky_size = "medium".to_string();
    settings.draky_overlay_visible = true;
    settings.draky_snap_to_corner = true;

    state.refresh_tokens();
    state.settings_dirty = true;
    maybe_start_save(state)
}

/// The Draky pane's "Animation style" option (step 8-3): persist it in the
/// native app's own `ui_state.json` and re-apply the animation backend.
fn animation_style_changed(
    state: &mut App,
    style: crate::overlay::lottie::AnimationStyle,
) -> iced::Task<Message> {
    state.ui_state.animation_style = style;
    if let Some(runtime) = state.runtime.as_ref()
        && let Err(error) =
            crate::overlay::position::save(&runtime.base_dir, &state.ui_state)
    {
        tracing::warn!(%error, "ui_state save failed");
    }
    state.apply_lottie();
    iced::Task::none()
}

/// Append the Safety pane's draft path to `allowed_path_scopes`.
///
/// Mirrors the React `Add` button: a blank or already-listed path does nothing.
fn add_scope(state: &mut App) -> iced::Task<Message> {
    let scope = state.scope_draft.trim().to_string();
    if scope.is_empty() {
        return iced::Task::none();
    }

    let Some(settings) = state.settings.as_mut() else {
        return iced::Task::none();
    };
    if settings.allowed_path_scopes.contains(&scope) {
        return iced::Task::none();
    }
    settings.allowed_path_scopes.push(scope);

    state.settings_dirty = true;
    maybe_start_save(state)
}

/// Push the current settings' log level into the tracing subscriber.
fn sync_log_level(state: &App) {
    if let Some(settings) = &state.settings {
        crate::logging::apply(&settings.log_level);
    }
}

/// Start a settings save unless one is already in flight.
///
/// Saves are serialised: while one runs, further changes only set the dirty
/// flag, and the next save snapshots the latest state. That is what keeps an
/// older save from overwriting a newer one.
fn maybe_start_save(state: &mut App) -> iced::Task<Message> {
    if state.settings_saving || !state.settings_dirty {
        return iced::Task::none();
    }
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };
    let Some(snapshot) = state.settings.clone() else {
        return iced::Task::none();
    };

    // The same limits the HTTP API enforces. An invalid value never reaches the
    // disk: the UI goes back to what is persisted and says why.
    if let Err(error) = draction_app_core::settings_ops::validate_settings(&snapshot) {
        state.settings_dirty = false;
        if let Some(persisted) = state.settings_persisted.clone() {
            state.settings = Some(persisted);
            state.refresh_tokens();
        }
        state.push_toast(
            format!("{} {error}", super::tr(state, "Failed to save settings:")),
            None,
            ToastTone::Error,
            std::time::Duration::from_millis(6000),
            None,
        );
        return iced::Task::none();
    }

    state.settings_saving = true;
    state.settings_dirty = false;

    iced::Task::perform(
        async move {
            runtime
                .save_settings(&snapshot)
                .await
                .map(|()| Box::new(snapshot))
                .map_err(|e| e.to_string())
        },
        Message::SettingsSaved,
    )
}

/// Handle a finished save: record what reached the disk, revert on failure,
/// and start the queued save when one is pending.
fn settings_saved(
    state: &mut App,
    result: Result<Box<Settings>, String>,
) -> iced::Task<Message> {
    state.settings_saving = false;

    match result {
        Ok(persisted) => {
            state.settings_persisted = Some(*persisted);
            // Changes that arrived during the save start the next one now,
            // with the latest state as the snapshot.
            maybe_start_save(state)
        }
        Err(error) => {
            // Revert to what is actually on disk and say why.
            if let Some(persisted) = state.settings_persisted.clone() {
                state.settings = Some(persisted);
                state.refresh_tokens();
            }
            state.settings_dirty = false;
            // The reverted settings may carry a different log level.
            sync_log_level(state);
            tray::sync_tray(state);
            state.push_toast(
                format!("{} {error}", super::tr(state, "Failed to save settings:")),
                None,
                ToastTone::Error,
                std::time::Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }
    }
}

impl App {
    /// Load persisted settings.
    pub(super) fn load_settings(&mut self) -> iced::Task<Message> {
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