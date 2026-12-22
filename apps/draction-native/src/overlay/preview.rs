//! The Draky preview state shared by the settings panes.
//!
//! The Draky and About panes show a small animated Draky instead of a static
//! mark. This holds the [`Animator`] plus the last [`Pose`], and translates
//! wall-clock time into the [`Duration`] the engine wants. It is pure app state
//! — no iced types — so the engine stays testable and the view stays thin.

use std::time::{Duration, Instant};

use super::anim::{static_pose, Animator, Config, Pose, State};
use super::lottie::anim::ClipPlayer;

/// The preview's RNG seed. Fixed, so the blink and idle-act timing is the same
/// on every run (the engine's RNG is seeded by design).
pub(crate) const PREVIEW_SEED: u64 = 0x0044_5241_4359;

/// The physical pixel size the preview Lottie renders at (shown at ~150 px).
const PREVIEW_LOTTIE_PX: u32 = 300;

/// The animated Draky preview behind the Draky and About hero cards.
pub struct DrakyPreview {
    animator: Animator,
    pose: Pose,
    started: Instant,
    /// The marker-driven Lottie player, when the Smooth style is active and a
    /// valid Lottie loaded (step 8-3). `None` means the sprite path.
    lottie: Option<ClipPlayer>,
    /// When the Lottie player was last ticked, for its `dt`.
    clip_last: Instant,
    /// The rendered Lottie frame (RGBA) and its dimensions, for the view.
    frame: Option<(Vec<u8>, u32, u32)>,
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
            lottie: None,
            clip_last: Instant::now(),
            frame: None,
        }
    }

    /// Install (or clear, with `None`) the marker-driven Lottie player.
    pub fn set_lottie(&mut self, player: Option<ClipPlayer>) {
        self.lottie = player;
        self.clip_last = Instant::now();
        self.frame = None;
    }

    /// The rendered Lottie frame and its dimensions, for the view.
    pub fn frame(&self) -> Option<&(Vec<u8>, u32, u32)> {
        self.frame.as_ref()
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
        if let Some(player) = &mut self.lottie {
            player.set_reduce_motion(config.reduce_motion);
        }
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
        // Advance the Lottie player with the animator's state (step 8-3).
        if let Some(player) = &mut self.lottie {
            let dt = self.clip_last.elapsed().as_secs_f32().min(0.1);
            self.clip_last = Instant::now();
            player.set_state(self.animator.state());
            player.tick(dt);
            if let Ok(buffer) = player.render(PREVIEW_LOTTIE_PX, PREVIEW_LOTTIE_PX) {
                self.frame = Some((buffer.to_vec(), PREVIEW_LOTTIE_PX, PREVIEW_LOTTIE_PX));
            }
        }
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
