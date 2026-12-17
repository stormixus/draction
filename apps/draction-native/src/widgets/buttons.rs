//! Buttons: primary, ghost and danger.
//!
//! The React app renders these as plain `<button>` elements with Tailwind
//! classes; the iced versions carry the same geometry and colors.

use iced::widget::{button, text};
use iced::{Background, Border, Color, Padding};

use crate::app::Message;
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::El;

/// Which visual treatment a button gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// `bg-accent text-accent-fg` — the main call to action.
    Primary,
    /// Transparent with muted text, lightening on hover.
    Ghost,
    /// `text-danger` — destructive actions.
    Danger,
}

impl Variant {
    /// Resolve the colors for this variant and its press state.
    fn colors(self, tokens: &Tokens, pressed: bool) -> (Option<Background>, Color) {
        match self {
            Self::Primary => (
                Some(Background::Color(tokens.accent)),
                tokens.accent_fg,
            ),
            Self::Ghost => (
                Some(Background::Color(if pressed {
                    tokens.palette.surface_2
                } else {
                    tokens.palette.bg
                })),
                tokens.palette.text_subtle,
            ),
            Self::Danger => (
                Some(Background::Color(if pressed {
                    tokens.palette.tint(tokens.palette.danger, 0.16)
                } else {
                    tokens.palette.tint(tokens.palette.danger, 0.08)
                })),
                tokens.palette.danger,
            ),
        }
    }
}

/// A labelled button.
///
/// `on_press` is `None` while the action is in flight, which iced renders in its
/// disabled style — the retry button uses this to stay inert mid-request.
pub fn button_widget<'a>(
    tokens: &'a Tokens,
    label: String,
    variant: Variant,
    on_press: Option<Message>,
) -> El<'a> {
    let (background, text_color) = variant.colors(tokens, false);

    let content = text(label).size(type_scale::SM).color(text_color);

    // `on_press_maybe` leaves the button disabled while `on_press` is `None`,
    // which is how the retry button stays inert mid-request.
    let widget = button(content)
        .padding(Padding {
            top: radii::SM,
            right: spacing::MD,
            bottom: radii::SM,
            left: spacing::MD,
        })
        .style(move |_, _| iced::widget::button::Style {
            background,
            text_color,
            border: Border {
                radius: radii::SM.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        })
        .on_press_maybe(on_press);

    widget.into()
}
