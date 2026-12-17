//! The Advanced settings pane — ported from
//! `components/settings/panes/AdvancedPane.tsx`.
//!
//! "Clear database" and "Erase Draction" open an in-app confirm dialog whose
//! default button is Cancel; the React app uses `window.confirm`.

use draction_domain::settings::Settings;
use iced::widget::{column, row};
use iced::{Alignment, Fill};

use crate::app::{ConfirmAction, Message, SettingsField};
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, spacing};
use crate::widgets::{El, buttons, settings};

use super::{number_select, row_label, string_select};

/// The display state of the Advanced pane.
pub struct AdvancedView<'a> {
    /// The current settings.
    pub settings: &'a Settings,
    /// Locale for labels.
    pub locale: Locale,
}

/// `LOG_LEVEL_OPTIONS`.
const LOG_LEVEL_OPTIONS: [(&str, &str); 5] = [
    ("trace", "trace"),
    ("debug", "debug"),
    ("info", "info"),
    ("warn", "warn"),
    ("error", "error"),
];

/// `LOG_RETENTION_OPTIONS`.
const LOG_RETENTION_OPTIONS: [(&str, &str); 4] = [
    ("7", "7 days"),
    ("14", "14 days"),
    ("30", "30 days"),
    ("90", "90 days"),
];

/// The log folder the "Open" button targets, as the React pane hardcodes it.
const LOG_FOLDER: &str = "~/Draction/logs";

/// Render the Advanced pane.
pub fn view<'a>(tokens: &'a Tokens, state: AdvancedView<'a>) -> El<'a> {
    let locale = state.locale;
    let settings = state.settings;

    column![
        settings::pane_header(
            tokens,
            tr(locale, "Advanced"),
            Some(tr(
                locale,
                "For power users — most folks should leave these alone.",
            )),
        ),
        storage(tokens, locale, settings),
        logs(tokens, locale, settings),
        reset(tokens, locale),
    ]
    .spacing(0.0)
    .width(Fill)
    .into()
}

/// The Storage section: the three file paths, with Reveal on the database.
fn storage<'a>(tokens: &'a Tokens, locale: Locale, settings: &Settings) -> El<'a> {
    let database_row = row![
        settings::read_only_input(tokens, settings.db_path.clone(), 240.0),
        buttons::button_widget(
            tokens,
            tr(locale, "Reveal"),
            buttons::Variant::Ghost,
            Some(Message::RevealPath(settings.db_path.clone())),
        ),
    ]
    .spacing(spacing::SM)
    .align_y(Alignment::Center);

    let body = column![
        settings::row(
            tokens,
            tr(locale, "Database"),
            Some(tr(locale, "Events, runs and audit trail.")),
            false,
            database_row.into(),
        ),
        settings::row(
            tokens,
            tr(locale, "Rules file"),
            None,
            false,
            settings::read_only_input(tokens, settings.rules_path.clone(), 240.0),
        ),
        settings::row(
            tokens,
            tr(locale, "Workflows file"),
            None,
            true,
            settings::read_only_input(tokens, settings.workflows_path.clone(), 240.0),
        ),
    ]
    .spacing(0.0)
    .width(Fill);

    settings::section(tokens, tr(locale, "Storage"), None, body.into())
}

/// The Logs section: level, retention and the log folder.
fn logs<'a>(tokens: &'a Tokens, locale: Locale, settings: &Settings) -> El<'a> {
    let body = column![
        settings::row(
            tokens,
            tr(locale, "Log level"),
            None,
            false,
            string_select(
                tokens,
                locale,
                &LOG_LEVEL_OPTIONS,
                &settings.log_level,
                SettingsField::LogLevel,
            ),
        ),
        settings::row_with_label(
            tokens,
            row_label(tokens, locale, "log_retention_days", "Persist logs"),
            None,
            false,
            number_select(
                tokens,
                locale,
                &LOG_RETENTION_OPTIONS,
                settings.log_retention_days,
                SettingsField::LogRetentionDays,
            ),
        ),
        settings::row(
            tokens,
            tr(locale, "Open log folder"),
            None,
            true,
            buttons::button_widget(
                tokens,
                tr(locale, "Open"),
                buttons::Variant::Ghost,
                Some(Message::OpenPath(LOG_FOLDER.to_string())),
            ),
        ),
    ]
    .spacing(0.0)
    .width(Fill);

    settings::section(tokens, tr(locale, "Logs"), None, body.into())
}

/// The Reset section: the safe reset plus the two destructive actions.
fn reset<'a>(tokens: &'a Tokens, locale: Locale) -> El<'a> {
    let body = column![
        settings::row(
            tokens,
            tr(locale, "Reset to defaults"),
            Some(tr(
                locale,
                "Restores General, Inbox and Draky panes only.",
            )),
            false,
            buttons::button_widget(
                tokens,
                tr(locale, "Reset"),
                buttons::Variant::Ghost,
                Some(Message::ResetDefaults),
            ),
        ),
        settings::row(
            tokens,
            tr(locale, "Clear database"),
            Some(tr(
                locale,
                "Removes all events, runs and undo history.",
            )),
            false,
            danger_button(
                tokens,
                locale,
                "Clear…",
                ConfirmAction::ClearDatabase,
            ),
        ),
        settings::row(
            tokens,
            tr(locale, "Erase Draction"),
            Some(tr(
                locale,
                "Deletes ~/Draction entirely. Cannot be undone.",
            )),
            true,
            danger_button(tokens, locale, "Erase…", ConfirmAction::EraseRuntime),
        ),
    ]
    .spacing(0.0)
    .width(Fill);

    settings::section(tokens, tr(locale, "Reset"), None, body.into())
}

/// A danger button that opens the confirm dialog instead of acting at once.
fn danger_button<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    label: &'static str,
    action: ConfirmAction,
) -> El<'a> {
    buttons::button_widget(
        tokens,
        tr(locale, label),
        buttons::Variant::Danger,
        Some(Message::ConfirmRequested(action)),
    )
}