//! The marker-driven Draky Lottie clip player (step 8-3).
//!
//! [`ClipPlayer`] wraps a [`DotLottiePlayer`] and turns the animation's eight
//! markers into a state machine: each [`State`] maps to a clip sequence (an
//! optional one-shot intro plus a resting loop), and the player advances the
//! current clip, lets one-shots finish, closes loops and crossfades between
//! clips so the pose never jumps.
//!
//! Transition rules (step 8-3):
//! * a one-shot plays to completion, then moves to the state's resting clip;
//! * a loop changes at its end, or immediately (with a short crossfade) when
//!   the user must see an instant reaction (hover, eat, fail and the
//!   one-shot reactions);
//! * every clip change crossfades over [`BLEND`] (150 ms) so no pose jumps.
//!
//! `reduce_motion` renders one still frame per state and never loops.

use crate::overlay::anim::State;

use super::dotlottie::DotLottiePlayer;
use super::{DrakyPlayer, LottieError};

/// The crossfade duration between clips, 150 ms (the task's maximum).
pub const BLEND: f32 = 0.150;

/// Clip indices, in [`super::REQUIRED_MARKERS`] order.
const IDLE: usize = 0;
const HOVER: usize = 1;
const OPEN_MOUTH: usize = 2;
const EAT: usize = 3;
const BURP: usize = 4;
const FAIL: usize = 5;
const SLEEP: usize = 6;
const WAKE: usize = 7;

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
    clips: [Clip; 8],
    state: State,
    intro_done: bool,
    clip: usize,
    progress: f32,
    pending: Option<usize>,
    blend: Blend,
    reduce_motion: bool,
    output: Vec<u8>,
}

impl ClipPlayer {
    /// A player over an already-loaded `player`, resting in [`State::Idle`].
    ///
    /// The caller must have loaded the animation and checked its markers (see
    /// [`super::load_and_validate`]); the eight clips are read from the
    /// markers in [`super::REQUIRED_MARKERS`] order.
    pub fn new(player: DotLottiePlayer, reduce_motion: bool) -> Self {
        let fps = player.frame_rate().max(1.0);
        let default_clip = Clip {
            start: 0.0,
            end: 1.0,
            fps,
            is_loop: false,
        };
        let mut clips = [default_clip; 8];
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
        Self {
            player,
            clips,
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
        }
    }

    /// The animation state the player is targeting.
    pub fn state(&self) -> State {
        self.state
    }

    /// Switch between animating and the still-frame `reduce_motion` mode.
    pub fn set_reduce_motion(&mut self, reduce: bool) {
        self.reduce_motion = reduce;
    }

    /// Ask for `state`. Immediate reactions crossfade at once; the calm states
    /// wait for the running loop to close (a running one-shot always finishes).
    pub fn set_state(&mut self, state: State) {
        if self.reduce_motion {
            self.state = state;
            return;
        }
        if state == self.state {
            return;
        }
        self.state = state;
        self.intro_done = false;
        let (intro, rest, immediate) = state_clips(state);
        let desired = intro.unwrap_or(rest);
        let current_is_oneshot = !self.clips[self.clip].is_loop && self.progress < 1.0;
        if current_is_oneshot {
            // A one-shot finishes before the next clip starts.
            self.pending = Some(desired);
        } else if immediate || !self.clips[desired].is_loop {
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
        if self.blend.active {
            self.blend.progress += dt / BLEND;
            if self.blend.progress >= 1.0 {
                self.blend.active = false;
            }
        }
        let dur = self.clips[self.clip].duration();
        if dur > 0.0 {
            self.progress += dt / dur;
        }

        let current_is_loop = self.clips[self.clip].is_loop;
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
    }

    /// Begin a crossfade to clip `target`, freezing the current frame.
    fn start_blend_to(&mut self, target: usize) {
        if target == self.clip && !self.blend.active {
            self.progress = self.progress.fract();
            return;
        }
        self.blend.from_clip = self.clip;
        self.blend.from_progress = self.progress.fract();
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
            let time = self.clips[clip].time_at(progress);
            let frame = self.player.render(time, width, height)?.to_vec();
            self.output = frame;
            return Ok(&self.output);
        }

        // Capture the frozen outgoing frame on the blend's first render.
        if self.blend.active && !self.blend.captured {
            let time = self
                .clips[self.blend.from_clip]
                .time_at(self.blend.from_progress);
            let frame = self.player.render(time, width, height)?.to_vec();
            self.blend.from_frame = frame;
            self.blend.captured = true;
        }

        let time = self.clips[self.clip].time_at(self.progress.fract());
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
