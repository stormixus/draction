//! The Draky overlay: sprite table, animation engine and the overlay window.
//!
//! `anim` is the pure animation engine (no iced types); `sprite` is the embedded
//! frame table; `platform` holds the macOS window tweaks; `position` persists
//! the window position and works out corner snapping; `view` draws the overlay;
//! `drop` and `drag` hold the `Overlay` methods for the drop behavior and the
//! window dragging.
//!
//! [`Overlay`] is the window's state: the Draky animation plus the position,
//! drag, double-click and sleep bookkeeping the window needs, and the drop
//! behavior (the [`behavior::DropFlow`] phase, the ingest progress, the
//! reaction bubble and the outcome toast).

pub mod anim;
pub mod behavior;
pub mod lottie;
pub mod lottie_widget;
pub mod phrases;
pub mod platform;
pub mod poses;
pub mod position;
pub mod preview;
pub mod sprite;
pub mod sprite_widget;
pub mod view;

// The `Overlay` methods, grouped: the drop-behavior glue and the window-drag
// bookkeeping live in child modules (they reach the private fields from here).
mod drag;
mod drop;
mod view_canvas;

use std::time::{Duration, Instant};

use anim::{Animator, Config, FileKind, Pose, State, static_pose};
use behavior::{DropFlow, Phase};

/// An in-flight corner-snap animation: glide from `from` to `to`, starting at
/// `started`. The position is a pure function of the elapsed time, so a dropped
/// `Moved` event never stalls it.
struct Snap {
    from: [f32; 2],
    to: [f32; 2],
    started: Instant,
}

/// An outcome toast waiting for the eating minimum to elapse. The verdict is
/// held by the flow until 900 ms of eating have passed; the toast is held here
/// and shown at the same moment, so it lands with the burp/shake rather than
/// over the reaction bubble.
struct PendingToast {
    verdict: behavior::Verdict,
    personality: behavior::Personality,
    locale: crate::i18n::Locale,
    toast_on_success: bool,
    toast_on_failure: bool,
}

/// The overlay's RNG seed, so the blink and idle-act timing is reproducible.
/// The pose sampler (`poses`) uses the same seed, so the contact sheet shows
/// the same blink timing the window would.
pub(crate) const OVERLAY_SEED: u64 = 0x0044_5241_4b59;

/// The overlay window's base size in logical pixels, per the spec (300x300).
/// `draky_size` scales it.
pub const BASE_SIZE: f32 = 300.0;

/// How long the overlay sees no activity before Draky falls asleep.
pub const SLEEP_AFTER: Duration = Duration::from_secs(300);

/// How long the window must sit still after a drag before the position is
/// persisted and the corner snap (if any) starts.
pub const SETTLE_DELAY: Duration = Duration::from_millis(250);

/// The overlay animation tick intervals, per the CPU budget: 60 fps while an
/// active state runs, 11 fps for idle breathing, 15 fps in sleep. The sprite
/// widget requests its next redraw at this rate on its own window, so the idle
/// tick never rebuilds the main window.
pub const TICK_ACTIVE: Duration = Duration::from_millis(16);
pub const TICK_IDLE: Duration = Duration::from_millis(90);
pub const TICK_SLEEP: Duration = Duration::from_millis(66);

/// The ingest progress shown while Draky eats: the percent done. Only large
/// files report progress (the core's threshold), so this is `None` for small
/// drops and the ring shows its track alone.
#[derive(Debug, Clone)]
pub struct OverlayProgress {
    /// Percent copied, 0..100.
    pub percent: f64,
}

/// The outcome toast bubble below the character.
#[derive(Debug, Clone)]
pub struct OverlayToast {
    /// The phrase to show.
    pub text: String,
    /// Success (teal) or error (red) treatment.
    pub success: bool,
    /// Whether to show the "Open Draction" link (error toasts only).
    pub error_link: bool,
    /// When the toast appeared; drives the 180 ms fade+rise entrance.
    pub created: Instant,
    /// When the toast disappears on its own.
    pub expires_at: Instant,
}

/// The toast entrance duration, per the spec ("a soft fade+rise 180 ms").
pub const TOAST_ENTRANCE: Duration = Duration::from_millis(180);

/// The overlay window's state.
pub struct Overlay {
    /// The overlay window, if it is open.
    pub window_id: Option<iced::window::Id>,
    /// The Draky animation engine.
    animator: Animator,
    /// The last pose the engine produced.
    pose: Pose,
    /// When the animation started; the engine's time base.
    started: Instant,
    /// The window's current top-left position in logical pixels, if known.
    pub position: Option<[f32; 2]>,
    /// The last activity, for the sleep timer.
    last_activity: Instant,
    /// The last left press, for double-click detection.
    last_press: Option<Instant>,
    /// Whether a window drag is in progress (a left press started one). Moves
    /// only count towards the settle check while it is set, so the `Moved`
    /// event a window emits when it first opens does not trigger a snap.
    pub dragging: bool,
    /// Whether the window moved recently and a settle check is pending.
    pub move_pending: bool,
    /// When the window last moved.
    last_move: Instant,
    /// The monitor the window is on, in logical pixels, once known.
    monitor_size: Option<[f32; 2]>,
    /// The corner-snap animation, while one runs.
    snap: Option<Snap>,

    /// The drop-behavior state machine: which phase Draky is in.
    pub flow: DropFlow,
    /// The last phase pushed into the animator, so a phase is only applied once.
    last_synced_phase: Phase,
    /// The marker-driven Lottie player, when the Smooth style is active and a
    /// valid Lottie loaded. `None` means the PNG sprite path.
    lottie: Option<lottie::anim::ClipPlayer>,
    /// When the Lottie player was last ticked, for its `dt`.
    clip_last: Duration,
    /// The ingest progress, while eating.
    pub progress: Option<OverlayProgress>,
    /// The outcome toast, while it is on screen.
    pub toast: Option<OverlayToast>,
    /// The file-reaction bubble shown while eating.
    pub bubble: Option<String>,
    /// An outcome toast held until the eating minimum passes.
    pending_toast: Option<PendingToast>,
    /// A confirm-before-run request is pending (step 7-2): the eating loop
    /// pauses to the normal waiting pose until the user answers.
    waiting_confirmation: bool,
}

impl Overlay {
    /// A fresh overlay resting in the launch greeting, with `config` from the
    /// settings.
    pub fn new(config: Config) -> Self {
        let mut animator = Animator::new(config, OVERLAY_SEED);
        animator.reset(State::Wave, Duration::ZERO);
        let pose = animator.tick(Duration::ZERO);
        Self {
            window_id: None,
            animator,
            pose,
            started: Instant::now(),
            position: None,
            last_activity: Instant::now(),
            last_press: None,
            dragging: false,
            move_pending: false,
            last_move: Instant::now(),
            monitor_size: None,
            snap: None,
            flow: DropFlow::new(),
            last_synced_phase: Phase::Idle,
            lottie: None,
            clip_last: Duration::ZERO,
            progress: None,
            toast: None,
            bubble: None,
            pending_toast: None,
            waiting_confirmation: false,
        }
    }

    /// A confirm-before-run request is pending (step 7-2): while waiting, the
    /// eating loop pauses to the normal waiting pose (idle) instead of the
    /// eating loop. The phase may be unchanged, so the animator is updated
    /// directly here; [`sync_phase`](Self::sync_phase) keeps it in step once the
    /// phase does change.
    pub fn set_waiting_confirmation(&mut self, waiting: bool) {
        if self.waiting_confirmation == waiting {
            return;
        }
        self.waiting_confirmation = waiting;
        if self.flow.phase() == Phase::Eating {
            let now = self.started.elapsed();
            if waiting {
                // The waiting pose interrupts the eating loop at once, not
                // after the chew minimum (force_state bypasses the deferral).
                self.animator.force_state(State::Idle, now);
            } else {
                // Eating resumes; from a non-Eating state set_state is immediate.
                self.animator.set_state(State::Eating, now);
            }
        }
    }

    /// Push new settings flags into the engine.
    pub fn set_config(&mut self, config: Config) {
        self.animator.set_config(config);
        self.flow.set_reduce_motion(config.reduce_motion);
        if let Some(player) = &mut self.lottie {
            player.set_reduce_motion(config.reduce_motion);
        }
    }

    /// Install (or clear, with `None`) the marker-driven Lottie player. The
    /// Smooth style with a valid Lottie uses it; the sprite path is the
    /// fallback. Called when the Lottie loads or the style changes.
    pub fn set_lottie(&mut self, player: Option<lottie::anim::ClipPlayer>) {
        self.lottie = player;
        self.clip_last = self.started.elapsed();
    }

    /// Whether the overlay is drawing the Lottie (Smooth) rather than sprites.
    pub fn has_lottie(&self) -> bool {
        self.lottie.is_some()
    }

    /// Sync the Lottie player's target state with the animator's. The animated
    /// path does this on every tick; the `reduce_motion` still frame has no
    /// tick, so its widget calls this to keep the still frame in step with a
    /// state change (hover, a drop, an outcome).
    pub fn sync_lottie_state(&mut self) {
        if let Some(player) = &mut self.lottie {
            player.set_state(self.animator.state());
        }
    }

    /// Advance the animation by the wall-clock time since the last tick.
    ///
    /// Also advances the drop-behavior flow (applying a held verdict once the
    /// eating minimum passes), pushes the resulting phase into the animator and
    /// expires the outcome toast.
    pub fn tick(&mut self) {
        let now = self.started.elapsed();
        let dt = now.saturating_sub(self.clip_last).as_secs_f32().min(0.1);
        self.clip_last = now;
        self.flow.tick(now);
        self.sync_phase(now);
        // The eating minimum just passed: show the held outcome toast with the
        // burp/shake it belongs to.
        if let Some(pending) = self.pending_toast.take() {
            if self.flow.phase() != Phase::Eating {
                self.progress = None;
                self.bubble = None;
                self.show_outcome_toast(
                    &pending.verdict,
                    pending.personality,
                    pending.locale,
                    pending.toast_on_success,
                    pending.toast_on_failure,
                );
            } else {
                self.pending_toast = Some(pending);
            }
        }
        self.pose = self.animator.tick(now);
        // Advance the Lottie player with the animator's state (step 8-3).
        if let Some(player) = &mut self.lottie {
            player.set_state(self.animator.state());
            player.tick(dt);
        }
        self.expire_toast(Instant::now());
    }

    /// Push the flow's phase into the animator, but only when it changed and
    /// only for the drop-behavior phases. Hover, sleep and wave are owned by
    /// the window events, so an idle phase leaves the animator alone.
    fn sync_phase(&mut self, now: Duration) {
        let phase = self.flow.phase();
        if phase == self.last_synced_phase {
            return;
        }
        self.last_synced_phase = phase;
        let state = match phase {
            // A cancelled batch leaves Eating: stop the eating loop at once
            // (force_state bypasses the chew minimum — the user said stop).
            // From idle, hover/sleep/wave own the animator again (step 7-3).
            Phase::Idle => {
                self.animator.force_state(State::Idle, now);
                return;
            }
            // While a confirmation is pending the eating loop pauses to the
            // normal waiting pose (step 7-2).
            Phase::Eating => {
                if self.waiting_confirmation {
                    State::Idle
                } else {
                    State::Eating
                }
            }
            Phase::Success => State::Success,
            Phase::Fail => State::Fail,
            Phase::TooBig => State::TooBig,
        };
        self.animator.set_state(state, now);
    }

    /// Drop the toast once its window has closed.
    pub fn expire_toast(&mut self, now: Instant) {
        if let Some(toast) = &self.toast
            && now >= toast.expires_at
        {
            self.toast = None;
        }
    }

    /// The pose to render: the animated one, or the static key frame when
    /// `reduce_motion` is on (the tick subscription is off then).
    pub fn display_pose(&self, reduce_motion: bool) -> Pose {
        if reduce_motion {
            static_pose(self.animator.state())
        } else {
            self.pose
        }
    }

    /// The animation state the overlay is in, for the view's state-tinted
    /// layers (the glow colour, the sleep float).
    pub fn state(&self) -> anim::State {
        self.animator.state()
    }

    /// Time spent in the current animation state, for the sleep float.
    pub fn state_elapsed(&self) -> Duration {
        self.animator.state_elapsed(self.started.elapsed())
    }

    /// The animation tick interval: 60 fps while an active state runs (hover,
    /// eating, success, fail, too big, wave, a drag snap), 12.5 fps for idle
    /// breathing, 4 fps in sleep.
    pub fn tick_interval(&self) -> Duration {
        if self.snapping() {
            return TICK_ACTIVE;
        }
        match self.animator.state() {
            anim::State::Hover
            | anim::State::Eating
            | anim::State::Success
            | anim::State::Fail
            | anim::State::TooBig
            | anim::State::Wave => TICK_ACTIVE,
            anim::State::Sleep => TICK_SLEEP,
            anim::State::Idle => TICK_IDLE,
        }
    }

    /// Restart the launch greeting (the wave) from now.
    pub fn greet(&mut self) {
        self.animator.reset(State::Wave, Duration::ZERO);
        self.started = Instant::now();
        self.pose = self.animator.tick(Duration::ZERO);
        self.mark_activity();
    }

    /// A file is hovering over the window: the anticipation state. A drop in
    /// progress (eating) or an outcome (success/fail/too big) owns the
    /// animator, so hover only anticipates from idle.
    pub fn hover(&mut self) {
        let now = self.started.elapsed();
        if matches!(self.animator.state(), State::Idle | State::Hover) {
            self.animator.set_state(State::Hover, now);
        }
        self.mark_activity();
    }

    /// The drag left the window: back to idle unless another state owns it.
    pub fn leave(&mut self) {
        let now = self.started.elapsed();
        if matches!(self.animator.state(), State::Hover | State::Idle) {
            self.animator.set_state(State::Idle, now);
        }
        self.mark_activity();
    }

    /// Record user activity and wake Draky if she was asleep.
    pub fn mark_activity(&mut self) {
        self.last_activity = Instant::now();
        if self.animator.state() == State::Sleep {
            let now = self.started.elapsed();
            self.animator.set_state(State::Idle, now);
        }
    }

    /// The sleep-timer check: fall asleep after [`SLEEP_AFTER`] of no activity.
    pub fn check_sleep(&mut self) {
        if self.last_activity.elapsed() >= SLEEP_AFTER
            && self.animator.state() == State::Idle
        {
            let now = self.started.elapsed();
            self.animator.set_state(State::Sleep, now);
        }
    }
}

/// The file type that picks the chew frames and the reaction phrase, mirroring
/// the React `getFileReaction`: a folder, then the extension, and `None` when
/// the file has no extension (React shows no reaction then).
pub fn file_kind(path: &std::path::Path, is_dir: bool) -> Option<FileKind> {
    if is_dir {
        return Some(FileKind::Folder);
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "pdf" => FileKind::Pdf,
        "doc" | "docx" => FileKind::Doc,
        "ppt" | "pptx" => FileKind::Ppt,
        _ => FileKind::Other,
    })
}
