//! The rule enable/disable switch.
//!
//! Ported from `components/ui/Switch.tsx`: a 36x20 rounded track with a 14px
//! white thumb that slides 4px→16px when checked.

use iced::widget::{Space, container, mouse_area, row};
use iced::{Background, Border, Color};

use crate::app::Message;
use crate::theme::{Tokens, radii};
use crate::widgets::El;

/// Track dimensions — `h-5 w-9`.
const TRACK_W: f32 = 36.0;
const TRACK_H: f32 = 20.0;
/// Thumb dimensions — `h-3.5 w-3.5`.
const THUMB: f32 = 14.0;
/// Thumb offsets — `translate-x-1` unchecked, `translate-x-4` checked.
const THUMB_OFF: f32 = 4.0;
const THUMB_ON: f32 = 16.0;

/// A toggle for `rule.enabled`.
///
/// `on_toggle` is `None` while that rule's mutation is in flight, matching the
/// React `disabled={toggle.isPending && ...}` behavior.
pub fn switch<'a>(
    tokens: &'a Tokens,
    enabled: bool,
    on_toggle: Option<Message>,
) -> El<'a> {
    tinted(tokens, enabled, on_toggle, tokens.accent)
}

/// A toggle painted with `color` instead of the accent.
///
/// The Draky pane passes `palette.draky`, matching the React
/// `data-[state=checked]:bg-draky` class.
pub fn tinted<'a>(
    tokens: &'a Tokens,
    enabled: bool,
    on_toggle: Option<Message>,
    color: iced::Color,
) -> El<'a> {
    // The OFF track uses `border_strong`: `surface_2` is nearly invisible
    // against the light theme's card background.
    let track_color = if enabled { color } else { tokens.palette.border_strong };
    let border_color = if enabled { color } else { tokens.palette.border_strong };

    // The thumb sits at one end of the track or the other.
    let thumb = container(Space::new().width(THUMB).height(THUMB))
        .width(THUMB)
        .height(THUMB)
        .style(|_| iced::widget::container::Style {
            background: Some(Background::Color(Color::WHITE)),
            border: Border {
                radius: radii::FULL.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        });

    let offset = if enabled { THUMB_ON } else { THUMB_OFF };

    // `center_y` keeps the thumb on the track's midline; a plain `height`
    // would leave the 14px row at the top of the 20px track.
    let track = container(row![Space::new().width(offset), thumb])
        .width(TRACK_W)
        .center_y(TRACK_H)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(track_color)),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: radii::FULL.into(),
            },
            ..iced::widget::container::Style::default()
        });

    // A bare container does not take mouse events, so the hit target is a
    // mouse_area. With `None` it stays inert, which is the disabled state.
    let mut area = mouse_area(track);
    if let Some(message) = on_toggle {
        area = area.on_press(message).interaction(iced::mouse::Interaction::Pointer);
    }

    area.into()
}
