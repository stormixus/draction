//! The Draky overlay: sprite table, animation engine and the overlay window.
//!
//! `anim` is the pure animation engine (no iced types); `sprite` is the embedded
//! frame table; `platform` holds the macOS window tweaks; `position` persists
//! the window position and works out corner snapping; `view` draws the overlay.
//!
//! [`Overlay`] is the window's state: the Draky animation plus the position,
//! drag, double-click and sleep bookkeeping the window needs, and the drop
//! behavior (the [`behavior::DropFlow`] phase, the ingest progress, the
//! reaction bubble and the outcome toast).

pub mod anim;
pub mod behavior;
pub mod phrases;
pub mod platform;
pub mod poses;
pub mod position;
pub mod preview;
pub mod sprite;
pub mod view;

use std::time::{Duration, Instant};

use anim::{Animator, Config, FileKind, Pose, State, static_pose};
use behavior::{DropFlow, Personality, Phase};
use crate::i18n::Locale;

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
/// active state runs, 20 fps for idle breathing, 4 fps in sleep. The tick
/// subscription is keyed by the interval, so a change restarts the stream at
/// the new rate.
pub const TICK_ACTIVE: Duration = Duration::from_millis(16);
pub const TICK_IDLE: Duration = Duration::from_millis(50);
pub const TICK_SLEEP: Duration = Duration::from_millis(250);

/// An in-flight corner-snap animation: glide from `from` to `to`, starting at
/// `started`. The position is a pure function of the elapsed time, so a dropped
/// `Moved` event never stalls it.
struct Snap {
    from: [f32; 2],
    to: [f32; 2],
    started: Instant,
}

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

/// An outcome toast waiting for the eating minimum to elapse. The verdict is
/// held by the flow until 900 ms of eating have passed; the toast is held here
/// and shown at the same moment, so it lands with the burp/shake rather than
/// over the reaction bubble.
struct PendingToast {
    verdict: behavior::Verdict,
    personality: Personality,
    locale: Locale,
    toast_on_success: bool,
    toast_on_failure: bool,
}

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
    /// The ingest progress, while eating.
    pub progress: Option<OverlayProgress>,
    /// The outcome toast, while it is on screen.
    pub toast: Option<OverlayToast>,
    /// The file-reaction bubble shown while eating.
    pub bubble: Option<String>,
    /// An outcome toast held until the eating minimum passes.
    pending_toast: Option<PendingToast>,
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
            progress: None,
            toast: None,
            bubble: None,
            pending_toast: None,
        }
    }

    /// Push new settings flags into the engine.
    pub fn set_config(&mut self, config: Config) {
        self.animator.set_config(config);
        self.flow.set_reduce_motion(config.reduce_motion);
    }

    /// Advance the animation by the wall-clock time since the last tick.
    ///
    /// Also advances the drop-behavior flow (applying a held verdict once the
    /// eating minimum passes), pushes the resulting phase into the animator and
    /// expires the outcome toast.
    pub fn tick(&mut self) {
        let now = self.started.elapsed();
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
            Phase::Idle => return,
            Phase::Eating => State::Eating,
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

    /// A drop started on the overlay: begin eating, pick the chew frames from
    /// the first file's type and show its reaction bubble. Returns the
    /// generation the ingest must carry.
    pub fn drop_started(&mut self, first: &std::path::Path, is_dir: bool, personality: Personality, locale: Locale) -> u64 {
        let now = self.started.elapsed();
        let generation = self.flow.drop(now);
        self.sync_phase(now);

        let kind = file_kind(first, is_dir);
        self.animator.set_eating_file(kind.unwrap_or(anim::FileKind::Other));
        self.progress = None;
        self.toast = None;
        self.pending_toast = None;
        self.bubble = phrases::phrase(personality, locale, phrases::PhraseContext::Reaction(kind));
        generation
    }

    /// An ingest progress update arrived for the current drop.
    pub fn ingest_progress(&mut self, percent: f64) {
        self.progress = Some(OverlayProgress { percent });
    }

    /// The ingest result for `generation` arrived: feed the flow and, when it
    /// is the current drop, show the outcome toast.
    pub fn ingest_finished(
        &mut self,
        generation: u64,
        verdict: behavior::Verdict,
        personality: Personality,
        locale: Locale,
        toast_on_success: bool,
        toast_on_failure: bool,
    ) {
        let now = self.started.elapsed();
        // A stale generation (an interrupted drop) changes nothing.
        if generation != self.flow.generation() {
            return;
        }
        self.flow.verdict(generation, verdict.clone(), now);
        self.sync_phase(now);

        // The toast waits for the phase to actually leave eating; while the
        // verdict is held the reaction bubble is still on screen, so the toast
        // is held too and shown by `tick` when the eating minimum passes.
        if self.flow.phase() == Phase::Eating {
            self.pending_toast = Some(PendingToast {
                verdict,
                personality,
                locale,
                toast_on_success,
                toast_on_failure,
            });
            return;
        }
        self.progress = None;
        self.bubble = None;
        self.show_outcome_toast(&verdict, personality, locale, toast_on_success, toast_on_failure);
    }

    /// A `RUN_FAILED` from the event bus: override the phase and, when it is a
    /// failure, show the fail toast.
    pub fn run_failed(&mut self, personality: Personality, locale: Locale, toast_on_failure: bool) {
        let now = self.started.elapsed();
        self.flow.run_failed();
        self.sync_phase(now);
        // The override replaces whatever outcome was pending.
        self.pending_toast = None;
        if self.flow.phase() == Phase::Fail && toast_on_failure {
            self.progress = None;
            self.bubble = None;
            self.push_toast(
                phrases::phrase(personality, locale, phrases::PhraseContext::Failed { message: None }),
                false,
                true,
            );
        }
    }

    /// A watched-folder ingest: a short eat+burp, no toast.
    pub fn watched_ingest(&mut self) {
        let now = self.started.elapsed();
        self.flow.watched_ingest(now);
        self.sync_phase(now);
    }

    /// Build and push the outcome toast for a verdict, honouring the two
    /// settings toggles and the personality.
    fn show_outcome_toast(
        &mut self,
        verdict: &behavior::Verdict,
        personality: Personality,
        locale: Locale,
        toast_on_success: bool,
        toast_on_failure: bool,
    ) {
        let context = match verdict {
            behavior::Verdict::Success { files } => {
                if !toast_on_success {
                    return;
                }
                phrases::PhraseContext::Success { files: *files }
            }
            behavior::Verdict::TooBig => {
                if !toast_on_failure {
                    return;
                }
                phrases::PhraseContext::TooBig
            }
            behavior::Verdict::Partial { .. } | behavior::Verdict::Failed { .. } => {
                if !toast_on_failure {
                    return;
                }
                phrases::PhraseContext::Failed {
                    message: verdict_message(verdict),
                }
            }
        };
        let success = matches!(verdict, behavior::Verdict::Success { .. });
        let error_link = !success;
        self.push_toast(
            phrases::phrase(personality, locale, context),
            success,
            error_link,
        );
    }

    /// Push a toast bubble, or clear it when the phrase is `None` (silent).
    fn push_toast(&mut self, text: Option<String>, success: bool, error_link: bool) {
        let Some(text) = text else {
            self.toast = None;
            return;
        };
        let now = Instant::now();
        // React holds the success toast 3 s, the error toast 4 s and the
        // too-big toast 2 s; the error/too-big share the 4 s window here.
        let duration = if success {
            Duration::from_secs(3)
        } else {
            Duration::from_secs(4)
        };
        self.toast = Some(OverlayToast {
            text,
            success,
            error_link,
            created: now,
            expires_at: now + duration,
        });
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
    /// eating, success, fail, too big, wave, a drag snap), 20 fps for idle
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

    /// Whether a left press at `now` is a double click (two presses within
    /// 300 ms). Records the press either way.
    pub fn register_press(&mut self, now: Instant) -> bool {
        let double = self
            .last_press
            .is_some_and(|prev| now.duration_since(prev) < Duration::from_millis(300));
        self.last_press = Some(now);
        double
    }

    /// Record the monitor the window is on, for the clamp and the snap.
    pub fn set_monitor_size(&mut self, size: Option<[f32; 2]>) {
        self.monitor_size = size;
    }

    /// The monitor size, if it has arrived.
    pub fn monitor_size(&self) -> Option<[f32; 2]> {
        self.monitor_size
    }

    /// A left press started a window drag: moves now count towards the settle
    /// check.
    pub fn begin_drag(&mut self) {
        self.dragging = true;
    }

    /// Record a window move. Only moves during a drag count: the `Moved` event
    /// a window emits when it first opens is ignored, and so are the moves of
    /// the snap animation (which is time-based, not drag-based).
    pub fn record_move(&mut self, position: [f32; 2]) {
        if !self.dragging {
            return;
        }
        self.position = Some(position);
        if self.snap.is_none() {
            self.move_pending = true;
            self.last_move = Instant::now();
        }
    }

    /// Whether the drag has been still long enough to settle.
    pub fn settle_due(&self) -> bool {
        self.move_pending && self.last_move.elapsed() >= SETTLE_DELAY
    }

    /// Begin a corner-snap animation from the current position to `to`.
    pub fn start_snap(&mut self, to: [f32; 2]) {
        if let Some(from) = self.position {
            self.snap = Some(Snap {
                from,
                to,
                started: Instant::now(),
            });
        }
    }

    /// Advance the snap animation, returning the position to move to. `None`
    /// when no snap runs or it has finished (the caller then persists).
    pub fn snap_step(&mut self) -> Option<[f32; 2]> {
        let snap = self.snap.as_ref()?;
        // Copy the fields out so the borrow of `self.snap` ends before the
        // assignment below.
        let from = snap.from;
        let to = snap.to;
        let started = snap.started;

        let elapsed = started.elapsed();
        let position = position::snap_position(from, to, elapsed);
        if elapsed >= position::SNAP_DURATION {
            self.snap = None;
            self.position = Some(to);
        } else {
            self.position = Some(position);
        }
        Some(position)
    }

    /// Whether a corner-snap animation is running.
    pub fn snapping(&self) -> bool {
        self.snap.is_some()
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

/// The message a failure verdict carries, for the fail phrase. A partial
/// verdict has no message of its own, so it falls back to the generic line.
fn verdict_message(verdict: &behavior::Verdict) -> Option<String> {
    match verdict {
        behavior::Verdict::Failed { message } => message.clone(),
        _ => None,
    }
}