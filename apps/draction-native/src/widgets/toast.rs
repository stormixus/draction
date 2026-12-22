//! Toasts — ported from `components/ui/Toast.tsx`.
//!
//! The React provider stacks toasts in a fixed viewport at the bottom center.
//! The iced version renders the same stack over the window content.

use iced::widget::{Space, button, column, container, mouse_area, row, text};
use iced::{Background, Border, Color, Padding};

use std::sync::Arc;

use crate::app::{Message, Toast, ToastTone};
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::{self, El};

/// The visual treatment of a toast.
impl ToastTone {
    /// Border color — `border-border-strong`, `border-success/40`, `border-danger/50`.
    fn border(self, tokens: &Tokens) -> Color {
        match self {
            Self::Default => tokens.palette.border_strong,
            Self::Success => tokens.palette.tint(tokens.palette.success, 0.4),
            Self::Error => tokens.palette.tint(tokens.palette.danger, 0.5),
        }
    }

    /// Dot color — `bg-text-subtle`, `bg-success`, `bg-danger`.
    fn dot(self, tokens: &Tokens) -> Color {
        match self {
            Self::Default => tokens.palette.text_subtle,
            Self::Success => tokens.palette.success,
            Self::Error => tokens.palette.danger,
        }
    }
}

/// One toast card: dot, title, optional description and action, close button.
fn toast_card<'a>(tokens: &'a Tokens, toast: &Toast, locale: Locale) -> El<'a> {
    let title = text(toast.title.clone())
        .size(type_scale::SM)
        .color(tokens.palette.text);

    let mut body = column![title].spacing(2);

    if let Some(description) = &toast.description {
        body = body.push(
            text(description.clone())
                .size(type_scale::SM)
                .color(tokens.palette.text_muted),
        );
    }

    if let Some(action) = &toast.action {
        // An underlined accent label, per `text-accent underline-offset-2`.
        body = body.push(
            button(
                text(action.label.clone())
                    .size(type_scale::SM)
                    .color(tokens.accent),
            )
            .padding(Padding {
                top: 2.0,
                right: 0.0,
                bottom: 2.0,
                left: 0.0,
            })
            .style(|_, _| iced::widget::button::Style {
                text_color: tokens.accent,
                ..iced::widget::button::Style::default()
            })
            .on_press(Arc::clone(&action.message).as_ref().clone()),
    );
    }

    // The close button is icon-only ("×"), so it carries a tooltip: iced has
    // no accessibility label to offer instead.
    let close = widgets::tooltip_label(
        tokens,
        mouse_area(
            text("×")
                .size(type_scale::LG)
                .color(tokens.palette.text_subtle),
        )
        .on_press(Message::DismissToast(toast.id))
        .interaction(iced::mouse::Interaction::Pointer)
        .into(),
        tr(locale, "Dismiss"),
    );

    let content = row![
        container(crate::widgets::circle(4.0, toast.tone.dot(tokens)))
            .padding(Padding::default().top(6.0)),
        container(body).width(iced::Fill),
        close,
    ]
    .spacing(spacing::SM);

    let border = toast.tone.border(tokens);
    container(content)
        .padding(Padding {
            top: radii::SM,
            right: radii::SM,
            bottom: radii::SM,
            left: radii::SM,
        })
        .width(spacing::TOAST)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(tokens.palette.surface)),
            border: Border {
                color: border,
                width: 1.0,
                radius: radii::LG.into(),
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// The bottom-center toast stack.
///
/// Returns `None` when there is nothing to show, so the caller can skip the
/// overlay layer entirely.
pub fn toast_stack<'a>(
    tokens: &'a Tokens,
    toasts: &[Toast],
    locale: Locale,
) -> Option<El<'a>> {
    if toasts.is_empty() {
        return None;
    }

    // The viewport is `fixed bottom-3 left-1/2 -translate-x-1/2`, so the stack
    // is centred horizontally; the transparent spacer anchors it at the bottom.
    let mut stack = column![].spacing(spacing::SM).width(iced::Fill);
    stack = stack.align_x(iced::alignment::Horizontal::Center);
    for toast in toasts {
        stack = stack.push(toast_card(tokens, toast, locale));
    }

    Some(
        column![Space::new().height(iced::Fill), stack]
            .width(iced::Fill)
            .padding(Padding {
                top: 0.0,
                right: 0.0,
                bottom: radii::MD,
                left: 0.0,
            })
            .into(),
    )
}
