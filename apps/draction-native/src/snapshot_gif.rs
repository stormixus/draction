//! The snapshot GIF stage: the dedicated window that records one animation
//! state at a time, the frame capture and resize, and the GIF encoding.

use std::path::Path;
use std::time::Duration;

use iced::window::Screenshot;

use crate::app::{App, Message};
use crate::overlay::poses;
use crate::overlay::view;

/// The GIF stage: frames per second and seconds per state, per the task
/// (2.5 s per state at 30 fps).
pub(super) const ANIM_FPS: u32 = 30;
pub(super) const ANIM_SECONDS: f32 = 2.5;
/// The GIF window's size in logical pixels.
pub(super) const ANIM_SIZE: f32 = 300.0;
/// How long the GIF window gets after a pose is set before its capture: the
/// snapshot tick redraws at 30 fps, so one tick plus a margin.
pub(super) const ANIM_SETTLE: Duration = Duration::from_millis(60);
/// The mid-grey background the GIF frames are reviewed on.
pub(super) const ANIM_BACKGROUND: iced::Color = iced::Color::from_rgb(0.5, 0.5, 0.5);

/// The frames per GIF state: [`ANIM_SECONDS`] at [`ANIM_FPS`].
pub(super) const ANIM_FRAMES: usize = (ANIM_SECONDS * ANIM_FPS as f32) as usize;

/// The GIF window's content: the overlay's own layers for the current pose on
/// a mid-grey background, so the motion can be reviewed frame by frame.
pub fn anim_view(state: &App) -> iced::Element<'static, Message> {
    let Some(run) = state.snapshot.as_ref() else {
        return iced::widget::Space::new()
            .width(ANIM_SIZE)
            .height(ANIM_SIZE)
            .into();
    };
    let Some(pose) = run.anim_pose.as_ref() else {
        return iced::widget::Space::new()
            .width(ANIM_SIZE)
            .height(ANIM_SIZE)
            .into();
    };
    let anim_state = poses::STATES[run.anim_state.min(poses::STATES.len() - 1)];
    let tokens = state.tokens();
    let glow = (pose.glow >= 0.01).then_some(match anim_state {
        poses::State::Fail | poses::State::TooBig => tokens.palette.danger,
        _ => tokens.accent,
    });
    let t = run.anim_frame as f32 / ANIM_FPS as f32;
    let sleep_phase =
        (anim_state == poses::State::Sleep).then_some((t % 2.4) / 2.4);

    iced::widget::container(view::anim_cell(pose, glow, sleep_phase, ANIM_SIZE))
        .width(ANIM_SIZE)
        .height(ANIM_SIZE)
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Background::Color(ANIM_BACKGROUND)),
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// Snapshot mode: a GIF finished encoding. Advance to the next state, or exit
/// once the last one is written.
pub fn gif_encoded(state: &mut App, result: Result<(), String>) -> iced::Task<Message> {
    let Some(run) = state.snapshot.as_mut() else {
        return iced::Task::none();
    };
    if let Err(error) = result {
        tracing::error!(%error, "snapshot gif encode failed");
        std::process::exit(1);
    }
    run.anim_state += 1;
    run.anim_frame = 0;
    if run.anim_state >= poses::STATES.len() {
        tracing::info!("snapshot mode complete");
        std::process::exit(0);
    }
    run.anim_pose = Some(poses::pose_at(poses::STATES[run.anim_state], 0.0));
    crate::snapshot::settle_with(ANIM_SETTLE)
}

/// The GIF window's capture at the display scale, resized to the GIF's
/// [`ANIM_SIZE`] box so the frames are 300x300 regardless of the scale factor.
pub(super) fn resize_frame(screenshot: &Screenshot) -> Vec<u8> {
    use image::imageops::FilterType;
    let image = match image::RgbaImage::from_raw(
        screenshot.size.width,
        screenshot.size.height,
        screenshot.rgba.to_vec(),
    ) {
        Some(image) => image,
        None => return screenshot.rgba.to_vec(),
    };
    let resized = image::imageops::resize(
        &image,
        ANIM_SIZE as u32,
        ANIM_SIZE as u32,
        FilterType::Triangle,
    );
    resized.into_raw()
}

/// Encode a GIF on a blocking thread so the UI thread stays free, delivering
/// the result as [`Message::SnapshotGifEncoded`].
pub(super) fn encode_gif_task(dir: std::path::PathBuf, name: String, frames: Vec<u8>) -> iced::Task<Message> {
    iced::Task::perform(
        async move {
            let result =
                tokio::task::spawn_blocking(move || encode_gif(&dir, &name, &frames)).await;
            match result {
                Ok(inner) => inner,
                Err(error) => Err(error.to_string()),
            }
        },
        Message::SnapshotGifEncoded,
    )
}

/// Encode the collected RGBA frames as a looping GIF at [`ANIM_FPS`].
fn encode_gif(dir: &Path, name: &str, frames: &[u8]) -> Result<(), String> {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame};

    let file = std::fs::File::create(dir.join(name)).map_err(|e| e.to_string())?;
    let mut encoder = GifEncoder::new(file);
    encoder
        .set_repeat(Repeat::Infinite)
        .map_err(|e| e.to_string())?;
    let delay = Delay::from_numer_denom_ms(1000 / ANIM_FPS, 1);
    let stride = (ANIM_SIZE as u32 * ANIM_SIZE as u32 * 4) as usize;
    for chunk in frames.chunks(stride) {
        let image = image::RgbaImage::from_raw(ANIM_SIZE as u32, ANIM_SIZE as u32, chunk.to_vec())
            .ok_or_else(|| "a GIF frame has the wrong size".to_string())?;
        encoder
            .encode_frame(Frame::from_parts(image, 0, 0, delay))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}