//! The scrollable wrapper: token-colored scrollbars in both themes.
//!
//! iced's default scrollbar style derives its colors from the theme's
//! extended palette, which turns a near-black or near-white background into
//! a muddy brown thumb. This wrapper keeps iced's default style — including
//! the auto-scroll overlay — and replaces both rails with design tokens: a
//! `surface_2` track and a `border_strong` thumb, visible in dark and light.
//!
//! It returns the [`Scrollable`] widget, not an [`El`], so callers can still
//! chain `.width(...)` / `.height(...)` before converting.

use iced::widget::scrollable::{Rail, Scroller, Scrollable};
use iced::{Background, Border};

use crate::app::Message;
use crate::theme::Tokens;
use crate::widgets::El;

/// A vertical scrollable whose scrollbars use the design tokens.
pub fn scrollable<'a>(tokens: &'a Tokens, content: impl Into<El<'a>>) -> Scrollable<'a, Message> {
    let rail = Rail {
        background: Some(Background::Color(tokens.palette.surface_2)),
        border: Border {
            radius: 2.0.into(),
            ..Border::default()
        },
        scroller: Scroller {
            background: Background::Color(tokens.palette.border_strong),
            border: Border {
                radius: 2.0.into(),
                ..Border::default()
            },
        },
    };

    iced::widget::scrollable(content)
        .style(move |theme, status| {
            let mut style = iced::widget::scrollable::default(theme, status);
            style.vertical_rail = rail;
            style.horizontal_rail = rail;
            style
        })
}