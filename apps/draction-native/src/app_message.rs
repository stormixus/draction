//! The app's message and control types: [`Message`], the settings fields the
//! panes edit, the toast stack entries and the small enums they carry.
//!
//! Kept apart from [`crate::app`] (the state shape) so each file stays small;
//! `app` re-exports everything here, so existing `crate::app::…` paths keep
//! working.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use draction_app_core::{
    ConfirmationKind, DractionRuntime, IngestResult, PendingConfirmation, RunDetail, RunsCounts,
    RunsPage, RuleSummary,
};
use draction_domain::settings::Settings;

use crate::widgets::nav_item::Pane;

/// The error arm of an ingest task. A batch-confirmation refusal keeps its
/// structured fields so the UI can build a localized toast from them instead
/// of showing the core's English message (step 7-3).
#[derive(Debug, Clone)]
pub enum IngestError {
    /// A batch confirmation was declined or unavailable.
    ConfirmationRefused {
        /// Which confirmation was refused.
        kind: ConfirmationKind,
        /// `CONFIRMATION_DECLINED` or `CONFIRMATION_UNAVAILABLE`.
        code: &'static str,
        /// The file count, for `batch_ingest`.
        file_count: Option<usize>,
    },
    /// Any other error, as its message.
    Other(String),
}

/// Which runs the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunsFilter {
    /// Every run.
    #[default]
    All,
    /// Only `completed`.
    Completed,
    /// Only `failed`.
    Failed,
    /// Only `running`.
    Running,
}

impl RunsFilter {
    /// The run status this filter keeps.
    pub fn status(self) -> crate::widgets::pill::RunStatus {
        match self {
            Self::All => crate::widgets::pill::RunStatus::Completed,
            Self::Completed => crate::widgets::pill::RunStatus::Completed,
            Self::Failed => crate::widgets::pill::RunStatus::Failed,
            Self::Running => crate::widgets::pill::RunStatus::Running,
        }
    }

    /// The SQL `runs.status` value this filter keeps, or `None` for every
    /// run (step 9-8a). The filtering happens in the database, so the pane
    /// never loads runs it will throw away.
    pub fn sql_status(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Completed => Some("completed"),
            Self::Failed => Some("failed"),
            Self::Running => Some("running"),
        }
    }

    /// The label the i18n table translates.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
            Self::Running => "Running",
        }
    }
}

/// Visual treatment of a toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToastTone {
    /// Neutral.
    #[default]
    Default,
    /// Success.
    Success,
    /// Error.
    Error,
}

/// A toast action button.
///
/// The message is boxed in an `Arc` because `Message` contains `Toast`, which
/// contains this struct — an unboxed field would make the type infinitely large,
/// and iced tasks require `Message: Send`.
#[derive(Debug, Clone)]
pub struct ToastAction {
    /// The button label.
    pub label: String,
    /// What pressing it does.
    pub message: Arc<Message>,
}

/// One entry in the toast stack.
#[derive(Debug, Clone)]
pub struct Toast {
    /// Stable id, so dismissal targets one toast.
    pub id: u64,
    /// Bold first line.
    pub title: String,
    /// Optional muted second line.
    pub description: Option<String>,
    /// Which palette treatment to use.
    pub tone: ToastTone,
    /// When the toast disappears on its own.
    pub expires_at: Instant,
    /// Optional action button.
    pub action: Option<ToastAction>,
}

/// An in-flight rule toggle, kept so the UI can revert it on failure.
#[derive(Debug, Clone)]
pub struct RuleToggle {
    /// The rule being changed.
    pub rule_id: String,
    /// The value to restore if the write fails.
    pub previous: bool,
}

/// One editable settings field.
///
/// A single message carries any change: the pane builds the variant for the
/// control it rendered, and [`SettingsField::apply`] writes the value back.
/// Variants are added as panes are ported.
#[derive(Debug, Clone)]
pub enum SettingsField {
    /// `launch_at_login`.
    LaunchAtLogin(bool),
    /// `show_draky_on_launch`.
    ShowDrakyOnLaunch(bool),
    /// `run_minimized`.
    RunMinimized(bool),
    /// `theme`: `"system"` | `"dark"` | `"light"`.
    Theme(String),
    /// `accent_color`: a `#rrggbb` hex string.
    AccentColor(String),
    /// `reduce_motion`.
    ReduceMotion(bool),
    /// `language`: `"ko"` | `"en"`.
    Language(String),
    /// `date_format`: one of the three supported patterns.
    DateFormat(String),
    /// `inbox_location`: the Inbox folder path.
    InboxLocation(String),
    /// `delete_source_after_ingest`: `true` is Move, `false` is Copy.
    DeleteSourceAfterIngest(bool),
    /// `conflict_resolution`: one of the four conflict strategies.
    ConflictResolution(String),
    /// `date_subfolders`.
    DateSubfolders(bool),
    /// `inbox_size_limit_gb`.
    InboxSizeLimitGb(u32),
    /// `auto_archive_days`; `0` is Off.
    AutoArchiveDays(u32),
    /// `undo_window_seconds`.
    UndoWindowSeconds(u32),
    /// `undo_history_depth`.
    UndoHistoryDepth(u32),
    /// `match_policy`.
    MatchPolicy(String),
    /// `concurrency`.
    Concurrency(u32),
    /// `unmatched_files_policy`.
    UnmatchedFilesPolicy(String),
    /// `node_failure_policy`.
    NodeFailurePolicy(String),
    /// `auto_retry`.
    AutoRetry(bool),
    /// `keep_partial_artifacts`.
    KeepPartialArtifacts(bool),
    /// `toast_on_success`.
    ToastOnSuccess(bool),
    /// `toast_on_failure`.
    ToastOnFailure(bool),
    /// `notification_sound`.
    NotificationSound(String),
    /// `draky_size`: `"small"` | `"medium"` | `"large"`.
    DrakySize(String),
    /// `draky_overlay_visible`.
    DrakyOverlayVisible(bool),
    /// `draky_always_on_top`.
    DrakyAlwaysOnTop(bool),
    /// `draky_snap_to_corner`.
    DrakySnapToCorner(bool),
    /// `draky_personality`.
    DrakyPersonality(String),
    /// `draky_burp_on_success`.
    DrakyBurpOnSuccess(bool),
    /// `draky_idle_behaviors`.
    DrakyIdleBehaviors(bool),
    /// `draky_file_type_munch`.
    DrakyFileTypeMunch(bool),
    /// `allowed_path_scopes`: the whole list, after a remove or an add.
    AllowedPathScopes(Vec<String>),
    /// One entry of `allowed_dangerous_nodes`.
    ///
    /// `dangerous_nodes_enabled` follows the list: true once it is non-empty.
    DangerousNode {
        /// `"exec"`, `"ssh"` or `"delete"`.
        key: String,
        /// Whether the node is allowed.
        enabled: bool,
    },
    /// One entry of `require_confirmation_for`.
    Confirmation {
        /// `"system_folders"` or `"batch_ingest"`.
        key: String,
        /// Whether the confirmation is required.
        enabled: bool,
    },
    /// `api_bind_address`.
    ApiBindAddress(String),
    /// `pairing_code`.
    PairingCode(String),
    /// `openclaw_auto_suggest_rules`.
    OpenclawAutoSuggestRules(bool),
    /// `openclaw_send_file_metadata`.
    OpenclawSendFileMetadata(bool),
    /// `log_level`: `"trace"` | `"debug"` | `"info"` | `"warn"` | `"error"`.
    LogLevel(String),
    /// `log_retention_days`.
    LogRetentionDays(u32),
}

impl SettingsField {
    /// Write the new value into `settings`.
    pub fn apply(&self, settings: &mut Settings) {
        match self {
            Self::LaunchAtLogin(value) => settings.launch_at_login = *value,
            Self::ShowDrakyOnLaunch(value) => settings.show_draky_on_launch = *value,
            Self::RunMinimized(value) => settings.run_minimized = *value,
            Self::Theme(value) => settings.theme = value.clone(),
            Self::AccentColor(value) => settings.accent_color = value.clone(),
            Self::ReduceMotion(value) => settings.reduce_motion = *value,
            Self::Language(value) => settings.language = value.clone(),
            Self::DateFormat(value) => settings.date_format = value.clone(),
            Self::InboxLocation(value) => settings.inbox_location = value.clone(),
            Self::DeleteSourceAfterIngest(value) => {
                settings.delete_source_after_ingest = *value
            }
            Self::ConflictResolution(value) => settings.conflict_resolution = value.clone(),
            Self::DateSubfolders(value) => settings.date_subfolders = *value,
            Self::InboxSizeLimitGb(value) => settings.inbox_size_limit_gb = *value,
            Self::AutoArchiveDays(value) => settings.auto_archive_days = *value,
            Self::UndoWindowSeconds(value) => settings.undo_window_seconds = *value,
            Self::UndoHistoryDepth(value) => settings.undo_history_depth = *value,
            Self::MatchPolicy(value) => settings.match_policy = value.clone(),
            Self::Concurrency(value) => settings.concurrency = *value,
            Self::UnmatchedFilesPolicy(value) => settings.unmatched_files_policy = value.clone(),
            Self::NodeFailurePolicy(value) => settings.node_failure_policy = value.clone(),
            Self::AutoRetry(value) => settings.auto_retry = *value,
            Self::KeepPartialArtifacts(value) => settings.keep_partial_artifacts = *value,
            Self::ToastOnSuccess(value) => settings.toast_on_success = *value,
            Self::ToastOnFailure(value) => settings.toast_on_failure = *value,
            Self::NotificationSound(value) => settings.notification_sound = value.clone(),
            Self::DrakySize(value) => settings.draky_size = value.clone(),
            Self::DrakyOverlayVisible(value) => settings.draky_overlay_visible = *value,
            Self::DrakyAlwaysOnTop(value) => settings.draky_always_on_top = *value,
            Self::DrakySnapToCorner(value) => settings.draky_snap_to_corner = *value,
            Self::DrakyPersonality(value) => settings.draky_personality = value.clone(),
            Self::DrakyBurpOnSuccess(value) => settings.draky_burp_on_success = *value,
            Self::DrakyIdleBehaviors(value) => settings.draky_idle_behaviors = *value,
            Self::DrakyFileTypeMunch(value) => settings.draky_file_type_munch = *value,
            Self::AllowedPathScopes(value) => settings.allowed_path_scopes = value.clone(),
            Self::DangerousNode { key, enabled } => {
                let nodes = &mut settings.allowed_dangerous_nodes;
                if *enabled {
                    if !nodes.iter().any(|node| node == key) {
                        nodes.push(key.clone());
                    }
                } else {
                    nodes.retain(|node| node != key);
                }
                // The React pane keeps the flag in step with the list.
                settings.dangerous_nodes_enabled = !nodes.is_empty();
            }
            Self::Confirmation { key, enabled } => {
                let list = &mut settings.require_confirmation_for;
                if *enabled {
                    if !list.iter().any(|entry| entry == key) {
                        list.push(key.clone());
                    }
                } else {
                    list.retain(|entry| entry != key);
                }
            }
            Self::ApiBindAddress(value) => settings.api_bind_address = value.clone(),
            Self::PairingCode(value) => settings.pairing_code = value.clone(),
            Self::OpenclawAutoSuggestRules(value) => {
                settings.openclaw_auto_suggest_rules = *value
            }
            Self::OpenclawSendFileMetadata(value) => {
                settings.openclaw_send_file_metadata = *value
            }
            Self::LogLevel(value) => settings.log_level = value.clone(),
            Self::LogRetentionDays(value) => settings.log_retention_days = *value,
        }
    }
}

/// A destructive Advanced-pane action waiting for confirmation.
///
/// The React app uses `window.confirm`; the iced port shows an in-app dialog
/// whose default button is Cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmAction {
    /// "Clear database": removes events, runs and undo history.
    ClearDatabase,
    /// "Erase Draction": deletes the whole base directory.
    EraseRuntime,
}

/// A text field whose keystrokes are still waiting to be saved.
///
/// The value itself already lives in [`Settings`] — it is applied on every
/// keystroke so the input stays in sync — and this only records *when* the
/// debounced save may start.
#[derive(Debug, Clone)]
pub struct TextEdit {
    /// When the debounce window closes.
    pub closes_at: Instant,
}

/// Every message the app reacts to.
#[derive(Debug, Clone)]
pub enum Message {
    /// The runtime finished bootstrapping.
    Bootstrapped(Result<DractionRuntime, String>),
    /// Settings finished loading.
    ///
    /// Boxed because `Settings` is far larger than every other variant; without
    /// the indirection the whole enum would carry its size.
    SettingsLoaded(Result<Box<Settings>, String>),
    /// A settings control changed; apply it optimistically and persist.
    SettingChanged(SettingsField),
    /// A settings save finished; the boxed value is what reached the disk.
    SettingsSaved(Result<Box<Settings>, String>),
    /// A keystroke in a text settings field.
    ///
    /// The value is applied at once so the input tracks the settings, but the
    /// save waits for [`Message::TextCommit`] or [`Message::TextDebounceElapsed`].
    TextChanged(SettingsField),
    /// The user pressed Enter in a text settings field: save now.
    TextCommit,
    /// The debounce stream fired; commit only if the window has really closed.
    TextDebounceElapsed,
    /// The Draky hero card's "Reset position" button.
    DrakyPositionReset,
    /// The Draky hero card's "Wave hello" button: greet, then settle to idle.
    DrakyWave,
    /// The 30 fps tick that advances the Draky preview while a preview pane is
    /// visible and `reduce_motion` is off.
    DrakyPreviewTick,
    /// The Draky pane's "Animation style" option changed (step 8-3): Smooth
    /// (Lottie) or Classic (sprites). Persisted in the native app's own
    /// `ui_state.json`.
    AnimationStyleChanged(crate::overlay::lottie::AnimationStyle),
    /// The Draky pane's "Reload" button: re-read the Lottie override file and
    /// re-apply the animation backend (step 8-3).
    DrakyReloadLottie,
    /// A left press on the overlay window: drag it, or open the main window on
    /// a double click.
    OverlayPressed,
    /// The overlay toast's "Open Draction" link: bring the main window forward.
    OverlayOpenMain,
    /// A file is hovering over the overlay window.
    OverlayFilesHovered,
    /// The drag left the overlay window.
    OverlayFilesHoveredLeft,
    /// One file dropped on the overlay window.
    OverlayFileDropped(PathBuf),
    /// The overlay window finished opening: apply the macOS platform tweaks.
    OverlayWindowOpened,
    /// The overlay window closed.
    OverlayWindowClosed,
    /// The overlay window moved to a new position.
    OverlayMoved(iced::Point),
    /// The flicker window finished opening.
    SnapshotFlickerOpened,
    /// The flicker settle elapsed: capture the flicker window.
    SnapshotFlickerCapture,
    /// A flicker capture arrived.
    SnapshotFlickerShot(iced::window::Screenshot),
    /// The Lottie flicker window finished opening.
    SnapshotFlickerLottieOpened,
    /// The Lottie flicker settle elapsed: capture the window.
    SnapshotFlickerLottieCapture,
    /// A Lottie flicker capture arrived.
    SnapshotFlickerLottieShot(iced::window::Screenshot),
    /// The overlay's sprite widget saw a view-affecting behavior transition
    /// (the outcome toast appearing or expiring, the drop phase changing) and
    /// needs the view rebuilt. The animation itself is widget-driven and does
    /// not publish this.
    OverlayViewRefresh,
    /// The overlay window stopped moving: persist its position and snap.
    OverlaySettleCheck,
    /// One step of the corner-snap animation.
    OverlaySnapStep,
    /// The monitor size arrived, for the corner snap and the clamp.
    OverlayMonitorSize(Option<iced::Size>),
    /// The Safety pane's draft path for a new scope.
    ScopeDraftChanged(String),
    /// Append the draft path to `allowed_path_scopes`.
    AddScope,
    /// The OS theme changed while `settings.theme` follows the system.
    SystemTheme(iced::theme::Mode),
    /// The Connections pane's "Rotate" button.
    RotateToken,
    /// A token rotation finished.
    TokenRotated(Result<String, String>),
    /// Reveal a path in the file manager.
    RevealPath(String),
    /// A reveal finished.
    RevealFinished(Result<(), String>),
    /// Open a path or URL with the platform opener.
    OpenPath(String),
    /// An open finished.
    OpenFinished(Result<(), String>),
    /// The About pane's "View on GitHub" button.
    ViewOnGitHub,
    /// Opening the GitHub page finished.
    GitHubOpened(Result<(), String>),
    /// The Advanced pane's "Reset" button.
    ResetDefaults,
    /// A reset finished.
    ResetFinished(Result<(), String>),
    /// Ask for confirmation before a destructive action.
    ConfirmRequested(ConfirmAction),
    /// The confirm dialog's Cancel button, backdrop or close button.
    ConfirmCancel,
    /// The confirm dialog's action button.
    ConfirmProceed,
    /// A confirmed destructive action finished.
    DangerFinished(Result<ConfirmAction, String>),
    /// The event bus delivered a confirm-before-run request (step 7-2): the
    /// confirmation joins the queue and the modal shows it.
    ConfirmationRequired(PendingConfirmation),
    /// The event bus delivered a confirmation's answer (approved, declined or
    /// timed out): it leaves the queue.
    ConfirmationResolved(String, bool),
    /// The user answered the front confirmation: Run approves, Cancel declines.
    AnswerConfirmation {
        /// Which confirmation.
        id: String,
        /// True approves, false declines.
        approved: bool,
    },
    /// The run detail's "Open Safety settings" button (path_scope blocks).
    OpenSafetySettings,
    /// The About pane's "Check for updates" button.
    CheckUpdates,
    /// The update check finished.
    UpdateChecked(Result<crate::update_check::Outcome, String>),
    /// Open the release page in the browser.
    OpenReleasePage(String),
    /// The About pane's "Release notes" button.
    ShowReleaseNotes,
    /// The first page of runs (or a filter change) finished loading.
    RunsLoaded(Result<RunsPage, String>),
    /// A "load more" page finished loading; its runs append to the list.
    RunsMoreLoaded(Result<Vec<RunDetail>, String>),
    /// The SQL run counts refreshed after a live update (step 9-8a).
    RunsCountsLoaded(Result<RunsCounts, String>),
    /// The fetched detail of a brand-new run that was not loaded (step 9-8a).
    RunLiveFetched(Result<Option<RunDetail>, String>),
    /// Rules finished loading.
    RulesLoaded(Result<Vec<RuleSummary>, String>),
    /// The user picked a sidebar pane.
    PaneSelected(Pane),
    /// The user picked a runs filter.
    FilterSelected(RunsFilter),
    /// The user asked for the next page of runs ("load more", step 9-8a).
    LoadMoreRuns,
    /// Refresh the runs list.
    RefreshRuns,
    /// Refresh the rules list.
    RefreshRules,
    /// Open a run's detail modal.
    OpenRun(String),
    /// Close whatever modal is open.
    CloseDialog,
    /// Retry a failed run.
    RetryRun(String),
    /// A retry finished.
    RetryFinished(Result<String, String>),
    /// Flip a rule's enabled flag.
    ToggleRule {
        /// Which rule.
        rule_id: String,
        /// The new value.
        enabled: bool,
    },
    /// A rule toggle finished.
    RuleToggled(Result<(), String>),
    /// Undo the last ingest.
    Undo,
    /// An undo finished.
    UndoFinished(Result<UndoOutcome, String>),
    /// Dismiss a toast by id.
    DismissToast(u64),
    /// A file is being dragged over the window.
    FilesHovered,
    /// The drag left the window.
    FilesHoveredLeft,
    /// One dropped path arrived.
    FileDropped(PathBuf),
    /// An ingest finished. The `Option` carries the overlay drop generation and
    /// the number of dropped items when the drop came from the overlay window;
    /// `None` for a main-window drop.
    IngestFinished(Option<(u64, usize)>, Result<Vec<IngestResult>, IngestError>),
    /// An ingest progress update for an overlay drop: the percent done.
    IngestProgress(u64, f64),
    /// The event bus produced something worth refreshing for.
    BusEvent(String),
    /// A run changed on the bus (`RUN_STARTED`/`RUN_FINISHED`, step 9-8a).
    /// The list updates the row in place instead of reloading everything, so
    /// the scroll position never moves.
    RunLiveUpdate {
        /// Which run changed.
        run_id: String,
        /// Its new status (`running` or `completed`).
        status: String,
    },
    /// A `RUN_FAILED` whose error carries a reason (step 7-2). The toast shows
    /// a localized reason built from these fields for the safety/confirmation
    /// codes; `None` when the payload carries no error.
    RunFailed {
        /// Which run failed (step 9-8a: the list updates it in place).
        run_id: String,
        /// The error `code` (`SAFETY_BLOCKED`, `CONFIRMATION_DECLINED`, …).
        code: Option<String>,
        /// The error `kind` (`path_scope`, `system_folders`, …).
        kind: Option<String>,
        /// The error `subject` (a path or a node type).
        subject: Option<String>,
    },
    /// An error event from the bus carries a user-facing message (the
    /// inbox-location fallback); the toast stack shows it.
    BusError(String),
    /// The event bus lagged and dropped messages.
    BusLagged,
    /// The drop batch window elapsed; ingest what arrived.
    DropBatchElapsed,
    /// A 1s tick for relative times and toast expiry.
    Tick,
    /// A keyboard shortcut fired.
    KeyPressed(crate::keyboard::Shortcut),
    /// Snapshot mode: the settle window closed; capture the window.
    SnapshotCapture,
    /// Snapshot mode: a screenshot arrived; save it and continue.
    SnapshotShot(iced::window::Screenshot),
    /// Snapshot mode: the contact-sheet window finished opening.
    SnapshotSheetOpened,
    /// Snapshot mode: the GIF window finished opening.
    SnapshotAnimOpened,
    /// Snapshot mode: a GIF finished encoding off the UI thread; advance to the
    /// next state (or exit once the last one is written).
    SnapshotGifEncoded(Result<(), String>),
    /// Install the tray icon and the macOS app menu; the boot task sends this
    /// once the event loop is running, which the tray needs on the main thread.
    DesktopIntegration,
    /// A tray menu item was clicked.
    Tray(crate::tray::TrayAction),
    /// The main window's close button was pressed: hide it instead of closing
    /// (the app stays alive with the overlay and the tray).
    MainCloseRequested,
    /// The graceful shutdown on Quit finished; the runtime exits.
    QuitFinished,
}

/// The result of an undo, surfaced in the toast.
#[derive(Debug, Clone)]
pub enum UndoOutcome {
    /// The file went back to its original location.
    Restored(String),
    /// The ingested copy was deleted.
    Removed(String),
}