//! Card containers — the `rounded-lg bg-surface-2 p-3` boxes in RunsPanel and
//! the `rounded-lg border bg-surface px-4 py-3` rows in both panels.

use iced::widget::container;
use iced::{Background, Border, Padding};

use crate::theme::{Tokens, radii};
use crate::widgets::El;

/// A flat raised box: `rounded-lg bg-surface-2 p-3`.
///
/// Used for the run detail ID/time cards.
pub fn surface_card<'a>(tokens: &'a Tokens, content: El<'a>) -> El<'a> {
    container(content)
        .padding(Padding::from(radii::MD))
        .width(iced::Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(tokens.palette.surface_2)),
            border: Border {
                radius: radii::LG.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// A bordered row: `rounded-lg border border-border bg-surface px-4 py-3`.
///
/// Used for each run row and each rule row.
pub fn list_row<'a>(tokens: &'a Tokens, content: El<'a>) -> El<'a> {
    let border = tokens.palette.border;
    container(content)
        .padding(Padding {
            top: radii::MD,
            right: radii::LG,
            bottom: radii::MD,
            left: radii::LG,
        })
        .width(iced::Fill)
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

/// A banner box used for error states.
///
/// Mirrors `rounded-lg border border-danger/40 bg-danger/10 p-3`.
pub fn banner<'a>(tokens: &'a Tokens, accent: iced::Color, content: El<'a>) -> El<'a> {
    container(content)
        .padding(Padding::from(radii::MD))
        .width(iced::Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(tokens.palette.tint(accent, 0.1))),
            border: Border {
                color: tokens.palette.tint(accent, 0.4),
                width: 1.0,
                radius: radii::LG.into(),
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// A centered placeholder box for loading and empty states.
///
/// Mirrors `rounded-lg border border-border p-10 text-center`.
pub fn placeholder<'a>(tokens: &'a Tokens, content: El<'a>) -> El<'a> {
    let border = tokens.palette.border;
    container(
        container(content)
            .width(iced::Fill)
            .center_x(iced::Length::Fill),
    )
    .padding(Padding::from(40.0))
    .width(iced::Fill)
    .style(move |_| iced::widget::container::Style {
        border: Border {
            color: border,
            width: 1.0,
            radius: radii::LG.into(),
        },
        ..iced::widget::container::Style::default()
    })
    .into()
}
