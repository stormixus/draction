//! The Draky overlay: sprite table, animation engine and the overlay window.
//!
//! `anim` is the pure animation engine (no iced types); `sprite` is the embedded
//! frame table; `platform` holds the macOS window tweaks; `position` persists
//! the window position and works out corner snapping; `view` draws the overlay.
//!
//! [`Overlay`] is the window's state: the Draky animation plus the position,
//! drag, double-click and sleep bookkeeping the window needs.

pub mod anim;
pub mod platform;
pub mod position;
pub mod preview;
pub mod sprite;
pub mod view;

use std::time::{Duration, Instant};

use anim::{Animator, Config, Pose, State, static_pose};

/// The overlay's RNG seed, so the blink and idle-act timing is reproducible.
const OVERLAY_SEED: u64 = 0x0044_5241_4b59;

/// The overlay window's base size in logical pixels, per the spec (300x300).
/// `draky_size` scales it.
pub const BASE_SIZE: f32 = 300.0;

/// How long the overlay sees no activity before Draky falls asleep.
pub const SLEEP_AFTER: Duration = Duration::from_secs(300);

/// How long the window must sit still after a drag before the position is
/// persisted and the corner snap (if any) starts.
pub const SETTLE_DELAY: Duration = Duration::from_millis(250);

/// An in-flight corner-snap animation: glide from `from` to `to`, starting at
/// `started`. The position is a pure function of the elapsed time, so a dropped
/// `Moved` event never stalls it.
struct Snap {
    from: [f32; 2],
    to: [f32; 2],
    started: Instant,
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
        }
    }

    /// Push new settings flags into the engine.
    pub fn set_config(&mut self, config: Config) {
        self.animator.set_config(config);
    }

    /// Advance the animation by the wall-clock time since the last tick.
    pub fn tick(&mut self) {
        let now = self.started.elapsed();
        self.pose = self.animator.tick(now);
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

    /// Restart the launch greeting (the wave) from now.
    pub fn greet(&mut self) {
        self.animator.reset(State::Wave, Duration::ZERO);
        self.started = Instant::now();
        self.pose = self.animator.tick(Duration::ZERO);
        self.mark_activity();
    }

    /// A file is hovering over the window: the anticipation state.
    pub fn hover(&mut self) {
        let now = self.started.elapsed();
        self.animator.set_state(State::Hover, now);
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