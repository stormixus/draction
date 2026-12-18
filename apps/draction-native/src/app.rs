//! Application state, message handling and subscriptions.
//!
//! The window is an iced [`daemon`](iced::daemon) rather than a single-window
//! application: an overlay window is added later, and a daemon opens the main
//! window itself while keeping the process alive.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use draction_app_core::{DractionRuntime, IngestResult, RunDetail, RuleSummary};
use draction_domain::settings::Settings;

use crate::i18n::Locale;
use crate::overlay::anim::{Config, State as DrakyState};
use crate::overlay::preview::DrakyPreview;
use crate::overlay::Overlay;
use crate::theme::Tokens;
use crate::widgets::nav_item::Pane;

/// The engine flags the Draky preview reads from the settings.
pub(crate) fn draky_config(settings: &Settings) -> Config {
    Config {
        idle_behaviors: settings.draky_idle_behaviors,
        burp_on_success: settings.draky_burp_on_success,
        file_type_munch: settings.draky_file_type_munch,
        reduce_motion: settings.reduce_motion,
    }
}

/// The `draky_size` scale factor: small 0.7, medium 1.0, large 1.35.
///
/// It scales both the overlay window and the sprite, per the step-4 spec.
pub fn draky_scale(settings: Option<&Settings>) -> f32 {
    match settings.map(|s| s.draky_size.as_str()) {
        Some("small") => 0.7,
        Some("large") => 1.35,
        _ => 1.0,
    }
}

/// How long the app waits for a multi-file drop to finish arriving before
/// ingesting. iced emits one `FileDropped` per file, so a batch has to be
/// collected rather than dispatched one by one.
pub const DROP_BATCH_WINDOW: Duration = Duration::from_millis(80);

/// Interval of the tick that refreshes relative timestamps and expires toasts.
///
/// This is the only timer in the app; runs and rules update from the event bus.
pub const TICK_INTERVAL: Duration = Duration::from_secs(1);

/// How long a text field waits after the last keystroke before it saves.
///
/// The React settings store debounces text the same way; iced has no blur
/// event, so the debounce is also what covers "focus left the field".
pub const TEXT_DEBOUNCE: Duration = Duration::from_millis(600);

/// The Safety pane's draft path starts here, matching the React `newScope`
/// state.
pub const DEFAULT_SCOPE_DRAFT: &str = "~/Draction/Work";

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
    /// The overlay animation tick; also runs the sleep-timer check.
    OverlayTick,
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
    /// The About pane's "Check for updates" button.
    CheckUpdates,
    /// The About pane's "Release notes" button.
    ShowReleaseNotes,
    /// Runs finished loading.
    RunsLoaded(Result<Vec<RunDetail>, String>),
    /// Rules finished loading.
    RulesLoaded(Result<Vec<RuleSummary>, String>),
    /// The user picked a sidebar pane.
    PaneSelected(Pane),
    /// The user picked a runs filter.
    FilterSelected(RunsFilter),
    /// Refresh the runs list.
    RefreshRuns,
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
    IngestFinished(Option<(u64, usize)>, Result<Vec<IngestResult>, String>),
    /// An ingest progress update for an overlay drop: the percent done.
    IngestProgress(u64, f64),
    /// The event bus produced something worth refreshing for.
    BusEvent(String),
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

/// Accumulated drop batch.
///
/// iced delivers one `FileDropped` per file, so a multi-file drop has to be
/// collected before a single ingest call. The batch also remembers whether it
/// came from the overlay window and, if so, the drop generation the ingest must
/// carry back so the verdict can be matched (and stale ones ignored).
#[derive(Debug, Default)]
pub(crate) struct DropBatch {
    /// Paths that arrived so far.
    pub(crate) paths: Vec<PathBuf>,
    /// When the batch window closes, if a batch is open.
    pub(crate) closes_at: Option<Instant>,
    /// The overlay drop generation, set on the first overlay file.
    pub(crate) overlay_generation: Option<u64>,
}

impl DropBatch {
    /// Add a path and open or extend the batch window.
    ///
    /// The deadline is recorded for the tests; production timing comes from
    /// `app_subscription::drop_batch_subscription`, which sleeps for the same
    /// interval.
    pub(crate) fn push(&mut self, path: PathBuf) {
        self.paths.push(path);
        self.closes_at = Some(Instant::now() + DROP_BATCH_WINDOW);
    }

    /// Record the overlay generation for this batch (the first overlay file).
    pub(crate) fn set_overlay_generation(&mut self, generation: u64) {
        self.overlay_generation = Some(generation);
    }

    /// Take the batch and its overlay generation, leaving it empty.
    pub(crate) fn take(&mut self) -> (Vec<PathBuf>, Option<u64>) {
        self.closes_at = None;
        let generation = self.overlay_generation.take();
        (std::mem::take(&mut self.paths), generation)
    }
}

/// The whole application state.
pub struct App {
    /// The runtime, once bootstrapped.
    pub runtime: Option<DractionRuntime>,
    /// The main window, opened by the daemon.
    ///
    /// Kept because the overlay window added in a later step must address this
    /// one explicitly; `window::events` already reports its id per event.
    pub window_id: Option<iced::window::Id>,
    /// Whether the main window is hidden (closed but kept alive). On macOS the
    /// window is ordered out; on other platforms closing destroys it and
    /// `window_id` goes back to `None`, so this stays `false` there.
    pub main_window_hidden: bool,
    /// Persisted settings; drives theme, accent and locale.
    pub settings: Option<Settings>,
    /// The settings as last persisted; the revert target on a save failure.
    pub settings_persisted: Option<Settings>,
    /// Whether a settings save is in flight.
    pub settings_saving: bool,
    /// Whether changes arrived while a save was in flight.
    pub settings_dirty: bool,
    /// The text field waiting for its debounce window, if any.
    pub text_edit: Option<TextEdit>,
    /// The Safety pane's draft path, the React `newScope` state.
    pub scope_draft: String,
    /// The current API bearer token; loaded at boot, updated on rotation.
    pub token: Option<String>,
    /// The destructive action waiting for confirmation, if any.
    pub confirm: Option<ConfirmAction>,
    /// The OS theme mode, used while `settings.theme` is `"system"`.
    pub system_mode: Option<iced::theme::Mode>,
    /// Startup failure, shown instead of the shell.
    pub boot_error: Option<String>,
    /// Snapshot mode (`DRACTION_SNAPSHOT_DIR` set): the output directory and
    /// the shot queue. `None` in normal runs.
    pub snapshot: Option<crate::snapshot::Run>,

    /// The selected sidebar pane.
    pub pane: Pane,
    /// The active runs filter.
    pub filter: RunsFilter,

    /// Loaded runs, newest first.
    pub runs: Vec<RunDetail>,
    /// Whether the first runs load is pending.
    pub runs_loading: bool,
    /// Last runs load error.
    pub runs_error: Option<String>,

    /// Loaded rules.
    pub rules: Vec<RuleSummary>,
    /// Whether the first rules load is pending.
    pub rules_loading: bool,
    /// Last rules load error.
    pub rules_error: Option<String>,

    /// The run whose detail modal is open.
    pub selected_run: Option<String>,
    /// The run currently being retried.
    pub retrying: Option<String>,
    /// The rule currently being toggled.
    pub toggling: Option<RuleToggle>,

    /// Toast stack, oldest first.
    pub toasts: Vec<Toast>,
    /// Next toast id.
    pub next_toast_id: u64,
    /// The event id the pending undo refers to.
    pub undo_event_id: Option<String>,

    /// Whether the user is dragging files over the window.
    pub drop_hovering: bool,
    /// The in-flight drop batch.
    pub(crate) drop_batch: DropBatch,

    /// The animated Draky preview behind the Draky and About hero cards.
    pub draky_preview: DrakyPreview,

    /// The Draky overlay window: its animation plus position, drag and sleep
    /// bookkeeping.
    pub overlay: Overlay,

    /// The generation of the overlay ingest whose progress is being shown, so
    /// the progress subscription is only built while there is a channel to read
    /// and overlapping ingests do not tear each other's subscription down.
    pub overlay_ingest_generation: Option<u64>,

    /// The system tray icon and menu, installed once the event loop runs.
    pub tray: Option<crate::tray::Tray>,

    /// Last tick instant, used to expire toasts and refresh relative times.
    pub now: DateTime<Utc>,

    /// Cached design tokens, rebuilt whenever the settings change.
    pub(crate) tokens_value: Tokens,
}

impl Default for App {
    fn default() -> Self {
        Self {
            runtime: None,
            window_id: None,
            main_window_hidden: false,
            settings: None,
            settings_persisted: None,
            settings_saving: false,
            settings_dirty: false,
            text_edit: None,
            scope_draft: DEFAULT_SCOPE_DRAFT.to_string(),
            token: None,
            confirm: None,
            system_mode: None,
            boot_error: None,
            snapshot: None,
            pane: Pane::default(),
            filter: RunsFilter::default(),
            runs: Vec::new(),
            runs_loading: true,
            runs_error: None,
            rules: Vec::new(),
            rules_loading: true,
            rules_error: None,
            selected_run: None,
            retrying: None,
            toggling: None,
            toasts: Vec::new(),
            next_toast_id: 1,
            undo_event_id: None,
            drop_hovering: false,
            drop_batch: DropBatch::default(),
            draky_preview: DrakyPreview::new(Config::default(), DrakyState::Idle),
            overlay: Overlay::new(Config::default()),
            overlay_ingest_generation: None,
            tray: None,
            now: Utc::now(),
            tokens_value: Tokens::default(),
        }
    }
}

impl App {
    /// The cached design tokens for the current settings.
    pub fn tokens(&self) -> &Tokens {
        &self.tokens_value
    }

    /// Refresh the cached design tokens from the current settings.
    ///
    /// Called from `update` whenever the settings change, so `view` can hand out
    /// a stable `&Tokens` for the whole frame without rebuilding or borrowing a
    /// temporary.
    pub(crate) fn refresh_tokens(&mut self) {
        self.tokens_value = match &self.settings {
            Some(settings) => Tokens::with_system(
                &settings.theme,
                &settings.accent_color,
                self.system_mode,
            ),
            None => Tokens::default(),
        };
    }
    /// Locale for the current settings.
    pub fn locale(&self) -> Locale {
        self.settings
            .as_ref()
            .map(|s| Locale::from_setting(&s.language))
            .unwrap_or_default()
    }

    /// How many undo seconds the settings allow.
    pub(crate) fn undo_window_secs(&self) -> i64 {
        self.settings
            .as_ref()
            .map(|s| s.undo_window_seconds.max(1) as i64)
            .unwrap_or(10)
    }

    /// Whether a toast with an undo action is still inside its window.
    pub fn undo_available(&self) -> bool {
        self.undo_event_id.is_some()
    }

    /// Remove toasts whose window has closed.
    ///
    /// Returns true when anything changed, so the caller can skip a redraw.
    pub(crate) fn expire_toasts(&mut self, now: Instant) -> bool {
        let before = self.toasts.len();
        self.toasts.retain(|toast| toast.expires_at > now);
        self.toasts.len() != before
    }

    /// The run whose detail modal is open, looked up in the loaded list.
    pub fn selected_run_detail(&self) -> Option<&RunDetail> {
        let id = self.selected_run.as_deref()?;
        self.runs.iter().find(|run| run.summary.id == id)
    }

    /// Start a refresh of both lists.
    pub(crate) fn refresh(&mut self) -> iced::Task<Message> {
        iced::Task::batch([self.load_runs(), self.load_rules()])
    }

    /// Load the runs list.
    pub(crate) fn load_runs(&mut self) -> iced::Task<Message> {
        let Some(runtime) = self.runtime.clone() else {
            return iced::Task::none();
        };

        self.runs_loading = true;
        iced::Task::perform(
            async move {
                runtime
                    .list_runs_detailed(crate::views::runs::RUN_LIMIT, 0)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::RunsLoaded,
        )
    }

    /// Load the rules list.
    pub(crate) fn load_rules(&mut self) -> iced::Task<Message> {
        let Some(runtime) = self.runtime.clone() else {
            return iced::Task::none();
        };

        self.rules_loading = true;
        iced::Task::perform(
            async move { runtime.list_rules().await.map_err(|e| e.to_string()) },
            Message::RulesLoaded,
        )
    }

    /// Push a toast, returning its id.
    pub(crate) fn push_toast(
        &mut self,
        title: String,
        description: Option<String>,
        tone: ToastTone,
        duration: Duration,
        action: Option<ToastAction>,
    ) -> u64 {
        let id = self.next_toast_id;
        self.next_toast_id += 1;

        self.toasts.push(Toast {
            id,
            title,
            description,
            tone,
            expires_at: Instant::now() + duration,
            action,
        });

        id
    }
}
