//! The main window shell: sidebar, body, drop highlight, modal and toasts.

use iced::widget::{
    Column, Space, column, container, mouse_area, row, scrollable, stack, text,
};
use iced::{Alignment, Fill, Padding};

use crate::app::App;
use crate::i18n::tr;
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::views;
use crate::widgets::{El, nav_item, status_dot};
use crate::widgets::nav_item::Pane;

/// Render the whole window for `state`.
pub fn view<'a>(state: &'a App, tokens: &'a Tokens) -> El<'a> {
    let locale = state.locale();

    let shell: El<'a> = if let Some(error) = &state.boot_error {
        boot_error(tokens, error)
    } else if state.settings.is_none() {
        // `!baseUrl || !initialized || !settings` in the React app.
        centered(tokens, tr(locale, "Initializing…"))
    } else {
        let body: El<'_> = match state.pane {
            Pane::Runs => views::runs::view(
                tokens,
                views::runs::RunsView {
                    runs: &state.runs,
                    filter: state.filter,
                    loading: state.runs_loading,
                    error: state.runs_error.as_deref(),
                    retrying: state.retrying.as_deref(),
                    locale,
                    now: state.now,
                },
            ),
            Pane::Rules => views::rules::view(
                tokens,
                views::rules::RulesView {
                    rules: &state.rules,
                    loading: state.rules_loading,
                    error: state.rules_error.as_deref(),
                    toggling: state.toggling.as_ref(),
                    locale,
                },
            ),
            settings_pane => settings_placeholder(tokens, locale, settings_pane),
        };

        let content = column![sidebar(state, tokens), body_column(tokens, body)]
            .spacing(0.0)
            .width(Fill)
            .height(Fill);

        // The drop highlight and the modal stack on top of the shell.
        let shell_content: El<'_> = content.into();
        let mut layers = vec![with_drop_highlight(state, tokens, shell_content)];

        if let Some(run) = state.selected_run_detail() {
            let retrying = state
                .retrying
                .as_deref()
                .is_some_and(|id| id == run.summary.id);
            layers.push(views::run_detail::view(
                tokens,
                run,
                locale,
                retrying,
            ));
        }

        if let Some(toasts) = crate::widgets::toast::toast_stack(tokens, &state.toasts) {
            layers.push(toasts);
        }

        if layers.len() == 1 {
            layers.pop().unwrap()
        } else {
            iced::widget::Stack::with_children(layers)
                .width(Fill)
                .height(Fill)
                .into()
        }
    };

    shell
}

/// The 196px sidebar: brand, dashboard group, divider, settings group, API row.
fn sidebar<'a>(state: &App, tokens: &'a Tokens) -> El<'a> {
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

    let api_row = row![
        status_dot::api_dot(tokens, state.runtime.is_some()),
        text(api_label)
            .size(type_scale::XS)
            .color(tokens.palette.text_subtle),
    ]
    .spacing(radii::SM)
    .align_y(Alignment::Center);

    let brand_block = container(nav_item::brand(tokens, api_port(state)))
        .padding(Padding {
            top: radii::XS,
            right: 0.0,
            bottom: radii::MD,
            left: 0.0,
        })
        .width(Fill)
        .style(move |_| iced::widget::container::Style {
            // The border reads as a separator under the brand block.
            border: iced::Border {
                color: tokens.palette.border,
                width: 1.0,
                ..iced::Border::default()
            },
            ..iced::widget::container::Style::default()
        });

    let api_block = container(api_row).padding(Padding {
        top: radii::SM,
        right: radii::SM,
        bottom: 0.0,
        left: radii::SM,
    });

    let inner = column![
        brand_block,
        dashboard,
        // `my-2 border-b border-border` between the dashboard and settings groups.
        container(crate::widgets::divider(tokens))
            .padding(Padding::default().vertical(radii::SM))
            .width(Fill),
        settings,
        Space::new().width(Fill).height(Fill),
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

/// The main body area: `flex-1 overflow-auto p-6`.
fn body_column<'a>(tokens: &'a Tokens, body: El<'a>) -> El<'a> {
    container(scrollable(container(body).padding(spacing::XL)).width(Fill))
        .width(Fill)
        .height(Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(tokens.palette.bg)),
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// Wrap the shell in a full-window highlight while files hover over it.
fn with_drop_highlight<'a>(state: &App, tokens: &'a Tokens, content: El<'a>) -> El<'a> {
    if !state.drop_hovering {
        return content;
    }

    // The React overlay draws a translucent accent wash; the iced version paints
    // the same wash behind a transparent mouse area so the shell stays visible.
    let wash = tokens.accent.scale_alpha(0.12);
    stack![
        content,
        mouse_area(
            container(Space::new().width(Fill).height(Fill))
                .width(Fill)
                .height(Fill)
                .style(move |_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(wash)),
                    ..iced::widget::container::Style::default()
                })
        )
        .interaction(iced::mouse::Interaction::Grab)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// Centered single-line message.
fn centered<'a>(tokens: &Tokens, message: String) -> El<'a> {
    container(
        text(message)
            .size(type_scale::SM)
            .color(tokens.palette.text_subtle),
    )
    .width(Fill)
    .height(Fill)
    .center_x(Fill)
    .center_y(Fill)
    .into()
}

/// The startup failure, shown in place of the shell.
fn boot_error<'a>(tokens: &Tokens, error: &str) -> El<'a> {
    container(
        column![
            text("Draction")
                .size(type_scale::XL)
                .color(tokens.palette.text),
            text(error.to_string())
                .size(type_scale::SM)
                .color(tokens.palette.danger)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(spacing::MD)
        .width(Fill),
    )
    .padding(spacing::XL)
    .width(Fill)
    .height(Fill)
    .center_x(Fill)
    .center_y(Fill)
    .into()
}

/// A settings pane, which arrives in a later step.
fn settings_placeholder<'a>(
    tokens: &'a Tokens,
    locale: crate::i18n::Locale,
    pane: Pane,
) -> El<'a> {
    let title = tr(locale, pane.label());
    let note = tr(locale, "Coming in next step");

    container(
        column![
            text(title)
                .size(type_scale::XL)
                .color(tokens.palette.text),
            text(note)
                .size(type_scale::SM)
                .color(tokens.palette.text_subtle),
        ]
        .spacing(spacing::SM)
        .width(Fill),
    )
    .width(Fill)
    .into()
}
