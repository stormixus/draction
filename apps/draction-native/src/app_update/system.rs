//! System actions: the token rotation, the platform openers, the Advanced
//! pane's reset and the two confirmed destructive actions, and the About
//! pane's update/release-notes buttons.

use std::time::Duration;

use crate::app::{App, ConfirmAction, Message, ToastTone};

/// The system-action messages.
pub(super) fn handle(state: &mut App, message: &Message) -> Option<iced::Task<Message>> {
    match message {
        Message::RotateToken => Some(rotate_token(state)),
        Message::TokenRotated(Ok(token)) => {
            state.token = Some(token.clone());
            state.push_toast(
                super::tr(state, "Bearer token rotated"),
                None,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
            Some(iced::Task::none())
        }
        Message::TokenRotated(Err(error)) => {
            state.push_toast(
                super::tr(state, "Could not rotate token"),
                Some(error.clone()),
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            Some(iced::Task::none())
        }
        Message::RevealPath(path) => Some(reveal_path(state, path.clone())),
        Message::RevealFinished(result) => {
            Some(open_finished(state, result.clone(), "Database revealed"))
        }
        Message::OpenPath(path) => Some(open_path(state, path.clone())),
        Message::OpenFinished(result) => {
            Some(open_finished(state, result.clone(), "Log folder opened"))
        }
        Message::ViewOnGitHub => Some(iced::Task::perform(
            async { open_target(std::path::Path::new(crate::update_check::REPO_URL), false) },
            Message::GitHubOpened,
        )),
        Message::GitHubOpened(Ok(())) => Some(iced::Task::none()),
        Message::GitHubOpened(Err(error)) => {
            state.push_toast(
                super::tr(state, "Command failed"),
                Some(error.clone()),
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            Some(iced::Task::none())
        }
        Message::ResetDefaults => Some(reset_defaults(state)),
        Message::ResetFinished(result) => Some(reset_finished(state, result.clone())),
        Message::ConfirmRequested(action) => {
            state.confirm = Some(*action);
            Some(iced::Task::none())
        }
        Message::ConfirmCancel => {
            state.confirm = None;
            Some(iced::Task::none())
        }
        Message::ConfirmProceed => Some(confirm_proceed(state)),
        Message::DangerFinished(result) => Some(danger_finished(state, result.clone())),
        Message::CheckUpdates => {
            // If already checking, do nothing.
            if state.update_status == crate::update_check::Status::Checking {
                return Some(iced::Task::none());
            }
            state.update_status = crate::update_check::Status::Checking;
            Some(iced::Task::perform(
                async { crate::update_check::check(env!("CARGO_PKG_VERSION")).await },
                Message::UpdateChecked,
            ))
        }
        Message::UpdateChecked(result) => {
            match result {
                Ok(crate::update_check::Outcome::UpToDate) => {
                    state.update_status = crate::update_check::Status::Idle;
                    state.push_toast(
                        super::tr(state, "Draction is up to date"),
                        Some(format!("v{}", env!("CARGO_PKG_VERSION"))),
                        ToastTone::Success,
                        Duration::from_millis(3000),
                        None,
                    );
                }
                Ok(crate::update_check::Outcome::NoReleases) => {
                    state.update_status = crate::update_check::Status::Idle;
                    state.push_toast(
                        super::tr(state, "No release has been published yet."),
                        None,
                        ToastTone::Default,
                        Duration::from_millis(3000),
                        None,
                    );
                }
                Ok(crate::update_check::Outcome::Available(release)) => {
                    let url = release.url.clone();
                    let version = release.version.clone();
                    state.update_status = crate::update_check::Status::Available(release.clone());
                    state.push_toast(
                        super::tr(state, "A new version is available"),
                        Some(format!("v{version}")),
                        ToastTone::Default,
                        Duration::from_millis(8000),
                        Some(crate::app_message::ToastAction {
                            label: super::tr(state, "Open release page"),
                            message: std::sync::Arc::new(Message::OpenReleasePage(url)),
                        }),
                    );
                }
                Err(e) => {
                    state.update_status = crate::update_check::Status::Idle;
                    state.push_toast(
                        super::tr(state, "Could not check for updates"),
                        Some(e.clone()),
                        ToastTone::Error,
                        Duration::from_millis(6000),
                        None,
                    );
                }
            }
            Some(iced::Task::none())
        }
        Message::OpenReleasePage(url) => Some(iced::Task::perform(
            {
                let url = url.clone();
                async move { open_target(std::path::Path::new(&url), false) }
            },
            Message::GitHubOpened,
        )),
        Message::ShowReleaseNotes => Some(iced::Task::perform(
            async { open_target(std::path::Path::new(crate::update_check::RELEASES_URL), false) },
            Message::GitHubOpened,
        )),
        _ => None,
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
                super::tr(state, success),
                None,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
        }
        Err(error) => {
            state.push_toast(
                super::tr(state, "Command failed"),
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
                super::tr(state, "Settings reset"),
                None,
                ToastTone::Success,
                Duration::from_millis(3000),
                None,
            );
            state.load_settings()
        }
        Err(error) => {
            state.push_toast(
                super::tr(state, "Reset failed"),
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
                super::tr(state, success),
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
                super::tr(state, "Command failed"),
                Some(error),
                ToastTone::Error,
                Duration::from_millis(6000),
                None,
            );
            iced::Task::none()
        }
    }
}