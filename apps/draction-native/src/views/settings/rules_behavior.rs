//! The Rules behavior settings pane — ported from
//! `components/settings/panes/RulesBehaviorPane.tsx`.

use draction_domain::settings::Settings;
use iced::widget::column;
use iced::Fill;

use crate::app::SettingsField;
use crate::i18n::{Locale, tr};
use crate::theme::Tokens;
use crate::widgets::El;

use super::{number_select, row_label, string_select, switch_row};
use crate::widgets::settings;

/// The display state of the Rules behavior pane.
pub struct RulesBehaviorView<'a> {
    /// The current settings.
    pub settings: &'a Settings,
    /// Locale for labels.
    pub locale: Locale,
}

/// `MATCH_POLICY_OPTIONS`.
const MATCH_POLICY_OPTIONS: [(&str, &str); 2] = [
    ("first_match", "First-match wins"),
    ("all_matches", "All matches"),
];

/// `CONCURRENCY_OPTIONS`.
const CONCURRENCY_OPTIONS: [(&str, &str); 3] = [
    ("1", "Serial (1 worker)"),
    ("2", "Parallel (2 workers)"),
    ("4", "Parallel (4 workers)"),
];

/// `UNMATCHED_OPTIONS`.
const UNMATCHED_OPTIONS: [(&str, &str); 3] = [
    ("keep_inbox", "Keep in Inbox"),
    ("flag_only", "Flag only"),
    ("archive", "Archive"),
];

/// `FAILURE_OPTIONS`.
const FAILURE_OPTIONS: [(&str, &str); 2] = [
    ("fail_fast", "Fail-fast (default)"),
    ("continue", "Continue workflow"),
];

/// `SOUND_OPTIONS`.
const SOUND_OPTIONS: [(&str, &str); 3] = [
    ("off", "Off"),
    ("soft", "Soft chime"),
    ("draky", "Draky chirp"),
];

/// Render the Rules behavior pane.
pub fn view<'a>(tokens: &'a Tokens, state: RulesBehaviorView<'a>) -> El<'a> {
    let locale = state.locale;
    let settings = state.settings;

    let matching = settings::section(
        tokens,
        tr(locale, "Matching"),
        None,
        column![
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "match_policy", "Match policy"),
                Some(tr(locale, "Choose how many matching rules run for each file.")),
                false,
                string_select(
                    tokens,
                    locale,
                    &MATCH_POLICY_OPTIONS,
                    &settings.match_policy,
                    SettingsField::MatchPolicy,
                ),
            ),
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "concurrency", "Concurrency"),
                Some(tr(locale, "How many files are processed at the same time.")),
                false,
                number_select(
                    tokens,
                    locale,
                    &CONCURRENCY_OPTIONS,
                    settings.concurrency,
                    SettingsField::Concurrency,
                ),
            ),
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "unmatched_files_policy", "Unmatched files"),
                Some(tr(locale, "Files that don't match any rule.")),
                true,
                string_select(
                    tokens,
                    locale,
                    &UNMATCHED_OPTIONS,
                    &settings.unmatched_files_policy,
                    SettingsField::UnmatchedFilesPolicy,
                ),
            ),
        ]
        .spacing(0.0)
        .width(Fill)
        .into(),
    );

    let execution = settings::section(
        tokens,
        tr(locale, "Workflow execution"),
        None,
        column![
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "node_failure_policy", "On node failure"),
                Some(tr(locale, "Stop workflow at the first failed node.")),
                false,
                string_select(
                    tokens,
                    locale,
                    &FAILURE_OPTIONS,
                    &settings.node_failure_policy,
                    SettingsField::NodeFailurePolicy,
                ),
            ),
            switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "auto_retry", "Auto retry"),
                Some("Retry a failed run once, automatically."),
                settings.auto_retry,
                SettingsField::AutoRetry,
                false,
            ),
            switch_row(
                tokens,
                locale,
                row_label(
                    tokens,
                    locale,
                    "keep_partial_artifacts",
                    "Keep partial artifacts",
                ),
                Some("Files produced before the failure are preserved."),
                settings.keep_partial_artifacts,
                SettingsField::KeepPartialArtifacts,
                true,
            ),
        ]
        .spacing(0.0)
        .width(Fill)
        .into(),
    );

    let notifications = settings::section(
        tokens,
        tr(locale, "Notifications"),
        None,
        column![
            switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "toast_on_success", "Toast on success"),
                None,
                settings.toast_on_success,
                SettingsField::ToastOnSuccess,
                false,
            ),
            switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "toast_on_failure", "Toast on failure"),
                None,
                settings.toast_on_failure,
                SettingsField::ToastOnFailure,
                false,
            ),
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "notification_sound", "Sound"),
                None,
                true,
                string_select(
                    tokens,
                    locale,
                    &SOUND_OPTIONS,
                    &settings.notification_sound,
                    SettingsField::NotificationSound,
                ),
            ),
        ]
        .spacing(0.0)
        .width(Fill)
        .into(),
    );

    column![
        settings::pane_header(
            tokens,
            tr(locale, "Rules behavior"),
            Some(tr(
                locale,
                "How Draction picks and runs rules on incoming files.",
            )),
        ),
        matching,
        execution,
        notifications,
    ]
    .spacing(0.0)
    .width(Fill)
    .into()
}