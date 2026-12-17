//! The Draky preview state shared by the settings panes.
//!
//! The Draky and About panes show a small animated Draky instead of a static
//! mark. This holds the [`Animator`] plus the last [`Pose`], and translates
//! wall-clock time into the [`Duration`] the engine wants. It is pure app state
//! — no iced types — so the engine stays testable and the view stays thin.

use std::time::{Duration, Instant};

use super::anim::{static_pose, Animator, Config, Pose, State};

/// The preview's RNG seed. Fixed, so the blink and idle-act timing is the same
/// on every run (the engine's RNG is seeded by design).
const PREVIEW_SEED: u64 = 0x0044_5241_4359;

/// The animated Draky preview behind the Draky and About hero cards.
pub struct DrakyPreview {
    animator: Animator,
    pose: Pose,
    started: Instant,
}

impl DrakyPreview {
    /// A preview resting in `state`, with `config` from the settings.
    pub fn new(config: Config, state: State) -> Self {
        let mut animator = Animator::new(config, PREVIEW_SEED);
        animator.reset(state, Duration::ZERO);
        let pose = animator.tick(Duration::ZERO);
        Self {
            animator,
            pose,
            started: Instant::now(),
        }
    }

    /// Restart in `state` from now, snapping the springs to rest. Called when a
    /// preview pane becomes visible, so it never inherits the previous pose.
    pub fn reset(&mut self, state: State) {
        self.animator.reset(state, Duration::ZERO);
        self.started = Instant::now();
        self.pose = self.animator.tick(Duration::ZERO);
    }

    /// Push new settings flags into the engine.
    pub fn set_config(&mut self, config: Config) {
        self.animator.set_config(config);
    }

    /// Trigger the "Wave hello" greeting. The engine returns to idle on its own
    /// once the wave finishes.
    pub fn wave(&mut self) {
        let now = self.started.elapsed();
        self.animator.set_state(State::Wave, now);
    }

    /// Advance the animation by the wall-clock time since the last tick.
    pub fn tick(&mut self) {
        let now = self.started.elapsed();
        self.pose = self.animator.tick(now);
    }

    /// The pose to render: the animated one, or the static key frame when
    /// `reduce_motion` is on (the subscription is off then, so `pose` is stale).
    pub fn display_pose(&self, reduce_motion: bool) -> Pose {
        if reduce_motion {
            static_pose(self.animator.state())
        } else {
            self.pose
        }
    }
}
