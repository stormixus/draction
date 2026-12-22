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
    /// Resolve the colors for this variant and whether it is disabled.
    ///
    /// Returns `(background, border_color, border_width, text_color)`. The
    /// secondary (Ghost) button is a raised `surface_2` chip with a
    /// `border_strong` outline and full-strength text, so it reads as enabled
    /// on the near-black dark background; a disabled Ghost drops to the muted
    /// treatment so the two stay clearly different.
    fn styles(self, tokens: &Tokens, disabled: bool) -> (Color, Color, f32, Color) {
        match self {
            Self::Primary => (
                tokens.accent,
                tokens.accent,
                0.0,
                tokens.accent_fg,
            ),
            Self::Ghost => {
                if disabled {
                    (
                        tokens.palette.bg,
                        tokens.palette.border,
                        1.0,
                        tokens.palette.text_subtle,
                    )
                } else {
                    (
                        tokens.palette.surface_2,
                        tokens.palette.border_strong,
                        1.0,
                        tokens.palette.text,
                    )
                }
            }
            Self::Danger => (
                tokens.palette.tint(tokens.palette.danger, if disabled { 0.04 } else { 0.08 }),
                tokens.palette.danger,
                0.0,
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
    // The label carries no explicit color: the button style's `text_color`
    // drives it so the enabled/disabled treatments differ.
    let content = text(label).size(type_scale::SM);

    // `on_press_maybe` leaves the button disabled while `on_press` is `None`,
    // which is how the retry button stays inert mid-request.
    let widget = button(content)
        .padding(Padding {
            top: radii::SM,
            right: spacing::MD,
            bottom: radii::SM,
            left: spacing::MD,
        })
        .style(move |_, status| {
            let disabled = matches!(status, iced::widget::button::Status::Disabled);
            let (background, border_color, border_width, text_color) =
                variant.styles(tokens, disabled);
            iced::widget::button::Style {
                background: Some(Background::Color(background)),
                text_color,
                border: Border {
                    color: border_color,
                    width: border_width,
                    radius: radii::SM.into(),
                },
                ..iced::widget::button::Style::default()
            }
        })
        .on_press_maybe(on_press);

    widget.into()
}
