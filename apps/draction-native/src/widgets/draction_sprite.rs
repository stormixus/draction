//! Renders a Draky [`Pose`] as sprite frames.
//!
//! The 64 frame PNGs are embedded by [`crate::overlay::sprite`]; this module
//! turns their bytes into iced image handles **once** (a `LazyLock` table, so
//! each frame is decoded a single time and cached by the renderer) and composes
//! the pose: the current frame crossfaded over the previous one, scaled by
//! `sx`/`sy`, rotated, and offset by `dx`/`dy`.
//!
//! The settings panes (Draky, About) use this for their hero preview; the
//! overlay window will use the same component.

use std::sync::LazyLock;

use iced::widget::{container, image, Stack};
use iced::{ContentFit, Padding};

use crate::overlay::anim::Pose;
use crate::overlay::sprite;
use crate::widgets::El;

/// One image handle per sheet frame, built once from the embedded bytes.
static HANDLES: LazyLock<Vec<image::Handle>> = LazyLock::new(|| {
    (0..64)
        .map(|index| {
            let row = (index / 8) as u8;
            let col = (index % 8) as u8;
            let bytes = sprite::frame(row, col).unwrap_or(&[]);
            image::Handle::from_bytes(bytes)
        })
        .collect()
});

/// The handle for a `(row, col)` frame, clamped to the sheet.
pub fn frame_handle(frame: (u8, u8)) -> image::Handle {
    let row = usize::from(frame.0).min(7);
    let col = usize::from(frame.1).min(7);
    HANDLES[row * 8 + col].clone()
}

/// Render `pose` as a sprite of `base` logical pixels.
///
/// `sx`/`sy` stretch the frame (volume is preserved by the engine), `rot_deg`
/// rotates it, and `dx`/`dy` shift it. During the 60 ms crossfade the previous
/// frame shows through at `1 - crossfade`.
pub fn pose_sprite<'a>(pose: &Pose, base: f32) -> El<'a> {
    let width = base * pose.sx;
    let height = base * pose.sy;
    let rotation = pose.rot_deg.to_radians();

    let current = image(frame_handle(pose.frame))
        .width(width)
        .height(height)
        .content_fit(ContentFit::Fill)
        .rotation(rotation)
        .opacity(pose.crossfade);

    // Only stack a second image while a crossfade is actually running.
    let sprite: El<'a> = if pose.crossfade >= 1.0 || pose.prev_frame == pose.frame {
        current.into()
    } else {
        let previous = image(frame_handle(pose.prev_frame))
            .width(width)
            .height(height)
            .content_fit(ContentFit::Fill)
            .rotation(rotation)
            .opacity(1.0 - pose.crossfade);
        Stack::with_children(vec![previous.into(), current.into()]).into()
    };

    offset(sprite, pose.dx, pose.dy)
}

/// Shift a sprite by `(dx, dy)` px.
///
/// The parent centres the returned container, so asymmetric padding moves the
/// sprite's centre by `(dx, dy)` without resizing the layout slot. Below half a
/// pixel the offset is invisible and the sprite is returned untouched.
fn offset<'a>(sprite: El<'a>, dx: f32, dy: f32) -> El<'a> {
    if dx.abs() < 0.5 && dy.abs() < 0.5 {
        return sprite;
    }
    container(sprite)
        .padding(Padding {
            top: dy.max(0.0) * 2.0,
            bottom: (-dy).max(0.0) * 2.0,
            left: dx.max(0.0) * 2.0,
            right: (-dx).max(0.0) * 2.0,
        })
        .into()
}
