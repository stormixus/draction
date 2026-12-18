//! The marker-driven Draky Lottie clip player (step 8-3, polished in 9-1).
//!
//! [`ClipPlayer`] wraps a [`DotLottiePlayer`] and turns the animation's
//! markers into a state machine: each [`State`] maps to a clip sequence (an
//! optional one-shot intro plus a resting loop), and the player advances the
//! current clip, lets one-shots finish, closes loops and crossfades between
//! clips so the pose never jumps.
//!
//! Transition rules:
//! * a one-shot plays to completion, then moves to the state's resting clip;
//! * a loop changes at its end, or immediately (with a short crossfade) when
//!   the user must see an instant reaction (hover, eat, fail and the
//!   one-shot reactions);
//! * leaving [`State::Sleep`] plays the `wake` one-shot first, so the user
//!   sees Draky wake up before the new state's clip (step 8-3c);
//! * every clip change crossfades over [`BLEND`] (150 ms) so no pose jumps.
//!   The frozen outgoing frame is clamped to the clip's end, so a one-shot
//!   that just finished crossfades from its *last* pose, not a wrapped one.
//!
//! Step 9-1 additions:
//! * **idle variations** — on top of the idle loop, small one-shot clips
//!   (`idle_blink`, `idle_look`, `idle_tail` when the animation carries them)
//!   fire from random-gap timers ([`variations::Scheduler`]), never two at
//!   once;
//! * **drag-over anticipation** — entering [`State::Hover`] plays a short
//!   crouch-and-rebound as a whole-frame transform ([`transform`](Self::transform))
//!   before the mouth opens;
//! * `reduce_motion` renders one still frame per state and never loops or
//!   schedules variations.

use crate::overlay::anim::State;

use super::dotlottie::DotLottiePlayer;
use super::variations::{self, Scheduler};
use super::{DrakyPlayer, LottieError};

/// The crossfade duration between clips, 150 ms (the task's maximum).
pub const BLEND: f32 = 0.150;

/// Clip indices, in [`super::REQUIRED_MARKERS`] order.
pub(crate) const IDLE: usize = 0;
pub(crate) const HOVER: usize = 1;
pub(crate) const OPEN_MOUTH: usize = 2;
pub(crate) const EAT: usize = 3;
pub(crate) const BURP: usize = 4;
pub(crate) const FAIL: usize = 5;
pub(crate) const SLEEP: usize = 6;
pub(crate) const WAKE: usize = 7;

/// The number of required clips.
const REQUIRED: usize = 8;

/// The optional idle-variation clip names, in [`variations`] kind order.
const VARIATION_NAMES: [&str; variations::COUNT] = ["idle_blink", "idle_look", "idle_tail"];

/// The clip index of a variation kind (required clips are `0..REQUIRED`).
fn variation_clip(kind: usize) -> usize {
    REQUIRED + kind
}

/// Anticipation timings, seconds, from the moment hover is entered. The
/// crouch leads so the anticipation reads *before* the mouth opens.
pub const ANTICIPATION_CROUCH: f32 = 0.090;
pub const ANTICIPATION_STRETCH: f32 = 0.150;
pub const ANTICIPATION_SETTLE: f32 = 0.300;
/// The crouch depth and the rebound peak on `sy`.
pub const ANTICIPATION_CROUCH_SY: f32 = 0.92;
pub const ANTICIPATION_STRETCH_SY: f32 = 1.07;

/// The `sy` of the hover anticipation at `t` seconds after entering hover.
fn anticipation_sy(t: f32) -> f32 {
    if t <= 0.0 {
        return 1.0;
    }
    if t < ANTICIPATION_CROUCH {
        let u = t / ANTICIPATION_CROUCH;
        1.0 + (ANTICIPATION_CROUCH_SY - 1.0) * u
    } else if t < ANTICIPATION_STRETCH {
        let u = (t - ANTICIPATION_CROUCH) / (ANTICIPATION_STRETCH - ANTICIPATION_CROUCH);
        ANTICIPATION_CROUCH_SY + (ANTICIPATION_STRETCH_SY - ANTICIPATION_CROUCH_SY) * u
    } else if t < ANTICIPATION_SETTLE {
        let u = (t - ANTICIPATION_STRETCH) / (ANTICIPATION_SETTLE - ANTICIPATION_STRETCH);
        ANTICIPATION_STRETCH_SY + (1.0 - ANTICIPATION_STRETCH_SY) * u
    } else {
        1.0
    }
}

/// A clip's frame range and whether it loops.
#[derive(Debug, Clone, Copy)]
struct Clip {
    start: f32,
    end: f32,
    fps: f32,
    is_loop: bool,
}

impl Clip {
    fn duration(&self) -> f32 {
        (self.end - self.start) / self.fps
    }

    /// The render time (seconds) at a clip-local progress 0..1.
    fn time_at(&self, progress: f32) -> f32 {
        (self.start + progress * (self.end - self.start)) / self.fps
    }
}

/// The clip sequence a state asks for: `(intro one-shot, resting loop,
/// immediate)`. `immediate` marks the reactions the user must see at once
/// (hover, eat, fail and the one-shot outcomes); the calm states (idle, sleep)
/// wait for the running loop to close.
fn state_clips(state: State) -> (Option<usize>, usize, bool) {
    match state {
        State::Idle => (None, IDLE, false),
        State::Hover => (Some(OPEN_MOUTH), HOVER, true),
        State::Eating => (None, EAT, true),
        State::Success => (Some(BURP), IDLE, true),
        State::Fail => (Some(FAIL), IDLE, true),
        State::TooBig => (Some(FAIL), IDLE, true),
        State::Sleep => (None, SLEEP, false),
        State::Wave => (Some(WAKE), IDLE, true),
    }
}

/// The still frame `reduce_motion` shows for a state: `(clip, progress)`.
fn reduce_motion_pose(state: State) -> (usize, f32) {
    match state {
        State::Idle => (IDLE, 0.0),
        State::Hover => (HOVER, 0.0),
        State::Eating => (EAT, 0.0),
        State::Success => (BURP, 0.34),
        State::Fail | State::TooBig => (FAIL, 0.6),
        State::Sleep => (SLEEP, 0.0),
        State::Wave => (WAKE, 0.5),
    }
}

/// The in-flight crossfade: the frozen outgoing frame mixed into the incoming
/// clip over [`BLEND`].
struct Blend {
    active: bool,
    progress: f32,
    from_clip: usize,
    from_progress: f32,
    captured: bool,
    from_frame: Vec<u8>,
}

/// The marker-driven clip player. See the module docs.
pub struct ClipPlayer {
    player: DotLottiePlayer,
    clips: [Clip; REQUIRED],
    /// The optional idle-variation clips, in [`variations`] kind order.
    variations: [Option<Clip>; variations::COUNT],
    default_clip: Clip,
    scheduler: Scheduler,
    state: State,
    intro_done: bool,
    clip: usize,
    progress: f32,
    pending: Option<usize>,
    blend: Blend,
    reduce_motion: bool,
    output: Vec<u8>,
    /// The player's own clock, seconds since it was created; the variation
    /// timers and the anticipation read it.
    clock: f32,
    /// When hover was entered (the anticipation's time base), if hovering.
    hover_start: Option<f32>,
    /// The idle loop's progress, saved while a variation plays.
    var_saved_progress: f32,
}

impl ClipPlayer {
    /// A player over an already-loaded `player`, resting in [`State::Idle`].
    ///
    /// The caller must have loaded the animation and checked its markers (see
    /// [`super::load_and_validate`]); the eight required clips are read from
    /// the markers by name, and the optional idle-variation clips
    /// (`idle_blink`, `idle_look`, `idle_tail`) when present. `seed` makes the
    /// variation timers reproducible.
    pub fn new(player: DotLottiePlayer, reduce_motion: bool, seed: u64) -> Self {
        let fps = player.frame_rate().max(1.0);
        let default_clip = Clip {
            start: 0.0,
            end: 1.0,
            fps,
            is_loop: false,
        };
        let mut clips = [default_clip; REQUIRED];
        // Match each marker by name to its slot, so an override file with the
        // markers in a different order still maps correctly.
        let names = [
            "idle",
            "hover",
            "open_mouth",
            "eat",
            "burp_success",
            "fail_shake",
            "sleep",
            "wake",
        ];
        for (slot, &name) in names.iter().enumerate() {
            if let Some(marker) = player.markers().iter().find(|m| m.name == name) {
                clips[slot] = Clip {
                    start: marker.start,
                    end: marker.end,
                    fps,
                    is_loop: matches!(name, "idle" | "hover" | "eat" | "sleep"),
                };
            }
        }
        let mut variations = [None; variations::COUNT];
        for (slot, &name) in VARIATION_NAMES.iter().enumerate() {
            if let Some(marker) = player.markers().iter().find(|m| m.name == name) {
                variations[slot] = Some(Clip {
                    start: marker.start,
                    end: marker.end,
                    fps,
                    is_loop: false,
                });
            }
        }
        Self {
            player,
            clips,
            variations,
            default_clip,
            scheduler: Scheduler::new(seed, 0.0),
            state: State::Idle,
            intro_done: true,
            clip: IDLE,
            progress: 0.0,
            pending: None,
            blend: Blend {
                active: false,
                progress: 0.0,
                from_clip: IDLE,
                from_progress: 0.0,
                captured: false,
                from_frame: Vec::new(),
            },
            reduce_motion,
            output: Vec::new(),
            clock: 0.0,
            hover_start: None,
            var_saved_progress: 0.0,
        }
    }

    /// The animation state the player is targeting.
    pub fn state(&self) -> State {
        self.state
    }

    /// The whole-frame transform to draw the current frame with: the hover
    /// anticipation's squash and stretch (`sx`, `sy`), volume-preserving.
    /// `(1.0, 1.0)` outside the anticipation window.
    pub fn transform(&self) -> (f32, f32) {
        let Some(start) = self.hover_start else {
            return (1.0, 1.0);
        };
        let sy = anticipation_sy(self.clock - start).max(0.05);
        (1.0 / sy.sqrt(), sy)
    }

    /// Switch between animating and the still-frame `reduce_motion` mode.
    pub fn set_reduce_motion(&mut self, reduce: bool) {
        self.reduce_motion = reduce;
        if reduce {
            self.scheduler.cancel();
            self.hover_start = None;
        }
    }

    /// Ask for `state`. Immediate reactions crossfade at once; the calm states
    /// wait for the running loop to close (a running one-shot always finishes).
    /// Leaving [`State::Sleep`] plays the `wake` one-shot first, so the user
    /// sees Draky wake up before the new state's clip (step 8-3c).
    pub fn set_state(&mut self, state: State) {
        if self.reduce_motion {
            self.state = state;
            return;
        }
        if state == self.state {
            return;
        }
        let leaving_sleep = self.state == State::Sleep && state != State::Sleep;
        self.state = state;
        self.intro_done = false;
        // The hover anticipation runs from the moment hover is entered.
        self.hover_start = if state == State::Hover {
            Some(self.clock)
        } else {
            None
        };
        // Variations only run in idle; re-anchor the timers on entering it and
        // drop any playing variation on leaving it.
        if state == State::Idle {
            self.scheduler.reschedule(self.clock);
        } else {
            self.scheduler.cancel();
        }
        let (intro, rest, immediate) = state_clips(state);
        let desired = if leaving_sleep {
            WAKE
        } else {
            intro.unwrap_or(rest)
        };
        let current_is_oneshot = !self.clip(self.clip).is_loop && self.progress < 1.0;
        if current_is_oneshot {
            // A one-shot finishes before the next clip starts.
            self.pending = Some(desired);
        } else if immediate || !self.clip(desired).is_loop {
            // An instant reaction (or a one-shot target): crossfade now.
            self.pending = None;
            self.start_blend_to(desired);
        } else {
            // A calm state: wait for the loop to close.
            self.pending = Some(desired);
        }
    }

    /// Advance the animation by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        if self.reduce_motion {
            return;
        }
        self.clock += dt;
        if self.blend.active {
            self.blend.progress += dt / BLEND;
            if self.blend.progress >= 1.0 {
                self.blend.active = false;
            }
        }
        let dur = self.clip(self.clip).duration();
        if dur > 0.0 {
            self.progress += dt / dur;
        }

        // A playing idle variation is a one-shot; when it ends, crossfade back
        // to the idle loop at the progress it was paused at.
        if self.scheduler.active_kind().is_some() {
            if self.progress >= 1.0 {
                self.start_blend_to(IDLE);
                self.progress = self.var_saved_progress;
                self.scheduler.finish(self.clock);
            }
            return;
        }

        let current_is_loop = self.clip(self.clip).is_loop;
        if !current_is_loop && self.progress >= 1.0 {
            // The one-shot finished: note the intro, then move on.
            let (intro, _, _) = state_clips(self.state);
            if intro == Some(self.clip) {
                self.intro_done = true;
            }
            let target = self.pending.take().unwrap_or_else(|| {
                let (intro2, rest2, _) = state_clips(self.state);
                match intro2 {
                    Some(i) if !self.intro_done => i,
                    _ => rest2,
                }
            });
            self.start_blend_to(target);
        } else if current_is_loop && self.progress >= 1.0 {
            // The loop closed: wrap, and switch if a calm transition waited.
            self.progress -= 1.0;
            if let Some(p) = self.pending.take() {
                self.start_blend_to(p);
            }
        }

        // Schedule an idle variation: only in idle, never mid-crossfade and
        // never while one is already playing (the scheduler enforces that).
        if self.state == State::Idle && !self.blend.active {
            let mut available = [false; variations::COUNT];
            let mut durations = [0.0; variations::COUNT];
            for kind in 0..variations::COUNT {
                if let Some(clip) = self.variations[kind] {
                    available[kind] = true;
                    durations[kind] = clip.duration();
                }
            }
            if let Some(decision) = self.scheduler.poll(self.clock, available, durations) {
                self.var_saved_progress = self.progress;
                self.start_blend_to(variation_clip(decision.kind));
            }
        }
    }

    /// The in-flight crossfade's frozen outgoing clip and its progress, for
    /// the transition tests. `None` when no blend is active.
    #[cfg(test)]
    pub fn blend_debug(&self) -> Option<(usize, f32)> {
        self.blend
            .active
            .then_some((self.blend.from_clip, self.blend.from_progress))
    }

    /// The clip the player is on now, for the transition tests.
    #[cfg(test)]
    pub fn current_clip(&self) -> usize {
        self.clip
    }

    /// The idle variation currently playing, for the timer tests.
    #[cfg(test)]
    pub fn variation_active(&self) -> Option<usize> {
        self.scheduler.active_kind()
    }

    /// The clip at `index`: a required clip (`0..REQUIRED`) or an optional
    /// variation clip (`REQUIRED + kind`).
    fn clip(&self, index: usize) -> Clip {
        match index.checked_sub(REQUIRED) {
            Some(kind) => self.variations[kind].unwrap_or(self.default_clip),
            None => self.clips[index],
        }
    }

    /// Begin a crossfade to clip `target`, freezing the current frame. The
    /// frozen progress is clamped to the clip's end, so a one-shot that just
    /// finished freezes its last pose instead of a wrapped one.
    fn start_blend_to(&mut self, target: usize) {
        if target == self.clip && !self.blend.active {
            self.progress = self.progress.fract();
            return;
        }
        self.blend.from_clip = self.clip;
        self.blend.from_progress = self.progress.clamp(0.0, 1.0);
        self.blend.active = true;
        self.blend.progress = 0.0;
        self.blend.captured = false;
        self.clip = target;
        self.progress = 0.0;
    }

    /// Render the current frame (crossfaded when a blend is running) at
    /// `width` x `height` into straight-alpha RGBA.
    pub fn render(&mut self, width: u32, height: u32) -> Result<&[u8], LottieError> {
        if width == 0 || height == 0 {
            return Err(LottieError::InvalidSize { width, height });
        }
        if self.reduce_motion {
            let (clip, progress) = reduce_motion_pose(self.state);
            let time = self.clip(clip).time_at(progress);
            let frame = self.player.render(time, width, height)?.to_vec();
            self.output = frame;
            return Ok(&self.output);
        }

        // Capture the frozen outgoing frame on the blend's first render.
        if self.blend.active && !self.blend.captured {
            let time = self
                .clip(self.blend.from_clip)
                .time_at(self.blend.from_progress);
            let frame = self.player.render(time, width, height)?.to_vec();
            self.blend.from_frame = frame;
            self.blend.captured = true;
        }

        let time = self.clip(self.clip).time_at(self.progress.fract());
        let current = self.player.render(time, width, height)?.to_vec();

        if self.blend.active && self.blend.captured {
            let t = self.blend.progress.clamp(0.0, 1.0);
            self.output.clear();
            self.output.reserve(current.len());
            for (i, &c) in current.iter().enumerate() {
                let from = self.blend.from_frame.get(i).copied().unwrap_or(c);
                let mixed = from as f32 * (1.0 - t) + c as f32 * t;
                self.output.push(mixed.round().clamp(0.0, 255.0) as u8);
            }
        } else {
            self.output = current;
        }
        Ok(&self.output)
    }
}
