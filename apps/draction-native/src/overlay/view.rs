//! The overlay window view.
//!
//! The overlay is a transparent, undecorated window that shows Draky. This
//! module draws the current [`Pose`] anchored at the bottom of the window so
//! the squash/stretch pivot (the feet) stays planted, and wraps it in a drag
//! area: a left press drags the window, or opens the main window on a double
//! click — `update` decides which, from the press timing.
//!
//! The window paints no background of its own; the transparent theme (see
//! `main::theme`) lets the desktop show through.

use iced::widget::{Space, Stack, column, container, image, mouse_area};
use iced::{ContentFit, Padding};

use crate::app::{App, Message, draky_scale};
use crate::overlay::anim::Pose;
use crate::overlay::BASE_SIZE;
use crate::widgets::draction_sprite;
use crate::widgets::El;

/// The sprite's base size in logical pixels at `draky_size` medium. The window
/// is [`BASE_SIZE`] wide; the sprite leaves headroom above the feet.
const SPRITE_BASE: f32 = 240.0;

/// Render the overlay window content for `state`.
pub fn view(state: &App) -> El<'_> {
    let reduce_motion = state
        .settings
        .as_ref()
        .is_some_and(|s| s.reduce_motion);
    let pose = state.overlay.display_pose(reduce_motion);
    let scale = draky_scale(state.settings.as_ref());
    let window = BASE_SIZE * scale;

    let sprite = overlay_sprite(&pose, SPRITE_BASE * scale, window);
    mouse_area(sprite).on_press(Message::OverlayPressed).into()
}

/// Render `pose` as a sprite anchored at the bottom of a `window` px box.
///
/// The image is stretched to `base * sx` by `base * sy` with
/// [`ContentFit::Fill`] (the non-uniform squash), rotated by `rot_deg`, and
/// crossfaded over the previous frame through opacity. The feet stay planted:
/// the space above the sprite is `window - rotated_height + dy`, so a squash
/// moves the top down while the bottom edge stays at the window's bottom, and
/// `dy` lifts (dy < 0) or sinks (dy > 0) the whole sprite. `dx` shifts it
/// sideways through asymmetric padding on the horizontally centred column.
fn overlay_sprite(pose: &Pose, base: f32, window: f32) -> El<'static> {
    let width = base * pose.sx;
    let height = base * pose.sy;
    let rotation = pose.rot_deg.to_radians();

    let current = image(draction_sprite::frame_handle(pose.frame))
        .width(width)
        .height(height)
        .content_fit(ContentFit::Fill)
        .rotation(rotation)
        .opacity(pose.crossfade);

    // Only stack a second image while a crossfade is actually running.
    let sprite: El<'static> =
        if pose.crossfade >= 1.0 || pose.prev_frame == pose.frame {
            current.into()
        } else {
            let previous = image(draction_sprite::frame_handle(pose.prev_frame))
                .width(width)
                .height(height)
                .content_fit(ContentFit::Fill)
                .rotation(rotation)
                .opacity(1.0 - pose.crossfade);
            Stack::with_children(vec![previous.into(), current.into()]).into()
        };

    // Horizontal offset: asymmetric padding shifts the centred sprite by dx.
    let sprite = if pose.dx.abs() >= 0.5 {
        container(sprite)
            .padding(Padding {
                left: pose.dx.max(0.0) * 2.0,
                right: (-pose.dx).max(0.0) * 2.0,
                top: 0.0,
                bottom: 0.0,
            })
            .into()
    } else {
        sprite
    };

    // The rotated bounding box is what the column lays out; the sprite rests at
    // the bottom, shifted by dy.
    let rotated_height = width * rotation.sin().abs() + height * rotation.cos().abs();
    let filler = (window - rotated_height + pose.dy).max(0.0);

    column![Space::new().height(filler), sprite]
        .width(window)
        .height(window)
        .align_x(iced::alignment::Horizontal::Center)
        .into()
}
