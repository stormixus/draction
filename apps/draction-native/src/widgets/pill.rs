//! Status pills and badges.
//!
//! Ported from the `STATUS_STYLES` map and the badge span in `RunsPanel.tsx`.

use iced::widget::{container, row, text};
use iced::{Background, Border, Padding};

use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, radii, type_scale};
use crate::widgets::El;

/// A run status, mapped to the pill and dot colors in the React app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunStatus {
    /// `completed`.
    #[default]
    Completed,
    /// `running`.
    Running,
    /// `queued`.
    Queued,
    /// `failed`.
    Failed,
    /// `cancelled`.
    Cancelled,
    /// Anything the database has not heard of yet.
    Other,
}

impl RunStatus {
    /// Parse the raw `runs.status` string.
    pub fn parse(raw: &str) -> Self {
        match raw {
            "completed" => Self::Completed,
            "running" => Self::Running,
            "queued" => Self::Queued,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => Self::Other,
        }
    }

    /// The status string the React app renders verbatim inside the pill.
    pub fn label(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Running => "running",
            Self::Queued => "queued",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Other => "unknown",
        }
    }

    /// The dot color — `STATUS_DOT`.
    pub fn dot_color(self, tokens: &Tokens) -> iced::Color {
        match self {
            Self::Completed => tokens.palette.success,
            Self::Running => tokens.palette.info,
            Self::Queued => tokens.palette.text_subtle,
            Self::Failed => tokens.palette.danger,
            Self::Cancelled => tokens.palette.warning,
            Self::Other => tokens.palette.text_subtle,
        }
    }

    /// The pill text color — `text-success` and friends.
    pub fn pill_text(self, tokens: &Tokens) -> iced::Color {
        match self {
            Self::Completed => tokens.palette.success,
            Self::Running => tokens.palette.info,
            Self::Queued => tokens.palette.text_subtle,
            Self::Failed => tokens.palette.danger,
            Self::Cancelled => tokens.palette.warning,
            Self::Other => tokens.palette.text_subtle,
        }
    }
}

/// The status pill: `rounded-full px-2 py-0.5 text-xs font-medium`.
///
/// Tinted variants get a 10% background and a 30% border; `queued` uses the
/// flat `bg-surface-2 text-text-subtle` treatment.
pub fn status_pill<'a>(tokens: &'a Tokens, status: RunStatus, locale: Locale) -> El<'a> {
    let text_color = status.pill_text(tokens);
    let (background, border) = match status {
        RunStatus::Queued => (
            Some(Background::Color(tokens.palette.surface_2)),
            Border {
                color: tokens.palette.border,
                width: 1.0,
                ..Border::default()
            },
        ),
        other => (
            Some(Background::Color(tokens.palette.tint(other.dot_color(tokens), 0.1))),
            Border {
                color: tokens.palette.tint(other.dot_color(tokens), 0.3),
                width: 1.0,
                ..Border::default()
            },
        ),
    };

    container(
        text(tr(locale, status.label()))
            .size(type_scale::SM)
            .color(text_color),
    )
    .padding(Padding {
        top: 2.0,
        right: radii::SM,
        bottom: 2.0,
        left: radii::SM,
    })
    .style(move |_| iced::widget::container::Style {
        background,
        border: Border {
            radius: radii::FULL.into(),
            ..border
        },
        ..iced::widget::container::Style::default()
    })
    .into()
}

/// A tinted chip: the React `Chip` with a `tone`, drawn with the same 10%
/// background and 30% border the status pills use.
pub fn tinted_chip<'a>(tokens: &'a Tokens, label: String, color: iced::Color) -> El<'a> {
    container(
        text(label)
            .size(type_scale::SM)
            .color(color),
    )
    .padding(Padding {
        top: 2.0,
        right: radii::SM,
        bottom: 2.0,
        left: radii::SM,
    })
    .style(move |_| iced::widget::container::Style {
        background: Some(Background::Color(tokens.palette.tint(color, 0.1))),
        border: Border {
            color: tokens.palette.tint(color, 0.3),
            width: 1.0,
            radius: radii::FULL.into(),
        },
        ..iced::widget::container::Style::default()
    })
    .into()
}

/// A muted chip for settings that have no effect yet: the flat
/// `bg-surface-2 text-text-subtle border-border` treatment the queued status
/// pill uses, with the same geometry as [`tinted_chip`].
pub fn muted_chip<'a>(tokens: &'a Tokens, label: String) -> El<'a> {
    container(
        text(label)
            .size(type_scale::SM)
            .color(tokens.palette.text_subtle),
    )
    .padding(Padding {
        top: 2.0,
        right: radii::SM,
        bottom: 2.0,
        left: radii::SM,
    })
    .style(move |_| iced::widget::container::Style {
        background: Some(Background::Color(tokens.palette.surface_2)),
        border: Border {
            color: tokens.palette.border,
            width: 1.0,
            radius: radii::FULL.into(),
        },
        ..iced::widget::container::Style::default()
    })
    .into()
}

/// The Connections sidebar badge: `rounded-full border bg-surface-2 px-[6px] py-[2px] text-[10px]`.
pub fn badge<'a>(tokens: &'a Tokens, label: String) -> El<'a> {
    container(
        text(label).size(type_scale::MICRO).color(tokens.palette.text_subtle),
    )
    .padding(Padding {
        top: 2.0,
        right: 6.0,
        bottom: 2.0,
        left: 6.0,
    })
    .style(move |_| iced::widget::container::Style {
        background: Some(Background::Color(tokens.palette.surface_2)),
        border: iced::border::rounded(radii::FULL)
            .color(tokens.palette.border)
            .width(1.0),
        ..iced::widget::container::Style::default()
    })
    .into()
}

/// A small artifact-kind chip: `rounded bg-surface-2 px-1.5 py-0.5`.
pub fn kind_chip<'a>(tokens: &'a Tokens, kind: String) -> El<'a> {
    container(
        text(kind).size(type_scale::SM).color(tokens.palette.text_subtle),
    )
    .padding(Padding {
        top: 2.0,
        right: 6.0,
        bottom: 2.0,
        left: 6.0,
    })
    .style(move |_| iced::widget::container::Style {
        background: Some(Background::Color(tokens.palette.surface_2)),
        border: Border {
            radius: radii::XS.into(),
            ..Border::default()
        },
        ..iced::widget::container::Style::default()
    })
    .into()
}

/// A dot followed by a status pill, used in the run detail header.
pub fn status_marker<'a>(tokens: &'a Tokens, status: RunStatus, locale: Locale) -> El<'a> {
    row![
        crate::widgets::status_dot::status_dot(tokens, status),
        status_pill(tokens, status, locale),
    ]
    .spacing(radii::SM)
    .align_y(iced::Alignment::Center)
    .into()
}
