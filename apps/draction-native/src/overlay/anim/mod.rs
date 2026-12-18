//! The Draky animation engine: a pure-Rust state machine that turns a time
//! into a [`Pose`], with no iced types and no clock of its own.
//!
//! The engine is ported from the ANIMATION ENGINE and States sections of
//! `docs/design/iced-step4-spec.md`. Every channel (`sy`, `rot`, `dx`, `dy`,
//! `glow`) is a damped spring integrated with a fixed 1/120 s substep, so a
//! state change continues from the current pose and velocity and never jumps.
//! `sx` follows from `sy` by volume preservation (`sx = 1 / sqrt(sy)`), and the
//! pivot is the feet — the view plants the bottom, the engine only scales.
//!
//! Time is passed in as a [`Duration`] since the animator started; the RNG is a
//! tiny seeded xorshift (see [`spring::Rng`]), so blink and idle-act timing is
//! reproducible.

pub mod spring;
pub mod states;

use std::time::Duration;

use spring::{Rng, Spring};
pub use states::{FileKind, State, Targets};
use states::{
    ACT_MAX_GAP, ACT_MIN_GAP, ACT_STRETCH_SY, BLINK_DOUBLE_CHANCE, BLINK_MAX_GAP, BLINK_MIN_GAP,
    blink_frame, eating_frame, eating_targets, fail_frame, fail_targets, hover_frame,
    hover_targets, idle_look_frame, idle_targets, sleep_frame, sleep_targets, state_duration,
    static_frame, static_glow, success_frame, success_targets, too_big_frame, too_big_targets,
    wave_frame, wave_targets,
};

/// Fixed integration substep, 1/120 s, per the spec.
pub const SUBSTEP: f32 = 1.0 / 120.0;
/// A tick's `dt` is clamped to 50 ms, per the spec.
pub const DT_CLAMP: f32 = 0.050;
/// Frames crossfade over 60 ms, per the spec.
pub const CROSSFADE: f32 = 0.060;
/// The minimum visible eating duration, 900 ms, per the spec.
pub const EATING_MIN: Duration = Duration::from_millis(900);

/// One rendered frame of the Draky animation.
///
/// `frame` and `prev_frame` are `(row, col)` into the 8x8 sprite sheet; during
/// the 60 ms crossfade the view blends `prev_frame` into `frame` by
/// `crossfade` (0 = fully previous, 1 = fully current).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Horizontal scale (derived from `sy` by volume preservation).
    pub sx: f32,
    /// Vertical scale.
    pub sy: f32,
    /// Rotation, degrees.
    pub rot_deg: f32,
    /// Horizontal offset, px.
    pub dx: f32,
    /// Vertical offset, px.
    pub dy: f32,
    /// The current frame, `(row, col)`.
    pub frame: (u8, u8),
    /// The frame being crossfaded out.
    pub prev_frame: (u8, u8),
    /// Crossfade progress, 0..1.
    pub crossfade: f32,
    /// Glow intensity, 0..1. The view tints it by state.
    pub glow: f32,
}

/// The settings flags the engine reads, copied from `Settings` by the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Config {
    /// `draky_idle_behaviors`: allow the periodic idle acts.
    pub idle_behaviors: bool,
    /// `draky_burp_on_success`: the full burp, or a single hop.
    pub burp_on_success: bool,
    /// `draky_file_type_munch`: chew frames follow the file type.
    pub file_type_munch: bool,
    /// `reduce_motion`: a static key frame per state, no animation.
    pub reduce_motion: bool,
}

/// The animation state machine. See the module docs.
pub struct Animator {
    config: Config,
    rng: Rng,
    state: State,
    desired: State,
    state_start: Duration,
    last_now: Duration,
    sy: Spring,
    rot: Spring,
    dx: Spring,
    dy: Spring,
    glow: Spring,
    frame: (u8, u8),
    prev_frame: (u8, u8),
    crossfade_start: Duration,
    next_blink: Duration,
    blink_start: Duration,
    blink_until: Duration,
    blink_active: bool,
    next_act: Duration,
    act_start: Duration,
    act_until: Duration,
    act_active: bool,
    act_look: bool,
    eating_file: FileKind,
}

impl Animator {
    /// A new animator in [`State::Idle`], seeded with `seed`.
    ///
    /// Call [`set_state`](Self::set_state) (or [`reset`](Self::reset)) right
    /// after to anchor the blink and idle-act schedules to a start time.
    pub fn new(config: Config, seed: u64) -> Self {
        Self {
            config,
            rng: Rng::new(seed),
            state: State::Idle,
            desired: State::Idle,
            state_start: Duration::ZERO,
            last_now: Duration::ZERO,
            sy: Spring::new(1.0),
            rot: Spring::new(0.0),
            dx: Spring::new(0.0),
            dy: Spring::new(0.0),
            glow: Spring::new(0.0),
            frame: (0, 0),
            prev_frame: (0, 0),
            crossfade_start: Duration::ZERO,
            next_blink: Duration::ZERO,
            blink_start: Duration::ZERO,
            blink_until: Duration::ZERO,
            blink_active: false,
            next_act: Duration::ZERO,
            act_start: Duration::ZERO,
            act_until: Duration::ZERO,
            act_active: false,
            act_look: false,
            eating_file: FileKind::Other,
        }
    }

    /// The state the animator is actually in.
    pub fn state(&self) -> State {
        self.state
    }

    /// Replace the settings flags the engine reads (the app pushes them from
    /// `Settings` whenever they change).
    pub fn set_config(&mut self, config: Config) {
        self.config = config;
    }

    /// Pick the chew frames by the first dropped file's type.
    #[allow(dead_code)] // the overlay's drop handler calls this; the previews do not eat
    pub fn set_eating_file(&mut self, kind: FileKind) {
        self.eating_file = kind;
    }

    /// Ask for `state` at time `now`.
    ///
    /// Leaving [`State::Eating`] is deferred until the minimum visible duration
    /// has elapsed, so a 5 ms ingest still shows the chew; the request is queued
    /// and [`tick`](Self::tick) applies it. Every other transition is immediate.
    pub fn set_state(&mut self, state: State, now: Duration) {
        self.desired = state;
        if self.state != State::Eating {
            self.enter(state, now);
        }
    }

    /// Restart in `state`, snapping the springs to rest. Used when a preview
    /// pane is (re)shown, so a fresh preview never inherits the old pose.
    pub fn reset(&mut self, state: State, now: Duration) {
        self.sy.reset(1.0);
        self.rot.reset(0.0);
        self.dx.reset(0.0);
        self.dy.reset(0.0);
        self.glow.reset(0.0);
        self.last_now = now;
        self.enter(state, now);
    }

    /// Advance the animation to `now` and return the pose to render.
    pub fn tick(&mut self, now: Duration) -> Pose {
        if self.config.reduce_motion {
            return static_pose(self.state);
        }

        // Apply a queued transition once the eating minimum allows it.
        if self.desired != self.state {
            let elapsed = now.saturating_sub(self.state_start);
            if self.state != State::Eating || elapsed >= EATING_MIN {
                self.enter(self.desired, now);
            }
        }

        // Time-boxed states return to idle on their own.
        if let Some(dur) = state_duration(self.state, self.config.burp_on_success)
            && now.saturating_sub(self.state_start).as_secs_f32() >= dur
        {
            self.enter(State::Idle, now);
        }

        let t = now.saturating_sub(self.state_start).as_secs_f32();
        if self.state == State::Idle {
            self.update_idle_schedulers(now);
        }

        let targets = self.state_targets(t);
        let frame = self.state_frame(t, now);

        self.sy.set_target(targets.sy);
        self.rot.set_target(targets.rot);
        self.dx.set_target(targets.dx);
        self.dy.set_target(targets.dy);
        self.glow.set_target(targets.glow);

        // Integrate with fixed substeps; a long tick is clamped, not skipped.
        let dt = now
            .saturating_sub(self.last_now)
            .as_secs_f32()
            .min(DT_CLAMP);
        self.last_now = now;
        let mut remaining = dt;
        while remaining > 1e-6 {
            let h = remaining.min(SUBSTEP);
            self.sy.step(h);
            self.rot.step(h);
            self.dx.step(h);
            self.dy.step(h);
            self.glow.step(h);
            remaining -= h;
        }

        // Frame crossfade: a new frame starts a 60 ms blend from the old one.
        if frame != self.frame {
            self.prev_frame = self.frame;
            self.frame = frame;
            self.crossfade_start = now;
        }
        // With nothing to blend (`frame == prev_frame`, the fresh-animator
        // case) the blend is complete, so the frame shows at full opacity
        // instead of fading in from an empty previous frame.
        let crossfade = if self.frame == self.prev_frame {
            1.0
        } else {
            (now.saturating_sub(self.crossfade_start)
                .as_secs_f32()
                / CROSSFADE)
                .clamp(0.0, 1.0)
        };

        // Volume-preserving squash/stretch; the feet stay planted in the view.
        let sy = self.sy.position.max(0.05);
        let sx = 1.0 / sy.sqrt();
        Pose {
            sx,
            sy,
            rot_deg: self.rot.position,
            dx: self.dx.position,
            dy: self.dy.position,
            frame: self.frame,
            prev_frame: self.prev_frame,
            crossfade,
            glow: self.glow.position.clamp(0.0, 1.0),
        }
    }

    /// Move into `state`, resetting its clock and the idle schedulers. The
    /// springs keep their position and velocity, so the pose never jumps.
    fn enter(&mut self, state: State, now: Duration) {
        self.state = state;
        self.desired = state;
        self.state_start = now;
        self.blink_active = false;
        self.next_blink = now
            + Duration::from_secs_f32(self.rng.range(BLINK_MIN_GAP, BLINK_MAX_GAP));
        self.act_active = false;
        self.next_act = now
            + Duration::from_secs_f32(self.rng.range(ACT_MIN_GAP, ACT_MAX_GAP));
    }

    /// Schedule blinks and idle acts while idle.
    fn update_idle_schedulers(&mut self, now: Duration) {
        if !self.blink_active && now >= self.next_blink {
            self.blink_active = true;
            self.blink_start = now;
            let double = self.rng.chance(BLINK_DOUBLE_CHANCE);
            let dur = if double { 4.0 } else { 2.0 } * states::BLINK_HALF;
            self.blink_until = now + Duration::from_secs_f32(dur);
        } else if self.blink_active && now >= self.blink_until {
            self.blink_active = false;
            self.next_blink = now
                + Duration::from_secs_f32(self.rng.range(BLINK_MIN_GAP, BLINK_MAX_GAP));
        }

        if self.config.idle_behaviors && !self.act_active && now >= self.next_act {
            self.act_active = true;
            self.act_start = now;
            self.act_look = self.rng.chance(0.5);
            let dur = if self.act_look {
                states::ACT_LOOK_DURATION
            } else {
                states::ACT_STRETCH_DURATION
            };
            self.act_until = now + Duration::from_secs_f32(dur);
        } else if self.act_active && now >= self.act_until {
            self.act_active = false;
            self.next_act = now
                + Duration::from_secs_f32(self.rng.range(ACT_MIN_GAP, ACT_MAX_GAP));
        }
    }

    /// The spring targets the current state asks for at time-in-state `t`.
    fn state_targets(&self, t: f32) -> Targets {
        match self.state {
            State::Idle => {
                let mut targets = idle_targets(t);
                // A stretch act overrides the breathing with a fixed stretch.
                if self.act_active && !self.act_look {
                    targets.sy = ACT_STRETCH_SY;
                }
                targets
            }
            State::Hover => hover_targets(t),
            State::Eating => eating_targets(t),
            State::Success => success_targets(t, self.config.burp_on_success),
            State::Fail => fail_targets(t),
            State::TooBig => too_big_targets(t),
            State::Sleep => sleep_targets(t),
            State::Wave => wave_targets(t),
        }
    }

    /// The frame the current state shows at time-in-state `t`.
    fn state_frame(&self, t: f32, now: Duration) -> (u8, u8) {
        match self.state {
            State::Idle => {
                if self.blink_active {
                    blink_frame(now.saturating_sub(self.blink_start).as_secs_f32())
                } else if self.act_active && self.act_look {
                    idle_look_frame(now.saturating_sub(self.act_start).as_secs_f32())
                } else {
                    (0, 0)
                }
            }
            State::Hover => hover_frame(t),
            State::Eating => eating_frame(t, self.eating_file, self.config.file_type_munch),
            State::Success => success_frame(t, self.config.burp_on_success),
            State::Fail => fail_frame(),
            State::TooBig => too_big_frame(t),
            State::Sleep => sleep_frame(),
            State::Wave => wave_frame(t),
        }
    }
}

/// The static pose shown for `state` when `reduce_motion` is on: a key frame,
/// no springs, no bob, no shake, no crossfade.
pub fn static_pose(state: State) -> Pose {
    let frame = static_frame(state);
    Pose {
        sx: 1.0,
        sy: 1.0,
        rot_deg: 0.0,
        dx: 0.0,
        dy: 0.0,
        frame,
        prev_frame: frame,
        crossfade: 1.0,
        glow: static_glow(state),
    }
}

#[cfg(test)]
mod tests;
