//! Message handling: the state transitions behind every [`Message`].
//!
//! Kept apart from [`crate::app`] so the state shape and the transition logic
//! can each be read on their own.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use draction_app_core::IngestResult;
use draction_domain::settings::Settings;

use super::app::{
    draky_config, draky_scale, App, ConfirmAction, Message, RuleToggle, SettingsField, TextEdit,
    ToastAction, ToastTone, UndoOutcome, TEXT_DEBOUNCE,
};
use crate::i18n::Locale;
use crate::overlay::anim::State as DrakyState;
use crate::overlay::behavior::{self, Personality, Phase};
use crate::overlay::platform;
use crate::overlay::position;
use crate::overlay::BASE_SIZE;
use crate::widgets::nav_item::Pane;

pub fn update(state: &mut App, message: Message) -> iced::Task<Message> {
    match message {
        Message::Bootstrapped(Ok(runtime)) => {
            // The Connections pane masks this token; rotation replaces it.
            state.token = Some(runtime.current_auth_token());
            // Snapshot mode against a temp base dir seeds realistic runs so the
            // Runs pane, the detail modal and the undo toast have content.
            if crate::snapshot_seed::should_seed() {
                crate::snapshot_seed::seed(&runtime);
            }
            state.runtime = Some(runtime);
            let task = state.load_settings();
            iced::Task::batch([task, state.refresh()])
        }
        Message::Bootstrapped(Err(error)) => {
            state.boot_error = Some(error);
            iced::Task::none()
        }
        Message::SettingsLoaded(Ok(settings)) => {
            let loaded = *settings;
            state.settings_persisted = Some(loaded.clone());
            state.settings = Some(loaded.clone());
            state.refresh_tokens();
            state.draky_preview.set_config(draky_config(&loaded));
            state.overlay.set_config(draky_config(&loaded));
            // Undo limits and the log level take effect at boot, not only
            // after the first save.
            if let Some(runtime) = state.runtime.as_ref() {
                runtime.apply_undo_limits(&loaded);
            }
            sync_log_level(state);
            sync_tray(state);

            // The main window opens here rather than at boot, so
            // `run_minimized` can start with only the overlay and the tray.
            // Snapshot mode always needs it to capture the panes.
            let mut tasks: Vec<iced::Task<Message>> = Vec::new();
            let snapshot_dir = crate::snapshot::dir_from_env();
            if snapshot_dir.is_some() || !loaded.run_minimized {
                tasks.push(open_main_window(state));
            }

            // Snapshot mode takes over once the settings are in memory: the
            // first shot is applied and the capture sequence starts. After the
            // pane shots it renders the Draky contact sheet and screenshots
            // the overlay window.
            if let Some(dir) = snapshot_dir {
                tracing::info!(dir = %dir.display(), "snapshot mode starting");
                tasks.push(crate::snapshot::start(state, dir));
                return iced::Task::batch(tasks);
            }

            // The overlay opens at start when the settings ask for it.
            if loaded.show_draky_on_launch && loaded.draky_overlay_visible {
                tasks.push(open_overlay(state));
            }
            iced::Task::batch(tasks)
        }
        Message::SettingsLoaded(Err(_)) => iced::Task::none(),

        Message::SettingChanged(field) => setting_changed(state, field),
        Message::SettingsSaved(result) => settings_saved(state, result),
        Message::TextChanged(field) => text_changed(state, field),
        Message::TextCommit => text_commit(state),
        Message::DrakyPositionReset => draky_position_reset(state),
        Message::DrakyWave => {
            state.draky_preview.wave();
            iced::Task::none()
        }
        Message::DrakyPreviewTick => {
            state.draky_preview.tick();
            iced::Task::none()
        }
        Message::OverlayPressed => overlay_pressed(state),
        Message::OverlayOpenMain => match state.window_id {
            Some(main) => iced::window::gain_focus(main),
            None => iced::Task::none(),
        },
        Message::OverlayFilesHovered => {
            state.overlay.hover();
            iced::Task::none()
        }
        Message::OverlayFilesHoveredLeft => {
            state.overlay.leave();
            iced::Task::none()
        }
        Message::OverlayFileDropped(path) => {
            state.overlay.mark_activity();
            // The first file of the batch starts the eat: the flow moves to
            // Eating, the chew frames follow the file type and the reaction
            // bubble shows. Later files just join the batch.
            if state.drop_batch.paths.is_empty() {
                let is_dir = path.is_dir();
                let (personality, locale) = overlay_voice(state);
                let generation = state.overlay.drop_started(&path, is_dir, personality, locale);
                state.drop_batch.set_overlay_generation(generation);
            }
            state.drop_batch.push(path);
            iced::Task::none()
        }
        Message::OverlayWindowOpened => overlay_window_opened(state),
        Message::OverlayWindowClosed => {
            state.overlay.window_id = None;
            iced::Task::none()
        }
        Message::OverlayMoved(point) => {
            state.overlay.record_move([point.x, point.y]);
            iced::Task::none()
        }
        Message::OverlayTick => {
            state.overlay.tick();
            state.overlay.check_sleep();
            iced::Task::none()
        }
        Message::OverlaySettleCheck => overlay_settle(state),
        Message::OverlaySnapStep => overlay_snap_step(state),
        Message::OverlayMonitorSize(size) => {
            state.overlay.set_monitor_size(size.map(|s| [s.width, s.height]));
            iced::Task::none()
        }
        Message::ScopeDraftChanged(value) => {
            state.scope_draft = value;
            iced::Task::none()
        }
        Message::AddScope => add_scope(state),
        Message::SystemTheme(mode) => {
            state.system_mode = Some(mode);
            state.refresh_tokens();
            iced::Task::none()
        }
        Message::RotateToken => rotate_token(state),
        Message::TokenRotated(Ok(token)) => {
            state.token = Some(token);
            state.push_toast(
                tr(state, "Bearer token rotated"),
                None,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
            iced::Task::none()
        }
        Message::TokenRotated(Err(error)) => {
            state.push_toast(
                tr(state, "Could not rotate token"),
                Some(error),
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }
        Message::RevealPath(path) => reveal_path(state, path),
        Message::RevealFinished(result) => open_finished(state, result, "Database revealed"),
        Message::OpenPath(path) => open_path(state, path),
        Message::OpenFinished(result) => open_finished(state, result, "Log folder opened"),
        Message::ViewOnGitHub => {
            iced::Task::perform(
                async { open_target(std::path::Path::new("https://github.com"), false) },
                Message::GitHubOpened,
            )
        }
        Message::GitHubOpened(Ok(())) => iced::Task::none(),
        Message::GitHubOpened(Err(error)) => {
            state.push_toast(
                tr(state, "Command failed"),
                Some(error),
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }
        Message::ResetDefaults => reset_defaults(state),
        Message::ResetFinished(result) => reset_finished(state, result),
        Message::ConfirmRequested(action) => {
            state.confirm = Some(action);
            iced::Task::none()
        }
        Message::ConfirmCancel => {
            state.confirm = None;
            iced::Task::none()
        }
        Message::ConfirmProceed => confirm_proceed(state),
        Message::DangerFinished(result) => danger_finished(state, result),
        Message::CheckUpdates => {
            // This build has no update channel, so the button says so instead
            // of claiming the app is up to date.
            state.push_toast(
                tr(state, "This build has no update channel."),
                None,
                ToastTone::Default,
                Duration::from_millis(3000),
                None,
            );
            iced::Task::none()
        }
        Message::ShowReleaseNotes => {
            state.push_toast(
                tr(state, "Release notes"),
                Some(tr(state, "No bundled release notes yet.")),
                ToastTone::Default,
                Duration::from_millis(3000),
                None,
            );
            iced::Task::none()
        }
        Message::TextDebounceElapsed => {
            // The stream ticks every `TEXT_DEBOUNCE` from the moment the edit
            // opened, so it can fire while the user is still typing. Commit
            // only once the window measured from the *last* keystroke closed.
            let closed = state
                .text_edit
                .as_ref()
                .is_some_and(|edit| Instant::now() >= edit.closes_at);
            if closed {
                text_commit(state)
            } else {
                iced::Task::none()
            }
        }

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
            state.filter = filter;
            iced::Task::none()
        }

        Message::OpenRun(id) => {
            state.selected_run = Some(id);
            iced::Task::none()
        }
        Message::CloseDialog => {
            state.selected_run = None;
            // The confirm dialog's backdrop and close button are its Cancel.
            state.confirm = None;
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
            sync_tray(state);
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
            sync_tray(state);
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

        Message::IngestFinished(tag, result) => {
            // Only the current overlay ingest's result clears the generation;
            // a stale one (an interrupted drop) leaves the newer ingest's
            // progress subscription alone.
            if let Some((generation, _)) = tag
                && state.overlay_ingest_generation == Some(generation)
            {
                state.overlay_ingest_generation = None;
            }
            match tag {
                // An overlay drop: the verdict drives Draky's phase and the
                // overlay's own toast bubble, not the main window's stack.
                Some((generation, dropped)) => overlay_ingest_finished(state, generation, dropped, result),
                // A main-window drop: the shared toast stack, as before, but
                // honouring the two toast toggles.
                None => match result {
                    Ok(results) => main_window_ingest_success(state, results),
                    Err(error) => {
                        let toast_on_failure = state
                            .settings
                            .as_ref()
                            .map(|s| s.toast_on_failure)
                            .unwrap_or(true);
                        if toast_on_failure {
                            state.push_toast(
                                error,
                                None,
                                ToastTone::Error,
                                Duration::from_millis(6000),
                                None,
                            );
                        }
                        iced::Task::none()
                    }
                },
            }
        }
        Message::IngestProgress(generation, percent) => {
            // Only the current drop's progress is shown; a stale channel's
            // tail is ignored.
            if generation == state.overlay.flow.generation() {
                state.overlay.ingest_progress(percent);
            }
            iced::Task::none()
        }

        Message::BusEvent(event_type) => {
            let mut task = iced::Task::none();
            if event_type.starts_with("RUN_") || event_type == "UNDO_DONE" {
                task = state.refresh();
            }
            // A second instance asked the running one to show its window.
            if event_type == "UI_SHOW" {
                tracing::info!("UI_SHOW received: bringing the main window forward");
                task = show_main_window(state);
            }
            // The overlay reacts to the bus while its window is open.
            if state.overlay.window_id.is_some() {
                match event_type.as_str() {
                    // RUN_FAILED overrides a success (the spec).
                    "RUN_FAILED" => {
                        let (personality, locale) = overlay_voice(state);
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
            task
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
                    message,
                    None,
                    ToastTone::Error,
                    Duration::from_millis(6000),
                    None,
                );
            }
            iced::Task::none()
        }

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

        Message::SnapshotCapture => crate::snapshot::capture(state),
        Message::SnapshotShot(screenshot) => crate::snapshot::shot(state, &screenshot),
        Message::SnapshotSheetOpened => crate::snapshot::sheet_opened(),
        Message::SnapshotAnimOpened => crate::snapshot::anim_opened(),
        Message::SnapshotGifEncoded(result) => crate::snapshot::gif_encoded(state, result),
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
            iced::Task::none()
        }
        Message::Tray(action) => tray_action(state, action),
        Message::MainCloseRequested => hide_main_window(state),
        Message::QuitFinished => iced::exit(),
    }
}

/// What a tray menu click does.
fn tray_action(state: &mut App, action: crate::tray::TrayAction) -> iced::Task<Message> {
    match action {
        crate::tray::TrayAction::Open => show_main_window(state),
        crate::tray::TrayAction::ToggleDraky => {
            let visible = state
                .settings
                .as_ref()
                .is_some_and(|s| s.draky_overlay_visible);
            setting_changed(state, SettingsField::DrakyOverlayVisible(!visible))
        }
        crate::tray::TrayAction::Undo => undo_last(state),
        crate::tray::TrayAction::Settings => {
            state.pane = Pane::General;
            show_main_window(state)
        }
        crate::tray::TrayAction::Quit => quit_gracefully(state),
    }
}

/// Quit: drain the active runs through the lifecycle shutdown (capped at 5 s),
/// then exit. Without a runtime there is nothing to drain, so the process just
/// exits.
fn quit_gracefully(state: &mut App) -> iced::Task<Message> {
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
fn sync_tray(state: &mut App) {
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
fn rebuild_tray(state: &mut App) {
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

/// Apply a settings change optimistically, then persist it.
///
/// Mirrors `updateSetting` in the React settings store: the UI moves before
/// the write lands, and a failed write reverts to the last persisted state.
fn setting_changed(state: &mut App, field: SettingsField) -> iced::Task<Message> {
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
        state.overlay.set_config(draky_config(settings));
    }

    // The tray and app menu labels follow the language; the Draky label and
    // the undo flag follow the state.
    if matches!(field, SettingsField::Language(_)) {
        rebuild_tray(state);
    } else {
        sync_tray(state);
    }

    let overlay_task = match overlay_visible {
        Some(true) => open_overlay(state),
        Some(false) => close_overlay(state),
        None => iced::Task::none(),
    };
    let window_task = match run_minimized {
        Some(true) => hide_main_window(state),
        Some(false) => show_main_window(state),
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
            tr(state, "Launch at login could not be changed"),
            Some(error),
            ToastTone::Error,
            Duration::from_millis(6000),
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

/// Rotate the API bearer token.
fn rotate_token(state: &mut App) -> iced::Task<Message> {
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };
    iced::Task::perform(
        async move { runtime.rotate_auth_token().await.map_err(|e| e.to_string()) },
        Message::TokenRotated,
    )
}

/// Reveal a path in the file manager, mirroring the Tauri `reveal_path`.
fn reveal_path(state: &mut App, path: String) -> iced::Task<Message> {
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };
    let target = runtime.expand_path(&path);
    iced::Task::perform(async move { open_target(&target, true) }, Message::RevealFinished)
}

/// Open a path with the platform opener, mirroring the Tauri `open_path`.
fn open_path(state: &mut App, path: String) -> iced::Task<Message> {
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };
    let target = runtime.expand_path(&path);
    iced::Task::perform(async move { open_target(&target, false) }, Message::OpenFinished)
}

/// Report a finished open: the success toast names the action, the error
/// toast is the generic "Command failed" the React `runCommand` uses.
fn open_finished(
    state: &mut App,
    result: Result<(), String>,
    success: &str,
) -> iced::Task<Message> {
    match result {
        Ok(()) => {
            state.push_toast(
                tr(state, success),
                None,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
        }
        Err(error) => {
            state.push_toast(
                tr(state, "Command failed"),
                Some(error),
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
        }
    }
    iced::Task::none()
}

/// Run the platform opener on `target`, mirroring the Tauri `reveal_path`
/// and `open_path` commands. `reveal` adds `-R` on macOS, which selects the
/// item in Finder instead of opening it.
fn open_target(target: &std::path::Path, reveal: bool) -> Result<(), String> {
    // `open_path` opens a file's parent folder, matching the Tauri command.
    let target = if !reveal && target.is_file() {
        target.parent().unwrap_or(target).to_path_buf()
    } else {
        target.to_path_buf()
    };

    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        if reveal {
            c.arg("-R");
        }
        c.arg(&target);
        c
    } else if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("explorer");
        c.arg(&target);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&target);
        c
    };
    cmd.status().map_err(|e| e.to_string())?;
    Ok(())
}

/// Reset General, Inbox and Draky back to their defaults, in that order.
fn reset_defaults(state: &mut App) -> iced::Task<Message> {
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };
    iced::Task::perform(
        async move {
            for section in ["general", "inbox", "draky"] {
                runtime
                    .reset_settings_section(section)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        },
        Message::ResetFinished,
    )
}

/// Report a finished reset: success reloads the settings so the panes show
/// the defaults; failure says why.
fn reset_finished(state: &mut App, result: Result<(), String>) -> iced::Task<Message> {
    match result {
        Ok(()) => {
            state.push_toast(
                tr(state, "Settings reset"),
                None,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
            state.load_settings()
        }
        Err(error) => {
            state.push_toast(
                tr(state, "Reset failed"),
                Some(error),
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }
    }
}

/// Run the confirmed destructive action.
fn confirm_proceed(state: &mut App) -> iced::Task<Message> {
    // The runtime check comes first: without it the dialog stays open
    // instead of losing the pending action.
    let Some(runtime) = state.runtime.clone() else {
        return iced::Task::none();
    };
    let Some(action) = state.confirm.take() else {
        return iced::Task::none();
    };
    iced::Task::perform(
        async move {
            let result = match action {
                ConfirmAction::ClearDatabase => {
                    runtime.clear_history().map_err(|e| e.to_string())
                }
                ConfirmAction::EraseRuntime => runtime
                    .erase_runtime_data()
                    .await
                    .map_err(|e| e.to_string()),
            };
            result.map(|()| action)
        },
        Message::DangerFinished,
    )
}

/// Report a finished destructive action: the toast names it, then the lists
/// and the settings reload, because both actions wipe what they show.
fn danger_finished(
    state: &mut App,
    result: Result<ConfirmAction, String>,
) -> iced::Task<Message> {
    match result {
        Ok(action) => {
            let success = match action {
                ConfirmAction::ClearDatabase => "Database history cleared",
                ConfirmAction::EraseRuntime => "Runtime data erased",
            };
            state.push_toast(
                tr(state, success),
                None,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
            // Erase reseeds the settings and the rule files; clear empties
            // the runs list. Both need a reload to show the truth.
            let reload = state.load_settings();
            let refresh = state.refresh();
            iced::Task::batch([reload, refresh])
        }
        Err(error) => {
            state.push_toast(
                tr(state, "Command failed"),
                Some(error),
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }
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
            format!("{} {error}", tr(state, "Failed to save settings:")),
            None,
            ToastTone::Error,
            Duration::from_millis(6000),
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
            sync_tray(state);
            state.push_toast(
                format!("{} {error}", tr(state, "Failed to save settings:")),
                None,
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }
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
                .map_err(|e| e.to_string())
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

/// The personality and locale the overlay's phrases use.
fn overlay_voice(state: &App) -> (Personality, Locale) {
    let personality = state
        .settings
        .as_ref()
        .map(|s| Personality::from_setting(&s.draky_personality))
        .unwrap_or_default();
    (personality, state.locale())
}

/// Route an overlay drop's ingest result into the behavior flow: classify it,
/// feed the flow (which enforces the eating minimum and the `RUN_FAILED` veto)
/// and let the overlay show the outcome toast.
fn overlay_ingest_finished(
    state: &mut App,
    generation: u64,
    dropped: usize,
    result: Result<Vec<IngestResult>, String>,
) -> iced::Task<Message> {
    let verdict = match &result {
        Ok(results) => behavior::classify(dropped, results),
        Err(error) => behavior::classify_error(error),
    };
    let (personality, locale) = overlay_voice(state);
    let (toast_on_success, toast_on_failure) = state
        .settings
        .as_ref()
        .map(|s| (s.toast_on_success, s.toast_on_failure))
        .unwrap_or((true, true));

    state.overlay.ingest_finished(
        generation,
        verdict,
        personality,
        locale,
        toast_on_success,
        toast_on_failure,
    );
    // The undo flag on the tray menu follows the remembered event.
    sync_tray(state);
    // The matched rule may have created a run; refresh the lists.
    state.refresh()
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

/// A left press on the overlay: a double click opens the main window, a single
/// press drags it. The drag is a modal loop that ends on release, so the second
/// press of a double click still arrives here and is recognised.
fn overlay_pressed(state: &mut App) -> iced::Task<Message> {
    let double = state.overlay.register_press(Instant::now());
    state.overlay.mark_activity();

    if double {
        return show_main_window(state);
    }
    state.overlay.begin_drag();
    match state.overlay.window_id {
        Some(overlay) => iced::window::drag(overlay),
        None => iced::Task::none(),
    }
}

/// The overlay window finished opening: greet with a wave, apply the macOS
/// platform tweaks and learn the monitor size for the clamp and the snap.
fn overlay_window_opened(state: &mut App) -> iced::Task<Message> {
    let Some(overlay) = state.overlay.window_id else {
        return iced::Task::none();
    };
    // The overlay greets with a wave each time it opens, mirroring React's
    // wave-on-mount.
    state.overlay.greet();
    let tweaks = iced::Task::batch([
        platform::apply(overlay).discard(),
        iced::window::monitor_size(overlay).map(Message::OverlayMonitorSize),
    ]);
    // Snapshot mode: capture the overlay window once it has rendered.
    if matches!(
        state.snapshot.as_ref().map(|run| &run.stage),
        Some(crate::snapshot::Stage::Overlay)
    ) {
        return iced::Task::batch([tweaks, crate::snapshot::settle()]);
    }
    tweaks
}

/// The drag has been still long enough: clamp to the monitor, then snap to the
/// nearest corner (when enabled) or persist where the drag left it.
fn overlay_settle(state: &mut App) -> iced::Task<Message> {
    if !state.overlay.settle_due() {
        return iced::Task::none();
    }
    state.overlay.move_pending = false;
    // The drag is over: later `Moved` events (the snap animation's own) no
    // longer count towards a settle.
    state.overlay.dragging = false;

    let Some(pos) = state.overlay.position else {
        return iced::Task::none();
    };
    let scale = draky_scale(state.settings.as_ref());
    let window_size = [BASE_SIZE * scale, BASE_SIZE * scale];

    // Clamp to the monitor the window is on.
    let pos = match state.overlay.monitor_size() {
        Some(monitor) => position::clamp_to_monitor(pos, window_size, monitor),
        None => pos,
    };
    state.overlay.position = Some(pos);

    let snap_enabled = state
        .settings
        .as_ref()
        .is_some_and(|s| s.draky_snap_to_corner);
    if snap_enabled
        && let Some(monitor) = state.overlay.monitor_size()
    {
        let target = position::nearest_corner(pos, window_size, monitor);
        state.overlay.start_snap(target);
        return iced::Task::none();
    }

    // No snap: persist where the drag left it.
    persist_overlay_position(state);
    iced::Task::none()
}

/// One step of the corner-snap animation; persists the position once it lands.
fn overlay_snap_step(state: &mut App) -> iced::Task<Message> {
    let Some(overlay) = state.overlay.window_id else {
        return iced::Task::none();
    };
    let Some(pos) = state.overlay.snap_step() else {
        return iced::Task::none();
    };

    let task = iced::window::move_to(overlay, iced::Point::new(pos[0], pos[1]));
    if !state.overlay.snapping() {
        // This step landed the snap: persist the final position.
        persist_overlay_position(state);
    }
    task
}

/// Open the overlay window at the persisted position, or the default.
/// Crate-visible: the snapshot flow opens it for the overlay screenshot.
pub(crate) fn open_overlay(state: &mut App) -> iced::Task<Message> {
    if state.overlay.window_id.is_some() {
        return iced::Task::none();
    }

    let scale = draky_scale(state.settings.as_ref());
    let size = BASE_SIZE * scale;

    // The persisted position, if the overlay was ever moved.
    let persisted = state
        .runtime
        .as_ref()
        .and_then(|runtime| position::load(&runtime.base_dir).overlay_position);
    state.overlay.position = persisted;
    let position = persisted.unwrap_or(position::DEFAULT_POSITION);

    let always_on_top = state
        .settings
        .as_ref()
        .is_some_and(|s| s.draky_always_on_top);

    let (id, opened) = iced::window::open(iced::window::Settings {
        size: iced::Size::new(size, size),
        position: iced::window::Position::Specific(iced::Point::new(
            position[0], position[1],
        )),
        decorations: false,
        transparent: true,
        resizable: false,
        level: if always_on_top {
            iced::window::Level::AlwaysOnTop
        } else {
            iced::window::Level::Normal
        },
        ..iced::window::Settings::default()
    });
    state.overlay.window_id = Some(id);
    // The open task completes once the window exists, which is the reliable
    // signal to apply the platform tweaks (the window-event stream restarts
    // when the overlay id changes, so it is not a safe trigger).
    opened.map(|_| Message::OverlayWindowOpened)
}

/// Close the overlay window.
fn close_overlay(state: &mut App) -> iced::Task<Message> {
    match state.overlay.window_id.take() {
        Some(id) => iced::window::close(id),
        None => iced::Task::none(),
    }
}

/// Open the main window. It is opened with `exit_on_close_request: false`, so
/// the close button arrives as [`Message::MainCloseRequested`] and hides the
/// window instead of destroying it (step 5, item 4).
fn open_main_window(state: &mut App) -> iced::Task<Message> {
    let (id, opened) = iced::window::open(iced::window::Settings {
        size: crate::WINDOW_SIZE,
        min_size: Some(crate::WINDOW_MIN_SIZE),
        exit_on_close_request: false,
        ..iced::window::Settings::default()
    });
    state.window_id = Some(id);
    state.main_window_hidden = false;
    opened.discard()
}

/// Bring the main window back: unhide it when it was hidden, open it when it
/// is gone (run minimized, or closed on a platform without a hide API), then
/// focus it. The tray menu, the tray-icon click, the Dock icon, the overlay's
/// double click and a second instance's show request all land here.
fn show_main_window(state: &mut App) -> iced::Task<Message> {
    match state.window_id {
        Some(main) => {
            let mut tasks = vec![iced::window::gain_focus(main)];
            #[cfg(target_os = "macos")]
            if std::mem::replace(&mut state.main_window_hidden, false) {
                tasks.insert(0, crate::platform::window::show(main).discard());
            }
            iced::Task::batch(tasks)
        }
        None => open_main_window(state),
    }
}

/// Hide the main window. On macOS the window is ordered out and kept alive;
/// winit has no hide API elsewhere, so the window is closed there and the
/// daemon stays alive with the overlay and the tray — "Open Draction" reopens
/// it.
fn hide_main_window(state: &mut App) -> iced::Task<Message> {
    let Some(main) = state.window_id else {
        return iced::Task::none();
    };
    #[cfg(target_os = "macos")]
    {
        state.main_window_hidden = true;
        crate::platform::window::hide(main).discard()
    }
    #[cfg(not(target_os = "macos"))]
    {
        state.window_id = None;
        iced::window::close(main)
    }
}

/// Write the overlay's current position to `<base_dir>/ui_state.json`.
fn persist_overlay_position(state: &mut App) {
    let Some(runtime) = state.runtime.as_ref() else {
        return;
    };
    let Some(pos) = state.overlay.position else {
        return;
    };
    let mut ui_state = position::load(&runtime.base_dir);
    ui_state.overlay_position = Some(pos);
    if let Err(error) = position::save(&runtime.base_dir, &ui_state) {
        tracing::warn!(%error, "overlay position save failed");
    }
}

/// Apply a keyboard shortcut.
fn handle_shortcut(state: &mut App, shortcut: crate::keyboard::Shortcut) -> iced::Task<Message> {
    match shortcut {
        crate::keyboard::Shortcut::Settings => {
            state.pane = Pane::General;
            iced::Task::none()
        }
        crate::keyboard::Shortcut::Undo => undo_last(state),
        crate::keyboard::Shortcut::ToggleOverlay => {
            // Flip the setting; `setting_changed` opens or closes the window
            // and persists the new value, mirroring the React shortcut.
            let current = state
                .settings
                .as_ref()
                .is_some_and(|s| s.draky_overlay_visible);
            setting_changed(state, SettingsField::DrakyOverlayVisible(!current))
        }
    }
}

/// Translate for the current state.
fn tr(state: &App, key: &str) -> String {
    crate::i18n::tr(state.locale(), key)
}
