//! View modules for each pane.

use iced::widget::{row, text};

use crate::theme::{Tokens, radii, type_scale};
use crate::widgets::{El, card};

pub mod confirm_run;
pub mod run_detail;
pub mod runs;
pub mod rules;
pub mod settings;

#[cfg(test)]
mod runs_perf_tests;
#[cfg(test)]
mod runs_tests;

/// The danger banner above the runs/rules list: the translated prefix plus the
/// error text, in the React `rounded-lg border border-danger/40 bg-danger/10`
/// style. The prefix is translated at the call site so the i18n scan sees it.
pub(crate) fn error_banner<'a>(
    tokens: &'a Tokens,
    prefix: String,
    error: &str,
) -> El<'a> {
    let content = row![
        text(prefix)
            .size(type_scale::SM)
            .color(tokens.palette.danger),
        text(error.to_string())
            .size(type_scale::SM)
            .color(tokens.palette.danger),
    ]
    .spacing(radii::XS);

    card::banner(tokens, tokens.palette.danger, content.into())
}
