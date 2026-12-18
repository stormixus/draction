//! Unit tests for the Lottie player, with a tiny Lottie generated in the test.
//!
//! The animation is a 60x60, 30 fps, 60-frame clip: a 24x24 red square at 50%
//! fill opacity sliding from x=20 to x=40, plus two markers ("start" at frame
//! 10, "end" at frame 40). It is small enough to render in microseconds and
//! exercises markers, duration, straight alpha, transparency and the broken
//! input paths.

use super::anim::ClipPlayer;
use super::anim::{IDLE, SLEEP, WAKE};
use super::dotlottie::DotLottiePlayer;
use super::testdata::TEST_LOTTIE;
use super::{
    BUILTIN_LOTTIE, DrakyPlayer, LottieError, LottieRejection, LottieSource, MAX_FILE_BYTES,
    load_and_validate, resolve_lottie_bytes,
};
use crate::overlay::anim::State;

/// A loaded player rendering at `size`, for the render tests.
fn loaded(size: u32) -> (DotLottiePlayer, u32) {
    let mut player = DotLottiePlayer::new();
    player.load(TEST_LOTTIE.as_bytes()).expect("load");
    (player, size)
}

/// The RGBA byte at (`x`, `y`) of a rendered buffer.
fn pixel(buffer: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * width + x) * 4) as usize;
    [
        buffer[offset],
        buffer[offset + 1],
        buffer[offset + 2],
        buffer[offset + 3],
    ]
}

#[test]
fn load_exposes_markers_and_frame_rate() {
    let mut player = DotLottiePlayer::new();
    player.load(TEST_LOTTIE.as_bytes()).expect("load");

    let markers = player.markers();
    assert_eq!(markers.len(), 2, "the test Lottie has two markers");
    assert_eq!(markers[0].name, "start");
    assert_eq!(markers[0].start, 10.0);
    assert_eq!(markers[0].end, 20.0);
    assert_eq!(markers[1].name, "end");
    assert_eq!(markers[1].start, 40.0);
    assert_eq!(markers[1].end, 50.0);

    // 60 frames over 2 s = 30 fps.
    assert!((player.frame_rate() - 30.0).abs() < 0.5, "frame rate");
}

#[test]
fn render_has_content_and_transparent_corners() {
    let (mut player, size) = loaded(60);
    let buffer = player.render(0.0, size, size).expect("render");
    assert_eq!(buffer.len(), (size * size * 4) as usize);

    // The square covers the middle; the corners must stay transparent.
    let center = pixel(buffer, size, size / 2, size / 2);
    assert!(center[3] > 0, "the centre pixel is opaque, got {center:?}");
    let corner = pixel(buffer, size, 0, 0);
    assert_eq!(corner[3], 0, "the corner is transparent, got {corner:?}");
}

#[test]
fn alpha_is_straight_not_premultiplied() {
    let (mut player, size) = loaded(60);
    let buffer = player.render(0.0, size, size).expect("render");
    let center = pixel(buffer, size, size / 2, size / 2);

    // The fill is RGB(229.5, 25.5, 25.5) at 50% opacity. Straight alpha keeps
    // the full colour (R ~ 229); premultiplied would scale it to ~115.
    assert!(
        center[3] > 100 && center[3] < 160,
        "alpha near 127, got {}",
        center[3]
    );
    assert!(
        center[0] > 180,
        "red is straight (not premultiplied), got R={}",
        center[0]
    );
    assert!(center[0] > center[3], "R exceeds A for straight alpha");
}

#[test]
fn different_times_render_different_frames() {
    let (mut player, size) = loaded(60);
    let early = player.render(0.0, size, size).expect("render").to_vec();
    let late = player.render(1.0, size, size).expect("render").to_vec();
    assert_ne!(early, late, "the square moved between the two times");
}

#[test]
fn rendering_the_same_time_twice_is_stable() {
    let (mut player, size) = loaded(60);
    let first = player.render(0.5, size, size).expect("render").to_vec();
    let second = player.render(0.5, size, size).expect("render").to_vec();
    assert_eq!(first, second, "the same time renders the same frame");
}

#[test]
fn size_change_redraws_at_the_new_size() {
    let (mut player, _) = loaded(60);
    let small = player.render(0.0, 30, 30).expect("render").to_vec();
    assert_eq!(small.len(), (30 * 30 * 4) as usize);
    let large = player.render(0.0, 120, 120).expect("render").to_vec();
    assert_eq!(large.len(), (120 * 120 * 4) as usize);
    // Both hold content: the large render is the same scene upscaled.
    assert!(large.chunks(4).any(|p| p[3] > 0));
    assert!(small.chunks(4).any(|p| p[3] > 0));
}

#[test]
fn broken_inputs_return_errors_without_panicking() {
    let mut player = DotLottiePlayer::new();
    for (label, bytes) in [
        ("empty", &b""[..]),
        ("garbage", b"not json at all"),
        (
            "truncated",
            r#"{"v":"5.7.4","fr":30,"ip":0,"op":60,"w":60,"h":60,"layers":["#.as_bytes(),
        ),
        ("nul byte", b"{\"a\":\"b\0c\"}"),
    ] {
        let result = player.load(bytes);
        assert!(result.is_err(), "{label} must fail to load");
    }
    // The player is still usable after the failures.
    player.load(TEST_LOTTIE.as_bytes()).expect("load after failures");
    assert!(player.render(0.0, 60, 60).is_ok());
}

#[test]
fn huge_files_are_rejected_before_parsing() {
    let mut player = DotLottiePlayer::new();
    let huge = vec![b' '; MAX_FILE_BYTES + 1];
    assert_eq!(
        player.load(&huge),
        Err(LottieError::TooLarge {
            size: MAX_FILE_BYTES + 1,
            limit: MAX_FILE_BYTES,
        })
    );
}

#[test]
fn render_before_load_and_bad_sizes_error() {
    let mut player = DotLottiePlayer::new();
    assert_eq!(player.render(0.0, 60, 60), Err(LottieError::NotLoaded));
    player.load(TEST_LOTTIE.as_bytes()).expect("load");
    assert_eq!(
        player.render(0.0, 0, 60),
        Err(LottieError::InvalidSize { width: 0, height: 60 })
    );
    assert_eq!(
        player.render(0.0, 60, 0),
        Err(LottieError::InvalidSize {
            width: 60,
            height: 0
        })
    );
}

#[test]
fn markers_and_frame_rate_are_empty_before_load() {
    let player = DotLottiePlayer::new();
    assert!(player.markers().is_empty());
    assert_eq!(player.frame_rate(), 0.0);
}

/// Render a few state frames to PNGs for a visual check. Gated behind
/// `DRAKY_PREVIEW_DIR` so it does not run in the normal test suite.
#[test]
fn preview_draky_frames_to_png() {
    let Ok(dir) = std::env::var("DRAKY_PREVIEW_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("preview dir");
    const BYTES: &[u8] = include_bytes!("../../../assets/draky-lottie/draky.json");
    let mut player = DotLottiePlayer::new();
    player.load(BYTES).expect("load");
    let fps = player.frame_rate();

    // (name, time in seconds) covering the states.
    let frames = [
        ("idle", 1.0f32),
        ("hover", 192.0 / fps + 0.5),
        ("open_mouth", 288.0 / fps + 0.4),
        ("eat", 336.0 / fps + 0.3),
        ("burp", 456.0 / fps + 0.6),
        ("fail", 564.0 / fps + 0.5),
        ("sleep", 654.0 / fps + 1.0),
        ("wake", 984.0 / fps + 0.8),
    ];
    for (name, time) in frames {
        let buffer = player.render(time, 512, 512).expect("render");
        let path = format!("{dir}/{name}.png");
        let file = std::fs::File::create(&path).expect("create png");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 512, 512);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("header");
        writer.write_image_data(buffer).expect("write");
    }
    println!("wrote {} preview frames to {dir}", frames.len());
}

/// The built-in placeholder Draky (step 8-3, variations in 9-1) must load,
/// expose the eight required markers plus the three idle-variation markers and
/// render content. This pins the generated asset to the runtime.
#[test]
fn builtin_placeholder_draky_loads_and_renders() {
    const BYTES: &[u8] = include_bytes!("../../../assets/draky-lottie/draky.json");
    let mut player = DotLottiePlayer::new();
    player.load(BYTES).expect("the placeholder Draky Lottie loads");

    let mut names: Vec<&str> = player.markers().iter().map(|m| m.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "burp_success",
            "eat",
            "fail_shake",
            "hover",
            "idle",
            "idle_blink",
            "idle_look",
            "idle_tail",
            "open_mouth",
            "sleep",
            "wake",
        ],
        "the eight required markers and the three idle variations must be present"
    );

    // 60 fps.
    assert!(
        (player.frame_rate() - 60.0).abs() < 0.5,
        "frame rate {}, got {}",
        60.0,
        player.frame_rate()
    );

    // A frame in the middle of idle renders the dragon (opaque body pixels).
    let buffer = player.render(1.0, 256, 256).expect("render");
    assert_eq!(buffer.len(), (256 * 256 * 4) as usize);
    let opaque = buffer.chunks(4).filter(|p| p[3] > 128).count();
    assert!(opaque > 5000, "the dragon should cover many pixels, got {opaque}");
}

/// The ClipPlayer drives every state without panicking and renders a frame;
/// under `reduce_motion` it renders a still frame per state and never loops.
#[test]
fn clip_player_drives_states_and_reduce_motion() {
    const BYTES: &[u8] = include_bytes!("../../../assets/draky-lottie/draky.json");
    let make = || {
        let mut p = DotLottiePlayer::new();
        p.load(BYTES).expect("load");
        p
    };
    let mut cp = ClipPlayer::new(make(), false, 1234);
    for state in [
        State::Idle,
        State::Hover,
        State::Eating,
        State::Success,
        State::Fail,
        State::TooBig,
        State::Sleep,
        State::Wave,
    ] {
        cp.set_state(state);
        for _ in 0..30 {
            cp.tick(1.0 / 60.0);
        }
        assert!(cp.render(64, 64).is_ok(), "state {state:?} renders");
    }

    let mut rm = ClipPlayer::new(make(), true, 1234);
    rm.set_state(State::Sleep);
    let sleep = rm.render(64, 64).expect("render").to_vec();
    rm.tick(0.5);
    let sleep_again = rm.render(64, 64).expect("render").to_vec();
    assert_eq!(sleep, sleep_again, "reduce_motion does not loop");
    rm.set_state(State::Idle);
    let idle = rm.render(64, 64).expect("render").to_vec();
    assert_ne!(sleep, idle, "reduce_motion still differs per state");
}

/// Leaving sleep plays the wake one-shot before resting in idle (step 8-3c;
/// the audit in 9-8d found the mapping missing): the user must see Draky wake
/// up, not a sleep-to-idle crossfade.
#[test]
fn leaving_sleep_plays_the_wake_clip() {
    const BYTES: &[u8] = include_bytes!("../../../assets/draky-lottie/draky.json");
    let mut player = DotLottiePlayer::new();
    player.load(BYTES).expect("load");
    let mut cp = ClipPlayer::new(player, false, 1234);

    // The calm sleep transition waits for the idle loop (192 frames at
    // 60 fps = 3.2 s) to close; 210 ticks pass it.
    cp.set_state(State::Sleep);
    for _ in 0..210 {
        cp.tick(1.0 / 60.0);
    }
    assert_eq!(cp.current_clip(), SLEEP, "the sleep loop is running");

    // Leaving sleep targets the wake one-shot, not the idle loop directly.
    cp.set_state(State::Idle);
    assert_eq!(cp.current_clip(), WAKE, "leaving sleep plays wake");

    // The wake one-shot (96 frames at 60 fps = 1.6 s) finishes, then the
    // player rests in the idle loop. 2.0 s covers it with margin; the idle
    // variation timers (>= 2.5 s) cannot fire inside that window.
    for _ in 0..120 {
        cp.tick(1.0 / 60.0);
    }
    assert_eq!(cp.current_clip(), IDLE, "wake finishes into idle");
}

/// The three idle-variation clips each render the dragon at their mid-frame
/// (the flicker check walks the eight states, not the variations).
#[test]
fn idle_variation_clips_render_content() {
    const BYTES: &[u8] = include_bytes!("../../../assets/draky-lottie/draky.json");
    let mut player = DotLottiePlayer::new();
    player.load(BYTES).expect("load");
    let fps = player.frame_rate();
    for name in ["idle_blink", "idle_look", "idle_tail"] {
        let marker = player
            .markers()
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("the {name} marker"));
        let mid = (marker.start + marker.end) / 2.0 / fps;
        let buffer = player.render(mid, 256, 256).expect("render");
        let opaque = buffer.chunks(4).filter(|p| p[3] > 128).count();
        assert!(
            opaque > 5000,
            "{name} should render the dragon, got {opaque} opaque pixels"
        );
    }
}

/// A ClipPlayer over the built-in Draky, for the 9-1 behaviour tests.
fn make_draky(reduce: bool, seed: u64) -> ClipPlayer {
    const BYTES: &[u8] = include_bytes!("../../../assets/draky-lottie/draky.json");
    let mut player = DotLottiePlayer::new();
    player.load(BYTES).expect("load");
    ClipPlayer::new(player, reduce, seed)
}

/// A one-shot that just finished must crossfade from its LAST pose, not a
/// wrapped one: the frozen progress is clamped to the clip's end. The old
/// `fract` froze the one-shot's start (progress ~0), a visible pose jump on
/// every reaction. The burp one-shot is clip index 4.
#[test]
fn a_finished_one_shot_crossfades_from_its_end_pose() {
    let mut cp = make_draky(false, 1234);
    cp.set_state(State::Success); // the burp one-shot, then idle
    // Step finely until the burp has finished and the crossfade back to idle
    // has started (its frozen clip is the burp, index 4).
    let mut frozen = None;
    for _ in 0..2000 {
        cp.tick(1.0 / 240.0);
        if let Some((from_clip, from_progress)) = cp.blend_debug()
            && from_clip == 4
        {
            frozen = Some(from_progress);
            break;
        }
    }
    let from = frozen.expect("the burp one-shot should finish and crossfade");
    assert!(
        from >= 0.99,
        "the frozen frame should be the one-shot's end pose (1.0), got {from}"
    );
}

/// The hover anticipation: a crouch-and-rebound transform that starts at rest,
/// bottoms out near 0.92 within the crouch window, and settles back to 1.0.
#[test]
fn hover_anticipation_crouches_then_settles() {
    let mut cp = make_draky(false, 1234);
    // Outside hover there is no transform.
    assert_eq!(cp.transform(), (1.0, 1.0));
    cp.set_state(State::Hover);
    // At hover entry the anticipation starts from rest.
    let (_, sy) = cp.transform();
    assert!((sy - 1.0).abs() < 1e-3, "hover starts at rest, got sy={sy}");
    // ~83 ms in: inside the 90 ms crouch window, near the 0.92 bottom.
    for _ in 0..5 {
        cp.tick(1.0 / 60.0);
    }
    let (_, sy) = cp.transform();
    assert!(sy < 0.95, "the crouch should be near 0.92, got sy={sy}");
    // Past the 300 ms settle window: back to rest, volume preserved.
    for _ in 0..20 {
        cp.tick(1.0 / 60.0);
    }
    let (sx, sy) = cp.transform();
    assert!((sy - 1.0).abs() < 1e-3, "the anticipation should settle, got sy={sy}");
    assert!((sx - 1.0).abs() < 1e-3, "sx should settle too, got sx={sx}");
}

/// `reduce_motion` has no timers: ticking never animates, no idle variation is
/// ever scheduled, and the still frame is stable over a long run.
#[test]
fn reduce_motion_has_no_timers_and_a_still_frame() {
    let mut cp = make_draky(true, 1234);
    cp.set_state(State::Idle);
    let first = cp.render(64, 64).expect("render").to_vec();
    // 10 s at 60 fps — long past any blink gap.
    for _ in 0..600 {
        cp.tick(1.0 / 60.0);
    }
    let later = cp.render(64, 64).expect("render").to_vec();
    assert_eq!(first, later, "reduce_motion must not animate");
    assert_eq!(cp.variation_active(), None, "no variation under reduce_motion");
}

/// The idle variations fire from the timers (an injected clock via `tick`) and
/// the player returns to the idle loop afterwards, rendering throughout.
#[test]
fn idle_variations_fire_and_return_to_idle() {
    let mut cp = make_draky(false, 1234);
    // The blink gap is 2.5-6 s; within 10 s a variation must fire.
    let mut fired = false;
    for _ in 0..600 {
        cp.tick(1.0 / 60.0);
        if cp.variation_active().is_some() {
            fired = true;
            break;
        }
    }
    assert!(fired, "no idle variation fired in 10 s");
    // Play the variation out and past its crossfade; the player must keep
    // rendering and return to the idle loop without panicking.
    for _ in 0..180 {
        cp.tick(1.0 / 60.0);
        assert!(cp.render(64, 64).is_ok(), "renders through the variation");
    }
    assert_eq!(cp.state(), State::Idle, "still idle after the variation");
}

/// `load_and_validate` rejects bytes that do not load and a Lottie that lacks a
/// required marker; the built-in placeholder passes.
#[test]
fn load_and_validate_rejects_bad_lottie() {
    let mut player = DotLottiePlayer::new();
    assert!(matches!(
        load_and_validate(&mut player, b"not json"),
        Err(LottieRejection::Invalid(_))
    ));
    // The test Lottie loads but lacks the eight Draky markers.
    assert!(matches!(
        load_and_validate(&mut player, TEST_LOTTIE.as_bytes()),
        Err(LottieRejection::MissingMarker(_))
    ));
    const BYTES: &[u8] = include_bytes!("../../../assets/draky-lottie/draky.json");
    assert!(load_and_validate(&mut player, BYTES).is_ok());
}

/// An override file in the base dir wins over the built-in Lottie.
#[test]
fn resolve_lottie_bytes_prefers_override() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let (bytes, source) = resolve_lottie_bytes(dir.path());
    assert_eq!(source, LottieSource::Builtin);
    assert_eq!(bytes, BUILTIN_LOTTIE);
    std::fs::write(dir.path().join("draky.json"), b"override").expect("write");
    let (bytes, source) = resolve_lottie_bytes(dir.path());
    assert_eq!(source, LottieSource::OverrideJson);
    assert_eq!(bytes, b"override");
}