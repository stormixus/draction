//! The 196px sidebar: brand, dashboard group, divider, settings group, API row.

use iced::widget::{Column, column, container, row, text};
use iced::{Alignment, Fill, Padding};

use crate::app::App;
use crate::i18n::tr;
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::{El, nav_item, scroll, status_dot};
use crate::widgets::nav_item::Pane;

/// The sidebar itself.
pub(super) fn sidebar<'a>(state: &App, tokens: &'a Tokens) -> El<'a> {
    let locale = state.locale();

    let mut dashboard = Column::new().spacing(spacing::XS).width(Fill);
    for pane in Pane::DASHBOARD {
        dashboard = dashboard.push(nav_item::nav_item(tokens, pane, state.pane, locale));
    }

    let mut settings = Column::new().spacing(spacing::XS).width(Fill);
    for pane in Pane::SETTINGS {
        settings = settings.push(nav_item::nav_item(tokens, pane, state.pane, locale));
    }

    let api_label = if state.runtime.is_some() {
        tr(locale, "API connected · 127.0.0.1")
    } else {
        tr(locale, "Disconnected")
    };

    // The React API row: `flex items-center gap-1.5 px-2.5 pt-2 text-[11px]`.
    // The text never wraps, so the dot stays on the text's midline instead of
    // floating in the middle of a wrapped block.
    let api_row = row![
        status_dot::api_dot(tokens, state.runtime.is_some()),
        text(api_label)
            .size(type_scale::XS)
            .color(tokens.palette.text_subtle)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(radii::SM)
    .align_y(Alignment::Center);

    // The React brand block: `mb-2.5 ... border-b border-border pb-3.5 pt-1`.
    // No outlined box — only the bottom divider, with 10px before the first
    // nav item.
    let brand_block = column![
        container(nav_item::brand(tokens, api_port(state)))
            .padding(Padding {
                top: radii::XS,
                right: 0.0,
                bottom: 14.0,
                left: 0.0,
            })
            .width(Fill),
        container(crate::widgets::divider(tokens)).width(Fill),
    ]
    .spacing(0.0)
    .width(Fill)
    .padding(Padding::default().bottom(10.0));

    // The left padding matches the nav buttons' so the dot lines up with the
    // nav icon slots, as in the React sidebar.
    let api_block = container(api_row).padding(Padding {
        top: radii::SM,
        right: radii::SM,
        bottom: 0.0,
        left: spacing::SM,
    });

    // The nav list scrolls when the window is too short for all ten rows; the
    // brand and the API row stay pinned so the status is always visible.
    let nav = column![
        dashboard,
        // `my-2 border-b border-border` between the dashboard and settings groups.
        container(crate::widgets::divider(tokens))
            .padding(Padding::default().vertical(radii::SM))
            .width(Fill),
        settings,
    ]
    .spacing(0.0)
    .width(Fill);

    let inner = column![
        brand_block,
        scroll::scrollable(tokens, nav).height(Fill),
        api_block,
    ]
    .spacing(0.0)
    .width(Fill)
    .height(Fill);

    // The sidebar paints its own background and right border.
    container(inner)
        .width(spacing::SIDEBAR)
        .height(Fill)
        .padding(Padding {
            top: radii::MD,
            right: radii::SM,
            bottom: radii::MD,
            left: radii::SM,
        })
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(tokens.palette.sidebar)),
            border: iced::Border {
                color: tokens.palette.border,
                width: 1.0,
                ..iced::Border::default()
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// The API port shown in the brand block.
fn api_port(state: &App) -> u16 {
    state.runtime.as_ref().map(|r| r.api_port).unwrap_or(9400)
}