//! Unit tests for the Lottie player, with a tiny Lottie generated in the test.
//!
//! The animation is a 60x60, 30 fps, 60-frame clip: a 24x24 red square at 50%
//! fill opacity sliding from x=20 to x=40, plus two markers ("start" at frame
//! 10, "end" at frame 40). It is small enough to render in microseconds and
//! exercises markers, duration, straight alpha, transparency and the broken
//! input paths.

use super::dotlottie::DotLottiePlayer;
use super::testdata::TEST_LOTTIE;
use super::{DrakyPlayer, LottieError, MAX_FILE_BYTES};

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
fn load_exposes_markers_and_duration() {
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

    // 60 frames at 30 fps = 2 s.
    assert!((player.duration() - 2.0).abs() < 0.01, "duration");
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
fn markers_and_duration_are_empty_before_load() {
    let player = DotLottiePlayer::new();
    assert!(player.markers().is_empty());
    assert_eq!(player.duration(), 0.0);
}