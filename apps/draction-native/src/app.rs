//! Application state, message handling and subscriptions.
//!
//! The window is an iced [`daemon`](iced::daemon) rather than a single-window
//! application: an overlay window is added later, and a daemon opens the main
//! window itself while keeping the process alive.
//!
//! The message and control types live in [`app_message`]; they are re-exported
//! here so `crate::app::…` paths keep working.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use draction_app_core::{DractionRuntime, PendingConfirmation, RunDetail, RuleSummary, RunsCounts};
use draction_domain::settings::Settings;

use crate::i18n::Locale;
use crate::overlay::anim::{Config, State as DrakyState};
use crate::overlay::preview::DrakyPreview;
use crate::overlay::Overlay;
use crate::theme::Tokens;
use crate::widgets::nav_item::Pane;

pub use crate::app_message::{
    ConfirmAction, IngestError, Message, RuleToggle, RunsFilter, SettingsField, TextEdit, Toast,
    ToastAction, ToastTone, UndoOutcome,
};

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
    /// The confirm-before-run queue (step 7-2): the confirmations waiting for
    /// an answer, in creation order. The modal shows the first; the rest wait.
    pub pending_confirmations: Vec<PendingConfirmation>,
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

    /// Loaded runs, newest first: the pages loaded so far (step 9-8a).
    pub runs: Vec<RunDetail>,
    /// Whether the first runs load is pending.
    pub runs_loading: bool,
    /// Whether a "load more" page is in flight.
    pub runs_loading_more: bool,
    /// Last runs load error.
    pub runs_error: Option<String>,
    /// The per-status run counts from SQL, for the filter pills (step 9-8a).
    pub runs_counts: RunsCounts,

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
    /// bookkeeping. Shared with the overlay's sprite widget, which drives the
    /// animation clock on its own window's redraws (step 8-1) so the idle tick
    /// never rebuilds the main window.
    pub overlay: std::rc::Rc<std::cell::RefCell<Overlay>>,

    /// The generation of the overlay ingest whose progress is being shown, so
    /// the progress subscription is only built while there is a channel to read
    /// and overlapping ingests do not tear each other's subscription down.
    pub overlay_ingest_generation: Option<u64>,

    /// The native app's own UI state (overlay position, Draky animation style),
    /// from `<base_dir>/ui_state.json` (step 8-3).
    pub ui_state: crate::overlay::position::UiState,
    /// Whether the Lottie fallback reason has already been logged, so a broken
    /// Lottie is reported once instead of on every reload.
    pub lottie_fallback_logged: bool,

    /// The system tray icon and menu, installed once the event loop runs.
    pub tray: Option<crate::tray::Tray>,

    /// Last tick instant, used to expire toasts and refresh relative times.
    pub now: DateTime<Utc>,

    /// The update check status: idle, checking, or a new version available.
    pub update_status: crate::update_check::Status,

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
            pending_confirmations: Vec::new(),
            system_mode: None,
            boot_error: None,
            snapshot: None,
            pane: Pane::default(),
            filter: RunsFilter::default(),
            runs: Vec::new(),
            runs_loading: true,
            runs_loading_more: false,
            runs_error: None,
            runs_counts: RunsCounts::default(),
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
            overlay: std::rc::Rc::new(std::cell::RefCell::new(Overlay::new(
                Config::default(),
            ))),
            overlay_ingest_generation: None,
            ui_state: crate::overlay::position::UiState::default(),
            lottie_fallback_logged: false,
            tray: None,
            now: Utc::now(),
            update_status: crate::update_check::Status::default(),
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

    /// Resolve, load and validate the Draky Lottie (an override file in the
    /// base dir wins over the built-in) and install it on the overlay and the
    /// previews when the Smooth style is active (step 8-3). On any failure the
    /// sprite path is used and the reason is logged once.
    pub fn apply_lottie(&mut self) {
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let reduce_motion = self
            .settings
            .as_ref()
            .is_some_and(|s| s.reduce_motion);
        if self.ui_state.animation_style == crate::overlay::lottie::AnimationStyle::Classic {
            self.overlay.borrow_mut().set_lottie(None);
            self.draky_preview.set_lottie(None);
            return;
        }
        let (bytes, source) = crate::overlay::lottie::resolve_lottie_bytes(&runtime.base_dir);
        let mut player = crate::overlay::lottie::dotlottie::DotLottiePlayer::new();
        match crate::overlay::lottie::load_and_validate(&mut player, &bytes) {
            Ok(()) => {
                tracing::info!(?source, "Draky Lottie loaded");
                let clip = crate::overlay::lottie::anim::ClipPlayer::new(
                    player,
                    reduce_motion,
                    crate::overlay::OVERLAY_SEED,
                );
                // The overlay and the previews each need their own player.
                self.overlay.borrow_mut().set_lottie(Some(clip));
                let mut second = crate::overlay::lottie::dotlottie::DotLottiePlayer::new();
                if crate::overlay::lottie::load_and_validate(&mut second, &bytes).is_ok() {
                    let clip2 = crate::overlay::lottie::anim::ClipPlayer::new(
                        second,
                        reduce_motion,
                        crate::overlay::preview::PREVIEW_SEED,
                    );
                    self.draky_preview.set_lottie(Some(clip2));
                }
            }
            Err(rejection) => {
                if !self.lottie_fallback_logged {
                    self.lottie_fallback_logged = true;
                    tracing::warn!(
                        %rejection,
                        "Draky Lottie unavailable, falling back to the sprite frames"
                    );
                }
                self.overlay.borrow_mut().set_lottie(None);
                self.draky_preview.set_lottie(None);
            }
        }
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

    /// The total number of runs the active filter matches, from the SQL
    /// counts (step 9-8a). The list pages through this many runs.
    pub(crate) fn runs_total(&self) -> u32 {
        match self.filter {
            RunsFilter::All => self.runs_counts.all,
            RunsFilter::Completed => self.runs_counts.completed,
            RunsFilter::Failed => self.runs_counts.failed,
            RunsFilter::Running => self.runs_counts.running,
        }
    }

    /// Whether the loaded pages hold fewer runs than the filter matches, so
    /// a "load more" page is possible (step 9-8a).
    pub(crate) fn runs_has_more(&self) -> bool {
        (self.runs.len() as u32) < self.runs_total()
    }

    /// Refresh only the SQL run counts (step 9-8a): one grouped query, no
    /// list reload. A live update uses this so the pills stay exact while
    /// the loaded rows keep their place.
    pub(crate) fn load_runs_counts(&mut self) -> iced::Task<Message> {
        let Some(runtime) = self.runtime.clone() else {
            return iced::Task::none();
        };
        iced::Task::perform(
            async move { runtime.runs_counts().map_err(|e| e.to_string()) },
            Message::RunsCountsLoaded,
        )
    }

    /// Load the runs list: the first page of the active filter, newest first
    /// (step 9-8a). The filter runs in SQL, the counts come from one grouped
    /// query, and the pagination resets — a filter change is a new list.
    pub(crate) fn load_runs(&mut self) -> iced::Task<Message> {
        let Some(runtime) = self.runtime.clone() else {
            return iced::Task::none();
        };

        self.runs_loading = true;
        let status = self.filter.sql_status();
        iced::Task::perform(
            async move {
                runtime
                    .runs_page(status, crate::views::runs::RUN_PAGE_SIZE, 0)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::RunsLoaded,
        )
    }

    /// Load the next page of runs and append it (step 9-8a). The offset is
    /// the loaded row count; a live update may have prepended a run, and the
    /// SQL order shifts with it, so the page stays contiguous.
    pub(crate) fn load_more_runs(&mut self) -> iced::Task<Message> {
        let Some(runtime) = self.runtime.clone() else {
            return iced::Task::none();
        };
        if self.runs_loading_more || !self.runs_has_more() {
            return iced::Task::none();
        }

        self.runs_loading_more = true;
        let status = self.filter.sql_status();
        let offset = self.runs.len() as u32;
        iced::Task::perform(
            async move {
                runtime
                    .list_runs_detailed_filtered(status, crate::views::runs::RUN_PAGE_SIZE, offset)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::RunsMoreLoaded,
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
