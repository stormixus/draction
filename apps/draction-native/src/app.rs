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
use crate::theme::Tokens;
use crate::widgets::nav_item::Pane;

/// How long the app waits for a multi-file drop to finish arriving before
/// ingesting. iced emits one `FileDropped` per file, so a batch has to be
/// collected rather than dispatched one by one.
pub const DROP_BATCH_WINDOW: Duration = Duration::from_millis(80);

/// Interval of the tick that refreshes relative timestamps and expires toasts.
///
/// This is the only timer in the app; runs and rules update from the event bus.
pub const TICK_INTERVAL: Duration = Duration::from_secs(1);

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
    /// An ingest finished.
    IngestFinished(Result<Vec<IngestResult>, String>),
    /// The event bus produced something worth refreshing for.
    BusEvent(String),
    /// The event bus lagged and dropped messages.
    BusLagged,
    /// The drop batch window elapsed; ingest what arrived.
    DropBatchElapsed,
    /// A 1s tick for relative times and toast expiry.
    Tick,
    /// A keyboard shortcut fired.
    KeyPressed(crate::keyboard::Shortcut),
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
/// collected before a single ingest call.
#[derive(Debug, Default)]
pub(crate) struct DropBatch {
    /// Paths that arrived so far.
    pub(crate) paths: Vec<PathBuf>,
    /// When the batch window closes, if a batch is open.
    pub(crate) closes_at: Option<Instant>,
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

    /// Take the batch, leaving it empty.
    pub(crate) fn take(&mut self) -> Vec<PathBuf> {
        self.closes_at = None;
        std::mem::take(&mut self.paths)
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
    /// Persisted settings; drives theme, accent and locale.
    pub settings: Option<Settings>,
    /// Startup failure, shown instead of the shell.
    pub boot_error: Option<String>,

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
            settings: None,
            boot_error: None,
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
            now: Utc::now(),
            tokens_value: Tokens::default(),
        }
    }
}

impl App {
    /// A fresh state with the main window already recorded.
    ///
    /// The daemon opens the window before `boot` returns, so the id is known up
    /// front. It is kept for the overlay window that arrives in a later step.
    pub fn with_window(window_id: iced::window::Id) -> Self {
        Self {
            window_id: Some(window_id),
            ..Self::default()
        }
    }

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
            Some(settings) => Tokens::new(&settings.theme, &settings.accent_color),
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
