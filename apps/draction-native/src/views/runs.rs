//! The Runs pane — ported from `components/RunsPanel.tsx`.

use draction_app_core::RunDetail;
use iced::widget::{button, column, container, mouse_area, row, text};
use iced::{Alignment, Fill, Padding};

use crate::app::{Message, RunsFilter};
use crate::format::{file_name, relative_time};
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::{El, buttons, card, pill, scroll, status_dot};
use crate::widgets::pill::RunStatus;

/// The four filter pills, in sidebar order.
pub const FILTERS: [RunsFilter; 4] = [
    RunsFilter::All,
    RunsFilter::Completed,
    RunsFilter::Failed,
    RunsFilter::Running,
];

/// How many runs the pane loads — the React app's `?limit=50`.
pub const RUN_LIMIT: u32 = 50;

/// Keep only the runs matching `filter`.
///
/// Pure so the filter/counter tests can exercise it without a view.
pub fn apply_filter(runs: &[RunDetail], filter: RunsFilter) -> Vec<RunDetail> {
    match filter {
        RunsFilter::All => runs.to_vec(),
        other => runs
            .iter()
            .filter(|run| RunStatus::parse(&run.summary.status) == other.status())
            .cloned()
            .collect(),
    }
}

/// The count badge for one filter pill.
pub fn count_for(runs: &[RunDetail], filter: RunsFilter) -> usize {
    apply_filter(runs, filter).len()
}

/// The display state of the runs pane.
///
/// Every field is a reference or `Copy`, so the struct is `Copy` and can be
/// handed to each row builder without moving.
#[derive(Clone, Copy)]
pub struct RunsView<'a> {
    /// Everything loaded, unfiltered.
    pub runs: &'a [RunDetail],
    /// The active filter pill.
    pub filter: RunsFilter,
    /// Whether the first load is still in flight.
    pub loading: bool,
    /// The last load error, if any.
    pub error: Option<&'a str>,
    /// Which run is being retried right now, if any.
    pub retrying: Option<&'a str>,
    /// Locale for labels.
    pub locale: Locale,
    /// Current time, used for relative timestamps.
    pub now: chrono::DateTime<chrono::Utc>,
}

/// Render the Runs pane.
pub fn view<'a>(tokens: &'a Tokens, state: RunsView<'a>) -> El<'a> {
    // The rows borrow from `filtered`, so it is bound before the column that
    // holds them and outlives it.
    let filtered = apply_filter(state.runs, state.filter);

    let mut body = column![].spacing(spacing::SM).width(Fill);

    if let Some(error) = state.error {
        body = body.push(error_banner(tokens, state.locale, error));
    }

    if state.loading && state.runs.is_empty() {
        let message = tr(state.locale, "Loading runs…");
        body = body.push(placeholder(tokens, message));
    } else if filtered.is_empty() && state.error.is_none() {
        body = body.push(empty_state(tokens, state.locale, state.filter));
    } else {
        for run in filtered.iter() {
            body = body.push(run_row(tokens, state, run));
        }
    }
    // `filtered` is dropped after the column below, so the rows must already
    // own the strings they render.
    let _ = &filtered;

    let rows = container(scroll::scrollable(tokens, body).width(Fill)).width(Fill);

    column![filter_row(tokens, state, state.runs), rows]
        .spacing(spacing::MD)
        .width(Fill)
        .into()
}

/// The four filter pills plus the refresh button.
fn filter_row<'a>(
    tokens: &'a Tokens,
    state: RunsView<'a>,
    runs: &'a [RunDetail],
) -> El<'a> {
    let mut pills = row![].spacing(radii::XS);
    for filter in FILTERS {
        pills = pills.push(pill(
            tokens,
            state.locale,
            state.filter,
            filter,
            count_for(runs, filter),
        ));
    }

    // `rounded px-3 py-1.5 text-xs text-text-subtle hover:bg-surface-2`
    let refresh = buttons::button_widget(
        tokens,
        tr(state.locale, "Refresh"),
        buttons::Variant::Ghost,
        Some(Message::RefreshRuns),
    );

    row![
        container(pills).width(Fill),
        container(refresh).align_right(Fill),
    ]
    .spacing(spacing::MD)
    .align_y(Alignment::Center)
    .width(Fill)
    .into()
}

/// One filter pill with its count badge.
fn pill<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    active: RunsFilter,
    filter: RunsFilter,
    count: usize,
) -> El<'a> {
    let is_active = active == filter;

    let text_color = if is_active {
        tokens.palette.text
    } else {
        tokens.palette.text_subtle
    };
    let badge_color = if is_active {
        tokens.palette.text_muted
    } else {
        tokens.palette.text_subtle
    };
    let background = if is_active {
        tokens.palette.border_strong
    } else {
        tokens.palette.bg
    };
    let badge_bg = if is_active {
        tokens.palette.border_strong
    } else {
        tokens.palette.surface_2
    };

    let label = tr(locale, filter.label());
    let content = row![
        text(label).size(type_scale::SM).color(text_color),
        container(
            text(count.to_string()).size(type_scale::SM).color(badge_color)
        )
        .padding(Padding {
            top: 2.0,
            right: radii::XS,
            bottom: 2.0,
            left: radii::XS,
        })
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(badge_bg)),
            border: iced::Border {
                radius: radii::FULL.into(),
                ..iced::Border::default()
            },
            ..iced::widget::container::Style::default()
        }),
    ]
    .spacing(radii::SM)
    .align_y(Alignment::Center);

    button(content)
        .padding(Padding {
            top: radii::SM,
            right: spacing::MD,
            bottom: radii::SM,
            left: spacing::MD,
        })
        .style(move |_, _| iced::widget::button::Style {
            background: Some(iced::Background::Color(background)),
            text_color,
            border: iced::Border {
                radius: radii::MD.into(),
                ..iced::Border::default()
            },
            ..iced::widget::button::Style::default()
        })
        .on_press(Message::FilterSelected(filter))
        .into()
}

/// One run row: status dot, rule name, status pill, file name, relative time.
///
/// Every string the row renders is cloned into the widget tree, so the element
/// does not borrow from `run` and the caller's filtered list can be a local.
fn run_row<'a>(tokens: &'a Tokens, state: RunsView<'a>, run: &RunDetail) -> El<'a> {
    let status = RunStatus::parse(&run.summary.status);
    let name = run
        .rule_name
        .clone()
        .unwrap_or_else(|| run.summary.rule_id.clone());
    let file = file_name(run.file_name.as_deref(), run.file_path.as_deref());

    let left = row![
        status_dot::status_dot(tokens, status),
        column![
            row![
                text(name)
                    .size(type_scale::MD)
                    .color(tokens.palette.text),
                pill::status_pill(tokens, status, state.locale),
            ]
            .spacing(radii::SM)
            .align_y(Alignment::Center),
            text(file)
                .size(type_scale::SM)
                .font(crate::theme::mono_font())
                .color(tokens.palette.text_subtle),
        ]
        .spacing(2.0)
        .width(Fill),
    ]
    .spacing(spacing::MD)
    .align_y(Alignment::Center)
    .width(Fill);

    // A failed run gets a retry button inline with the chevron.
    let mut right = row![
        text(relative_time(&run.summary.started_at, state.now))
            .size(type_scale::SM)
            .color(tokens.palette.text_subtle),
    ]
    .spacing(spacing::MD)
    .align_y(Alignment::Center);

    if status == RunStatus::Failed {
        let retrying = state.retrying == Some(run.summary.id.as_str());
        let on_press = if retrying {
            None
        } else {
            Some(Message::RetryRun(run.summary.id.clone()))
        };
        let label = if retrying {
            tr(state.locale, "Retrying…")
        } else {
            tr(state.locale, "Retry")
        };
        right = right.push(buttons::button_widget(
            tokens,
            label,
            buttons::Variant::Primary,
            on_press,
        ));
    }

    right = right.push(
        text("›")
            .size(type_scale::MD)
            .color(tokens.palette.text_subtle),
    );

    let content = row![left, right]
        .spacing(spacing::LG)
        .align_y(Alignment::Center)
        .width(Fill);

    // The row opens the detail modal; the retry button inside it takes the press
    // first because iced dispatches the innermost handler.
    let row_element = mouse_area(card::list_row(tokens, content.into()))
        .on_press(Message::OpenRun(run.summary.id.clone()))
        .interaction(iced::mouse::Interaction::Pointer);

    row_element.into()
}
/// The danger banner above the list.
fn error_banner<'a>(tokens: &'a Tokens, locale: Locale, error: &'a str) -> El<'a> {
    let content = row![
        text(tr(locale, "Failed to load runs:"))
            .size(type_scale::SM)
            .color(tokens.palette.danger),
        text(error.to_string())
            .size(type_scale::SM)
            .color(tokens.palette.danger),
    ]
    .spacing(radii::XS);

    card::banner(tokens, tokens.palette.danger, content.into())
}

/// The centered loading/empty box.
fn placeholder<'a>(tokens: &'a Tokens, message: String) -> El<'a> {
    card::placeholder(
        tokens,
        text(message)
            .size(type_scale::SM)
            .color(tokens.palette.text_subtle)
            .into(),
    )
}

/// The empty state, which names the active filter when one is set.
fn empty_state<'a>(tokens: &'a Tokens, locale: Locale, filter: RunsFilter) -> El<'a> {
    let message = match filter {
        RunsFilter::All => tr(locale, "No runs found."),
        other => format!("{} ({})", tr(locale, "No runs found."), other.label()),
    };
    placeholder(tokens, message)
}
