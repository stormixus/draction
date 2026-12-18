//! Renders a Draky [`Pose`] as sprite frames.
//!
//! The 64 frame PNGs are embedded by [`crate::overlay::sprite`]; this module
//! turns their bytes into iced image handles **once** (a `LazyLock` table, so
//! each frame is decoded a single time and cached by the renderer) and composes
//! the pose: the current frame, scaled by `sx`/`sy`, rotated, and offset by
//! `dx`/`dy`. Frame switches are instant — the springs carry the smoothness —
//! because two half-transparent frames stacked in a crossfade let the
//! background show through the body.
//!
//! The settings panes (Draky, About) use this for their hero preview; the
//! overlay window uses the same component.

use std::sync::LazyLock;

use iced::widget::{container, image};
use iced::{Background, Border, ContentFit, Padding};

use crate::overlay::anim::Pose;
use crate::overlay::sprite;
use crate::theme::Tokens;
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
/// rotates it, and `dx`/`dy` shift it. The frame shows at full opacity: a
/// crossfade would stack two half-transparent frames and let the background
/// through the body.
pub fn pose_sprite<'a>(pose: &Pose, base: f32) -> El<'a> {
    let width = base * pose.sx;
    let height = base * pose.sy;
    let rotation = pose.rot_deg.to_radians();

    let sprite = image(frame_handle(pose.frame))
        .width(width)
        .height(height)
        .content_fit(ContentFit::Fill)
        .rotation(rotation);

    offset(sprite.into(), pose.dx, pose.dy)
}

/// The hero-card frame shared by the Draky and About panes: the sprite centred
/// in a tinted, rounded box (`rounded-xl` with a 12% draky tint). Align, not
/// `center_x`/`center_y`, which would overwrite the fixed box with `Fill`.
pub fn hero_frame<'a>(
    tokens: &'a Tokens,
    pose: &Pose,
    sprite_size: f32,
    box_size: f32,
) -> El<'a> {
    container(pose_sprite(pose, sprite_size))
        .width(box_size)
        .height(box_size)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(
                tokens.palette.tint(tokens.palette.draky, 0.12),
            )),
            border: Border {
                radius: 14.0.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        })
        .into()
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
