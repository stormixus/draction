//! The flicker check — `DRACTION_SNAPSHOT_ONLY=flicker`.
//!
//! The blink this catches: iced's image cache is per window and a
//! `Handle::from_bytes` image is decoded on a worker, so the first frame drawn
//! after a pose change is empty until the upload lands. This stage walks all
//! 64 frames in a dedicated window (not the first window opened), screenshots
//! the first frame drawn after each pose change, and fails (exit 1, naming the
//! frame) when the screenshot holds less than 60% of the opaque pixels the
//! sprite frame should have. With straight-alpha `from_rgba` handles the frame
//! is loaded synchronously, so every capture passes.

use iced::window::Screenshot;

use crate::app::{App, Message};
use crate::overlay::sprite;

/// The flicker window's logical size.
pub const WINDOW: f32 = 300.0;
/// The sprite's logical size inside the window.
pub const SPRITE: f32 = 240.0;
/// How long after a pose change before the capture: one redraw at 60 fps, so
/// the screenshot is the first frame drawn after the change.
pub const SETTLE: std::time::Duration = std::time::Duration::from_millis(20);
/// A capture passes when it holds at least this fraction of the expected
/// opaque pixels.
pub const OPAQUE_FRACTION: f32 = 0.6;

/// The flicker run's state.
pub struct Run {
    /// The dedicated window.
    pub window: Option<iced::window::Id>,
    /// The frame the window currently draws.
    pub frame: usize,
}

/// Open the flicker window and start at frame 0.
pub fn start(state: &mut App) -> iced::Task<Message> {
    let (id, opened) = iced::window::open(iced::window::Settings {
        size: iced::Size::new(WINDOW, WINDOW),
        ..iced::window::Settings::default()
    });
    if let Some(run) = state.snapshot.as_mut() {
        run.flicker = Some(Run {
            window: Some(id),
            frame: 0,
        });
    }
    opened.map(|_| Message::SnapshotFlickerOpened)
}

/// The flicker window's content: the current frame, centred.
pub fn view(state: &App) -> crate::widgets::El<'_> {
    let frame = state
        .snapshot
        .as_ref()
        .and_then(|run| run.flicker.as_ref())
        .map(|run| run.frame)
        .unwrap_or(0);
    let row = (frame / 8) as u8;
    let col = (frame % 8) as u8;
    iced::widget::image(sprite::handle(row, col))
        .width(SPRITE)
        .height(SPRITE)
        .content_fit(iced::ContentFit::Fill)
        .into()
}

/// The window finished opening: capture frame 0.
pub fn opened(_state: &mut App) -> iced::Task<Message> {
    settle()
}

/// A capture arrived: check it, then advance to the next frame.
pub fn shot(state: &mut App, screenshot: &Screenshot) -> iced::Task<Message> {
    let Some(run) = state.snapshot.as_ref().and_then(|run| run.flicker.as_ref()) else {
        return iced::Task::none();
    };
    let frame = run.frame;
    let opaque = count_opaque(screenshot);
    let expected = expected_opaque(frame, screenshot);
    if (opaque as f32) < OPAQUE_FRACTION * expected as f32 {
        eprintln!(
            "flicker: frame r{}_c{} drew {} opaque pixels, expected >= {} — the frame was not loaded",
            frame / 8,
            frame % 8,
            opaque,
            (OPAQUE_FRACTION * expected as f32) as usize
        );
        std::process::exit(1);
    }
    let Some(run) = state.snapshot.as_mut().and_then(|run| run.flicker.as_mut()) else {
        return iced::Task::none();
    };
    run.frame += 1;
    if run.frame >= 64 {
        println!("flicker: all 64 frames drew in full");
        std::process::exit(0);
    }
    // Advancing the frame rebuilds the view and redraws the window; capture the
    // first frame drawn after that change.
    settle()
}

/// Wait [`SETTLE`] then capture the flicker window.
pub fn settle() -> iced::Task<Message> {
    iced::Task::perform(
        async move {
            tokio::time::sleep(SETTLE).await;
        },
        |_| Message::SnapshotFlickerCapture,
    )
}

/// The opaque (alpha > 0) pixel count of a screenshot.
fn count_opaque(screenshot: &Screenshot) -> usize {
    screenshot
        .rgba
        .chunks(4)
        .filter(|pixel| pixel[3] > 0)
        .count()
}

/// The opaque pixel count the frame should show, scaled to the screenshot.
fn expected_opaque(frame: usize, screenshot: &Screenshot) -> usize {
    let row = (frame / 8) as u8;
    let col = (frame % 8) as u8;
    let bytes = sprite::frame(row, col).unwrap_or(&[]);
    let (_, _, pixels) = match sprite::decode_rgba(bytes) {
        Some(decoded) => decoded,
        None => return 0,
    };
    let native = pixels.chunks(4).filter(|p| p[3] > 0).count();
    // The sprite is drawn at `SPRITE` logical px; the screenshot is in physical
    // px, so the scale is the screenshot width over the window's logical size.
    let scale = screenshot.size.width as f32 / WINDOW;
    let drawn = SPRITE * scale;
    (native as f32 * (drawn / 512.0) * (drawn / 512.0)) as usize
}