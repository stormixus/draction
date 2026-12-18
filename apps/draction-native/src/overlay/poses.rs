//! Sampled poses for the snapshot-mode contact sheet.
//!
//! For each [`State`], a fresh [`Animator`] is advanced on the same 30 fps grid
//! the overlay window ticks on, and the poses at 8 sample times are collected.
//! The contact sheet (`crate::snapshot_sheet`) renders them with the real
//! overlay view code, so the animation can be reviewed from one image.
//!
//! Pure: no iced types.

use std::time::Duration;

use super::anim::{Animator, Config, FileKind, Pose};
pub use super::anim::State;
use super::OVERLAY_SEED;

/// The states in sheet order, one row each.
pub const STATES: [State; 8] = [
    State::Idle,
    State::Hover,
    State::Eating,
    State::Success,
    State::Fail,
    State::TooBig,
    State::Sleep,
    State::Wave,
];

/// The number of sampled poses per state (one sheet column each).
pub const SAMPLES: usize = 8;

/// The tick grid the overlay window animates on (30 fps, ~33 ms).
const GRID: f32 = 1.0 / 30.0;

/// The row label for a state.
pub fn label(state: State) -> &'static str {
    match state {
        State::Idle => "idle",
        State::Hover => "hover",
        State::Eating => "eating",
        State::Success => "success",
        State::Fail => "fail",
        State::TooBig => "too_big",
        State::Sleep => "sleep",
        State::Wave => "wave",
    }
}

/// The sample times (seconds since the state started), per state.
///
/// The times sit inside each state's interesting window: the hover mouth-open
/// and loop, the typed chew columns, the burp phases, the shake decay, the
/// strain and shrug, the breathing cycles and the wave sway. The idle row
/// straddles the first blink — the seeded RNG blinks at ~3.24 s — so both
/// blink halves land on the sheet.
fn sample_times(state: State) -> [f32; SAMPLES] {
    match state {
        State::Idle => [0.0, 0.8, 1.6, 2.4, 3.3, 3.38, 4.0, 4.8],
        State::Hover => [0.0, 0.05, 0.1, 0.2, 0.35, 0.5, 0.7, 0.9],
        State::Eating => [0.0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6],
        State::Success => [0.0, 0.1, 0.25, 0.4, 0.55, 0.75, 0.95, 1.2],
        State::Fail => [0.0, 0.03, 0.08, 0.15, 0.3, 0.5, 0.8, 1.2],
        State::TooBig => [0.0, 0.15, 0.3, 0.45, 0.6, 0.75, 0.9, 1.1],
        State::Sleep => [0.0, 0.7, 1.4, 2.1, 2.8, 3.5, 4.2, 4.9],
        State::Wave => [0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 1.2, 1.4],
    }
}

/// Sample the poses for the contact sheet: one row per state, [`SAMPLES`]
/// poses each.
pub fn samples() -> Vec<(State, Vec<Pose>)> {
    STATES
        .iter()
        .map(|&state| {
            let times = sample_times(state);
            (state, sample_state(state, &times))
        })
        .collect()
}

/// The pose of `state` at time `t` (seconds since the state started), taken at
/// the first 30 fps grid point at or after `t` — the same grid the overlay
/// window ticks on. Used by the snapshot GIF stage.
pub fn pose_at(state: State, t: f32) -> Pose {
    let mut animator = Animator::new(config(), OVERLAY_SEED);
    animator.reset(state, Duration::ZERO);
    if state == State::Eating {
        // The typed chew columns (row 3) show the file-type munch.
        animator.set_eating_file(FileKind::Pdf);
    }
    let mut now = 0.0;
    let mut pose = animator.tick(Duration::ZERO);
    while now + 1e-4 < t {
        now += GRID;
        pose = animator.tick(Duration::from_secs_f64(now as f64));
    }
    pose
}

/// Advance a fresh animator through `times` on the 30 fps grid, collecting the
/// pose at the first grid point at or after each sample time.
fn sample_state(state: State, times: &[f32]) -> Vec<Pose> {
    let mut animator = Animator::new(config(), OVERLAY_SEED);
    animator.reset(state, Duration::ZERO);
    if state == State::Eating {
        // The typed chew columns (row 3) show the file-type munch.
        animator.set_eating_file(FileKind::Pdf);
    }
    let mut poses = Vec::with_capacity(times.len());
    let mut t = 0.0;
    let mut next = 0;
    while next < times.len() {
        let pose = animator.tick(Duration::from_secs_f64(t as f64));
        if t + 1e-4 >= times[next] {
            poses.push(pose);
            next += 1;
        }
        t += GRID;
    }
    poses
}

/// The engine config the sheet samples with: every behaviour flag on, so the
/// rows show the full choreography (idle acts, the burp, the typed munch).
fn config() -> Config {
    Config {
        idle_behaviors: true,
        burp_on_success: true,
        file_type_munch: true,
        reduce_motion: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sheet has one row per state and [`SAMPLES`] poses per row.
    #[test]
    fn the_sheet_has_eight_rows_of_eight_poses() {
        let samples = samples();
        assert_eq!(samples.len(), STATES.len());
        for (state, poses) in &samples {
            assert_eq!(poses.len(), SAMPLES, "{} row", label(*state));
        }
    }

    /// Every sampled frame is a valid sheet index, and every pose is finite
    /// with a positive scale.
    #[test]
    fn the_sampled_poses_are_renderable() {
        for (state, poses) in samples() {
            for pose in &poses {
                assert!(pose.frame.0 < 8 && pose.frame.1 < 8);
                assert!(pose.sx.is_finite() && pose.sy.is_finite());
                assert!(pose.sy > 0.0, "{} sy collapsed", label(state));
                assert!(pose.rot_deg.is_finite() && pose.dx.is_finite() && pose.dy.is_finite());
            }
        }
    }

    /// The idle row catches both blink halves (the seeded RNG blinks at
    /// ~3.24 s and the sample times straddle it).
    #[test]
    fn the_idle_samples_catch_a_blink() {
        let (_, poses) = samples()
            .into_iter()
            .find(|(state, _)| *state == State::Idle)
            .expect("the idle row");
        assert!(
            poses.iter().any(|pose| pose.frame == (0, 3)),
            "no blink half 1 on the idle row"
        );
        assert!(
            poses.iter().any(|pose| pose.frame == (0, 4)),
            "no blink half 2 on the idle row"
        );
    }

    /// The eating row chews on the pdf row (the typed munch), covering the
    /// whole column range 0-6.
    #[test]
    fn the_eating_row_shows_the_typed_chew() {
        let (_, poses) = samples()
            .into_iter()
            .find(|(state, _)| *state == State::Eating)
            .expect("the eating row");
        for pose in &poses {
            assert_eq!(pose.frame.0, 3, "the pdf chew left row 3");
        }
        let cols: Vec<u8> = poses.iter().map(|pose| pose.frame.1).collect();
        for col in 0..=6 {
            assert!(cols.contains(&col), "chew column {col} missing");
        }
    }

    /// The success row covers all four burp frames, and the wave row all three
    /// wave frames.
    #[test]
    fn the_success_and_wave_rows_cover_their_frames() {
        let find = |state: State| {
            samples()
                .into_iter()
                .find(|(s, _)| *s == state)
                .expect("the row")
                .1
        };
        let success = find(State::Success);
        for frame in [(7, 3), (7, 4), (7, 5), (7, 6)] {
            assert!(
                success.iter().any(|pose| pose.frame == frame),
                "burp frame {frame:?} missing"
            );
        }
        let wave = find(State::Wave);
        for frame in [(0, 5), (0, 6), (0, 7)] {
            assert!(
                wave.iter().any(|pose| pose.frame == frame),
                "wave frame {frame:?} missing"
            );
        }
    }
}
