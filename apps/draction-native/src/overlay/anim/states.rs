//! Per-state frame schedules and spring-target curves for the Draky engine.
//!
//! Everything here is a pure function of the time spent in the state (plus the
//! config flags the spec names). The [`Animator`](super::Animator) owns the
//! schedulers that need randomness (blink and idle-act timing) and the springs;
//! this module only says *what* each state asks of them.
//!
//! Frame indexes are `(row, col)` into the 8x8 sheet, matching the spec's
//! `[row, col]` notation.

use std::f32::consts::PI;

/// The Draky animation states from the step-4 spec.
///
/// The binary's settings previews drive [`State::Idle`] and [`State::Wave`];
/// the remaining variants are exercised by the engine's unit tests and will
/// drive the overlay window in a later sub-step. They are part of the engine's
/// state set, so the binary build allows the ones it does not construct yet.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    /// Breathing, blinking, occasional idle acts.
    #[default]
    Idle,
    /// A file is hovering: anticipation crouch, then an open-mouth loop.
    Hover,
    /// Gulp, then chewing; the chew frames follow the first file's type.
    Eating,
    /// The success burp (or, with the burp off, a single happy hop).
    Success,
    /// A failed ingest: shake, droop, red glow.
    Fail,
    /// A file too big: strain, then the shrug frames.
    TooBig,
    /// Five minutes without activity: closed eyes, slow breathing.
    Sleep,
    /// The launch greeting: a cheerful sway.
    Wave,
}

/// The file type that picks the chew frames when `draky_file_type_munch` is on.
///
/// [`FileKind::Other`] is the engine default; the typed variants are produced
/// by the overlay's drop handler (a later sub-step) and exercised by the
/// engine's tests, so the binary build allows the ones it does not construct
/// yet.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileKind {
    /// A folder (sheet row 2).
    Folder,
    /// `.pdf` (row 3).
    Pdf,
    /// `.doc` / `.docx` (row 4).
    Doc,
    /// `.ppt` / `.pptx` (row 5).
    Ppt,
    /// Anything else: the generic row-2 chew loop.
    #[default]
    Other,
}

/// The spring targets one state asks for at a given moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Targets {
    /// Vertical scale target (horizontal follows via volume preservation).
    pub sy: f32,
    /// Rotation target, degrees.
    pub rot: f32,
    /// Horizontal offset target, px.
    pub dx: f32,
    /// Vertical offset target, px.
    pub dy: f32,
    /// Glow intensity target, 0..1.
    pub glow: f32,
}

// ── Timing constants (seconds) ──────────────────────────────────────────

/// Idle breathing period.
pub const IDLE_BREATH_PERIOD: f32 = 3.2;
/// Idle breathing amplitude on `sy`.
pub const IDLE_BREATH_AMP: f32 = 0.018;
/// Idle bob amplitude on `dy`, px.
pub const IDLE_BOB_AMP: f32 = 2.0;
/// One blink half (`[0,3]` then `[0,4]`), 70 ms each.
pub const BLINK_HALF: f32 = 0.070;
/// Shortest gap between blinks.
pub const BLINK_MIN_GAP: f32 = 2.5;
/// Longest gap between blinks.
pub const BLINK_MAX_GAP: f32 = 6.0;
/// Chance a blink is a double blink.
pub const BLINK_DOUBLE_CHANCE: f32 = 0.15;
/// Shortest gap between idle acts.
pub const ACT_MIN_GAP: f32 = 12.0;
/// Longest gap between idle acts.
pub const ACT_MAX_GAP: f32 = 25.0;
/// One idle "look" frame.
pub const ACT_LOOK_FRAME: f32 = 0.120;
/// Duration of an idle "look" act (three frames).
pub const ACT_LOOK_DURATION: f32 = ACT_LOOK_FRAME * 3.0;
/// Duration of an idle "stretch" act.
pub const ACT_STRETCH_DURATION: f32 = 0.400;
/// The stretch act's `sy` target.
pub const ACT_STRETCH_SY: f32 = 1.06;
/// Hover anticipation crouch duration.
pub const HOVER_CROUCH: f32 = 0.090;
/// Hover mouth-open frame rate.
pub const HOVER_OPEN_FRAME: f32 = 0.060;
/// Hover mouth-open sequence length (`[1,1]`..`[1,4]`).
pub const HOVER_OPEN_DURATION: f32 = HOVER_OPEN_FRAME * 4.0;
/// Hover loop frame rate (`[1,4..7]`).
pub const HOVER_LOOP_FRAME: f32 = 0.110;
/// Eating gulp squash duration.
pub const EATING_GULP: f32 = 0.100;
/// Eating chew frame rate.
pub const EATING_CHEW_FRAME: f32 = 0.095;
/// Eating chew pulse amplitude on `sy`.
pub const EATING_CHEW_AMP: f32 = 0.035;
/// Success burp frame boundaries (cumulative would be clearer, but these are
/// the end of each phase).
pub const SUCCESS_PUFF_END: f32 = 0.180;
pub const SUCCESS_PUFF2_END: f32 = 0.440;
pub const SUCCESS_KICK_END: f32 = 0.860;
/// Success happy phase length (two hops).
pub const SUCCESS_HAPPY_DURATION: f32 = 0.700;
/// Fail shake frequency and decay.
pub const FAIL_SHAKE_FREQ: f32 = 7.0;
pub const FAIL_SHAKE_DECAY: f32 = 5.0;
pub const FAIL_SHAKE_AMP: f32 = 9.0;
/// Fail droop `sy` and when it starts.
pub const FAIL_DROOP_SY: f32 = 0.95;
pub const FAIL_DROOP_START: f32 = 0.300;
/// Too-big strain window and tremble.
pub const TOOBIG_STRAIN_START: f32 = 0.600;
pub const TOOBIG_STRAIN_END: f32 = 0.900;
pub const TOOBIG_TREMBLE_AMP: f32 = 2.0;
pub const TOOBIG_TREMBLE_FREQ: f32 = 12.0;
/// Wave sway period and amplitude.
pub const WAVE_SWAY_PERIOD: f32 = 0.800;
pub const WAVE_SWAY_AMP: f32 = 5.0;
/// Sleep breathing period and amplitude.
pub const SLEEP_BREATH_PERIOD: f32 = 5.5;
pub const SLEEP_BREATH_AMP: f32 = 0.03;

// ── Frame schedules ─────────────────────────────────────────────────────

/// Hover: mouth opens `[1,1]`..`[1,4]` at 60 ms, then loops `[1,4..7]`.
pub fn hover_frame(t: f32) -> (u8, u8) {
    if t < HOVER_OPEN_DURATION {
        let col = 1 + (t / HOVER_OPEN_FRAME) as u8;
        (1, col.min(4))
    } else {
        let idx = ((t - HOVER_OPEN_DURATION) / HOVER_LOOP_FRAME) as u32 % 4;
        (1, 4 + idx as u8)
    }
}

/// Eating: chew frames at 95 ms. With `file_type_munch`, the first file's type
/// picks the row and the cols run 0-3 once then loop 4-6; otherwise the generic
/// row-2 loop over cols 4-6.
pub fn eating_frame(t: f32, file_kind: FileKind, file_type_munch: bool) -> (u8, u8) {
    let idx = (t / EATING_CHEW_FRAME) as u32;
    if file_type_munch {
        let row = match file_kind {
            FileKind::Folder => 2,
            FileKind::Pdf => 3,
            FileKind::Doc => 4,
            FileKind::Ppt => 5,
            FileKind::Other => 2,
        };
        let col = if file_kind == FileKind::Other {
            chew_loop_col(idx)
        } else {
            chew_typed_col(idx)
        };
        (row, col)
    } else {
        (2, chew_loop_col(idx))
    }
}

/// Typed chew: cols 0-3 once, then loop cols 4-6.
fn chew_typed_col(idx: u32) -> u8 {
    if idx < 4 {
        idx as u8
    } else {
        (4 + (idx - 4) % 3) as u8
    }
}

/// Generic chew: loop cols 4-6.
fn chew_loop_col(idx: u32) -> u8 {
    (4 + idx % 3) as u8
}

/// Success: the burp sequence, or just `[7,6]` with the burp off.
pub fn success_frame(t: f32, burp_on: bool) -> (u8, u8) {
    if !burp_on {
        return (7, 6);
    }
    if t < SUCCESS_PUFF_END {
        (7, 3)
    } else if t < SUCCESS_PUFF2_END {
        (7, 4)
    } else if t < SUCCESS_KICK_END {
        (7, 5)
    } else {
        (7, 6)
    }
}

/// Too-big: cols 0-3 at 150 ms, a strain hold, then `[6,4..6]`.
pub fn too_big_frame(t: f32) -> (u8, u8) {
    if t < TOOBIG_STRAIN_START {
        (6, (t / 0.150).min(3.0) as u8)
    } else if t < TOOBIG_STRAIN_END {
        (6, 3)
    } else {
        let idx = ((t - TOOBIG_STRAIN_END) / 0.100) as u32 % 3;
        (6, 4 + idx as u8)
    }
}

/// Wave: cycles `[0,5..7]`.
pub fn wave_frame(t: f32) -> (u8, u8) {
    let idx = (t / 0.140) as u32 % 3;
    (0, 5 + idx as u8)
}

/// Sleep: closed eyes, always `[0,4]`.
pub fn sleep_frame() -> (u8, u8) {
    (0, 4)
}

/// Fail: the neutral frame, always `[0,0]` (no mouth-open frames).
pub fn fail_frame() -> (u8, u8) {
    (0, 0)
}

/// Idle "look" act: cycles `[0,5..7]`.
pub fn idle_look_frame(t: f32) -> (u8, u8) {
    let idx = (t / ACT_LOOK_FRAME) as u32 % 3;
    (0, 5 + idx as u8)
}

/// One blink half: `[0,3]` then `[0,4]`, 70 ms each.
pub fn blink_frame(elapsed: f32) -> (u8, u8) {
    if ((elapsed / BLINK_HALF) as u32).is_multiple_of(2) {
        (0, 3)
    } else {
        (0, 4)
    }
}

// ── Target curves ───────────────────────────────────────────────────────

/// Idle: breathing `sy` and a quarter-phase-lagged `dy` bob.
pub fn idle_targets(t: f32) -> Targets {
    let phase = 2.0 * PI * t / IDLE_BREATH_PERIOD;
    Targets {
        sy: 1.0 + IDLE_BREATH_AMP * phase.sin(),
        rot: 0.0,
        dx: 0.0,
        dy: IDLE_BOB_AMP * (phase - PI / 2.0).sin(),
        glow: 0.0,
    }
}

/// Hover: a 90 ms crouch, then a stretch; leans 3 deg toward the file.
pub fn hover_targets(t: f32) -> Targets {
    let sy = if t < HOVER_CROUCH { 0.92 } else { 1.07 };
    Targets {
        sy,
        rot: 3.0,
        dx: 0.0,
        dy: 0.0,
        glow: 0.0,
    }
}

/// Eating: a quick gulp squash, then a chew pulse synced to the frames. The
/// accent glow runs while she eats (the parity checklist's `processing` tint).
pub fn eating_targets(t: f32) -> Targets {
    let sy = if t < EATING_GULP {
        0.86
    } else {
        1.0 + EATING_CHEW_AMP * (2.0 * PI * (t - EATING_GULP) / (EATING_CHEW_FRAME * 2.0)).sin()
    };
    Targets {
        sy,
        rot: 0.0,
        dx: 0.0,
        dy: 0.0,
        glow: 0.5,
    }
}

/// Success: the burp phases, or a single hop with the burp off.
pub fn success_targets(t: f32, burp_on: bool) -> Targets {
    if !burp_on {
        let dy = hop(t, SUCCESS_HAPPY_DURATION, 14.0);
        return Targets {
            sy: 1.0,
            rot: 0.0,
            dx: 0.0,
            dy,
            glow: 0.5,
        };
    }
    if t < SUCCESS_PUFF_END {
        Targets {
            sy: 1.08,
            rot: 0.0,
            dx: 0.0,
            dy: 0.0,
            glow: 0.5,
        }
    } else if t < SUCCESS_PUFF2_END {
        Targets {
            sy: 1.0,
            rot: 0.0,
            dx: 0.0,
            dy: 0.0,
            glow: 0.5,
        }
    } else if t < SUCCESS_KICK_END {
        Targets {
            sy: 1.0,
            rot: -4.0,
            dx: -5.0,
            dy: 0.0,
            glow: 0.5,
        }
    } else {
        let t_local = t - SUCCESS_KICK_END;
        Targets {
            sy: 1.0 - landing_squash(t_local),
            rot: 0.0,
            dx: 0.0,
            dy: two_hops(t_local),
            glow: 0.5,
        }
    }
}

/// Fail: a decaying horizontal shake, then a droop; red glow.
pub fn fail_targets(t: f32) -> Targets {
    let dx = FAIL_SHAKE_AMP * (-FAIL_SHAKE_DECAY * t).exp() * (2.0 * PI * FAIL_SHAKE_FREQ * t).sin();
    let sy = if t > FAIL_DROOP_START { FAIL_DROOP_SY } else { 1.0 };
    Targets {
        sy,
        rot: 0.0,
        dx,
        dy: 0.0,
        glow: 1.0,
    }
}

/// Too-big: a strain tremble in the middle window; red glow.
pub fn too_big_targets(t: f32) -> Targets {
    let dx = if (TOOBIG_STRAIN_START..TOOBIG_STRAIN_END).contains(&t) {
        TOOBIG_TREMBLE_AMP * (2.0 * PI * TOOBIG_TREMBLE_FREQ * t).sin()
    } else {
        0.0
    };
    Targets {
        sy: 1.0,
        rot: 0.0,
        dx,
        dy: 0.0,
        glow: 1.0,
    }
}

/// Wave: a cheerful sway of +/-5 deg.
pub fn wave_targets(t: f32) -> Targets {
    Targets {
        sy: 1.0,
        rot: WAVE_SWAY_AMP * (2.0 * PI * t / WAVE_SWAY_PERIOD).sin(),
        dx: 0.0,
        dy: 0.0,
        glow: 0.5,
    }
}

/// Sleep: slow breathing, amplitude 0.03.
pub fn sleep_targets(t: f32) -> Targets {
    Targets {
        sy: 1.0 + SLEEP_BREATH_AMP * (2.0 * PI * t / SLEEP_BREATH_PERIOD).sin(),
        rot: 0.0,
        dx: 0.0,
        dy: 0.0,
        glow: 0.0,
    }
}

/// A single hop: rises to `-height` at the midpoint, back to 0.
fn hop(t: f32, duration: f32, height: f32) -> f32 {
    if t <= 0.0 || t >= duration {
        0.0
    } else {
        -height * (PI * t / duration).sin()
    }
}

/// Two decaying hops: the first peaks at -14 px, the second at -5 px.
fn two_hops(t: f32) -> f32 {
    let half = SUCCESS_HAPPY_DURATION / 2.0;
    if t < half {
        hop(t, half, 14.0)
    } else if t < SUCCESS_HAPPY_DURATION {
        hop(t - half, half, 5.0)
    } else {
        0.0
    }
}

/// A small `sy` dip right after each hop lands (the "squash on landing").
fn landing_squash(t: f32) -> f32 {
    let half = SUCCESS_HAPPY_DURATION / 2.0;
    let nearest = (t - half).abs().min((t - SUCCESS_HAPPY_DURATION).abs());
    if nearest < 0.08 {
        0.06 * (1.0 - nearest / 0.08)
    } else {
        0.0
    }
}

// ── State metadata ──────────────────────────────────────────────────────

/// How long a time-boxed state runs before returning to idle, if it is
/// time-boxed at all. `None` means the state is driven externally (idle, hover,
/// eating, sleep).
pub fn state_duration(state: State, burp_on: bool) -> Option<f32> {
    match state {
        State::Wave => Some(1.6),
        State::Success => Some(if burp_on {
            SUCCESS_KICK_END + SUCCESS_HAPPY_DURATION
        } else {
            SUCCESS_HAPPY_DURATION
        }),
        State::Fail => Some(1.5),
        State::TooBig => Some(TOOBIG_STRAIN_END + 0.300),
        State::Idle | State::Hover | State::Eating | State::Sleep => None,
    }
}

/// The static key frame shown for `state` when `reduce_motion` is on.
pub fn static_frame(state: State) -> (u8, u8) {
    match state {
        State::Idle => (0, 0),
        State::Hover => (1, 4),
        State::Eating => (2, 4),
        State::Success => (7, 6),
        State::Fail => (0, 0),
        State::TooBig => (6, 0),
        State::Sleep => (0, 4),
        State::Wave => (0, 5),
    }
}

/// The static glow intensity for `state` under `reduce_motion`.
pub fn static_glow(state: State) -> f32 {
    match state {
        State::Eating | State::Success | State::Wave => 0.5,
        State::Fail | State::TooBig => 1.0,
        State::Idle | State::Hover | State::Sleep => 0.0,
    }
}
