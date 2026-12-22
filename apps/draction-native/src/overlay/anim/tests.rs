//! Unit tests for the Draky animation engine.
//!
//! These cover the list in the step-4 spec: no pose discontinuity across every
//! state pair, volume preservation, the minimum eating time, return to idle,
//! `reduce_motion` being static, frame indexes on the sheet, blink interval
//! bounds (seeded RNG), and the file-type chew rows.

use std::time::Duration;

use super::{
    BLINK_MAX_GAP, BLINK_MIN_GAP, Config, FileKind, Pose, State, Animator, static_pose,
};

const ALL_STATES: [State; 8] = [
    State::Idle,
    State::Hover,
    State::Eating,
    State::Success,
    State::Fail,
    State::TooBig,
    State::Sleep,
    State::Wave,
];

fn config() -> Config {
    Config {
        idle_behaviors: true,
        burp_on_success: true,
        file_type_munch: true,
        reduce_motion: false,
    }
}

/// The largest per-tick change a continuous channel may show. Generous enough
/// for the smoothest scripted motion (the fail shake, the success hops) but far
/// below a real jump, which would leap a whole target at once.
const MAX_SY_DELTA: f32 = 0.08;
const MAX_ROT_DELTA: f32 = 2.5;
const MAX_DXY_DELTA: f32 = 4.0;

/// The largest change between two consecutive poses, per channel.
fn deltas(a: &Pose, b: &Pose) -> (f32, f32, f32, f32) {
    (
        (a.sy - b.sy).abs(),
        (a.rot_deg - b.rot_deg).abs(),
        (a.dx - b.dx).abs(),
        (a.dy - b.dy).abs(),
    )
}

/// No pose discontinuity across every state pair: stepping through each
/// transition at a 16 ms tick never leaps a channel past the bound.
#[test]
fn no_pose_discontinuity_across_every_state_pair() {
    for &from in &ALL_STATES {
        for &to in &ALL_STATES {
            let mut animator = Animator::new(config(), 7);
            animator.reset(from, Duration::ZERO);
            let mut previous = animator.tick(Duration::ZERO);
            let mut now = 0.0f32;
            // Settle in `from`, switch to `to`, settle again.
            for _ in 0..120 {
                now += 0.016;
                let pose = animator.tick(Duration::from_secs_f32(now));
                let (sy, rot, dx, dy) = deltas(&previous, &pose);
                assert!(sy < MAX_SY_DELTA, "{from:?}->{to:?} sy jumped {sy}");
                assert!(rot < MAX_ROT_DELTA, "{from:?}->{to:?} rot jumped {rot}");
                assert!(dx < MAX_DXY_DELTA, "{from:?}->{to:?} dx jumped {dx}");
                assert!(dy < MAX_DXY_DELTA, "{from:?}->{to:?} dy jumped {dy}");
                previous = pose;
            }
            animator.set_state(to, Duration::from_secs_f32(now));
            for _ in 0..120 {
                now += 0.016;
                let pose = animator.tick(Duration::from_secs_f32(now));
                let (sy, rot, dx, dy) = deltas(&previous, &pose);
                assert!(sy < MAX_SY_DELTA, "{from:?}->{to:?} sy jumped {sy}");
                assert!(rot < MAX_ROT_DELTA, "{from:?}->{to:?} rot jumped {rot}");
                assert!(dx < MAX_DXY_DELTA, "{from:?}->{to:?} dx jumped {dx}");
                assert!(dy < MAX_DXY_DELTA, "{from:?}->{to:?} dy jumped {dy}");
                previous = pose;
            }
        }
    }
}

/// Volume preservation: `sx = 1 / sqrt(sy)` holds on every pose.
#[test]
fn volume_is_preserved() {
    let mut animator = Animator::new(config(), 3);
    animator.reset(State::Idle, Duration::ZERO);
    let mut now = 0.0f32;
    for state in ALL_STATES {
        animator.set_state(state, Duration::from_secs_f32(now));
        for _ in 0..90 {
            now += 0.016;
            let pose = animator.tick(Duration::from_secs_f32(now));
            let invariant = pose.sx * pose.sy.sqrt();
            assert!(
                (invariant - 1.0).abs() < 1e-3,
                "{state:?}: sx*sqrt(sy) = {invariant}, expected 1"
            );
        }
    }
}

/// The minimum eating time: a transition out of eating is held until 900 ms
/// have passed, even when the ingest would finish in 5 ms.
#[test]
fn eating_has_a_minimum_visible_duration() {
    let mut animator = Animator::new(config(), 1);
    animator.reset(State::Eating, Duration::ZERO);
    animator.set_state(State::Success, Duration::from_millis(5));
    assert_eq!(
        animator.state(),
        State::Eating,
        "left eating before the 900 ms minimum"
    );
    // Still eating at 800 ms.
    let _ = animator.tick(Duration::from_millis(800));
    assert_eq!(animator.state(), State::Eating);
    // Past 900 ms the queued success applies.
    let _ = animator.tick(Duration::from_millis(950));
    assert_eq!(animator.state(), State::Success);
}

/// Time-boxed states return to idle on their own.
#[test]
fn time_boxed_states_return_to_idle() {
    for (state, over) in [
        (State::Wave, 1.7),
        (State::Success, 1.7),
        (State::Fail, 1.6),
        (State::TooBig, 1.3),
    ] {
        let mut animator = Animator::new(config(), 5);
        animator.reset(state, Duration::ZERO);
        let _ = animator.tick(Duration::from_secs_f32(over));
        assert_eq!(
            animator.state(),
            State::Idle,
            "{state:?} did not return to idle"
        );
    }
}

/// `reduce_motion` is static: the same pose at every time, per state.
#[test]
fn reduce_motion_is_static() {
    let mut animator = Animator::new(
        Config {
            reduce_motion: true,
            ..config()
        },
        9,
    );
    for state in ALL_STATES {
        animator.reset(state, Duration::ZERO);
        let first = animator.tick(Duration::ZERO);
        for now in [0.5, 1.0, 3.0, 10.0] {
            let pose = animator.tick(Duration::from_secs_f32(now));
            assert_eq!(
                pose, first,
                "{state:?} moved under reduce_motion at {now}s"
            );
        }
        assert_eq!(first, static_pose(state));
    }
}

/// Every frame the engine produces is a valid sheet index (0..8).
#[test]
fn frame_indexes_stay_on_the_sheet() {
    let mut animator = Animator::new(config(), 11);
    let mut now = 0.0f32;
    for state in ALL_STATES {
        animator.set_state(state, Duration::from_secs_f32(now));
        for _ in 0..200 {
            now += 0.016;
            let pose = animator.tick(Duration::from_secs_f32(now));
            let (row, col) = pose.frame;
            assert!(row < 8 && col < 8, "{state:?} produced frame ({row}, {col})");
            assert!((0.0..=1.0).contains(&pose.glow));
        }
    }
}

/// Blink intervals stay inside the 2.5-6 s window (seeded RNG). Idle acts are
/// off so only blinks move the frame.
#[test]
fn blink_intervals_stay_in_bounds() {
    let mut animator = Animator::new(
        Config {
            idle_behaviors: false,
            ..config()
        },
        42,
    );
    animator.reset(State::Idle, Duration::ZERO);
    let mut starts = Vec::new();
    let mut in_blink = false;
    let mut now = 0.0f32;
    while now < 120.0 {
        now += 1.0 / 60.0;
        let pose = animator.tick(Duration::from_secs_f32(now));
        let blinking = pose.frame == (0, 3) || pose.frame == (0, 4);
        if blinking && !in_blink {
            starts.push(now);
            in_blink = true;
        } else if !blinking {
            in_blink = false;
        }
    }
    assert!(starts.len() >= 5, "only {} blinks in 120 s", starts.len());
    for pair in starts.windows(2) {
        let gap = pair[1] - pair[0];
        // A blink lasts up to 280 ms, so start-to-start is the gap plus that.
        assert!(
            gap >= BLINK_MIN_GAP - 0.05,
            "blink gap {gap} below the {BLINK_MIN_GAP}s minimum"
        );
        assert!(
            gap <= BLINK_MAX_GAP + 0.35,
            "blink gap {gap} above the {BLINK_MAX_GAP}s maximum"
        );
    }
}

/// Frame switches are instant: the pose at a time inside a frame slot shows
/// exactly that slot's frame, with no blend from the previous one.
#[test]
fn frame_switches_are_instant() {
    let mut animator = Animator::new(config(), 7);
    animator.reset(State::Wave, Duration::ZERO);
    // The wave cycles [0,5..7] at 140 ms; at 0.2 s the second slot shows.
    let pose = animator.tick(Duration::from_secs_f32(0.2));
    assert_eq!(pose.frame, (0, 6));
    // And one tick later the pose is the new slot at full strength: no
    // crossfade channel exists to blend with.
    let pose = animator.tick(Duration::from_secs_f32(0.2));
    assert_eq!(pose.frame, (0, 6));
}

/// With `file_type_munch` on, the chew frames follow the first file's type:
/// folder row 2, pdf row 3, doc row 4, ppt row 5.
#[test]
fn file_type_munch_picks_the_chew_row() {
    let mut animator = Animator::new(
        Config {
            file_type_munch: true,
            ..config()
        },
        1,
    );
    for (kind, row) in [
        (FileKind::Folder, 2),
        (FileKind::Pdf, 3),
        (FileKind::Doc, 4),
        (FileKind::Ppt, 5),
    ] {
        animator.reset(State::Eating, Duration::ZERO);
        animator.set_eating_file(kind);
        // Past the gulp and the first four cols, into the 4-6 loop.
        let pose = animator.tick(Duration::from_millis(950));
        assert_eq!(pose.frame.0, row, "{kind:?} chewed on the wrong row");
    }
}
