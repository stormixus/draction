//! The Inbox settings pane — ported from
//! `components/settings/panes/InboxPane.tsx`.

use draction_domain::settings::Settings;
use iced::widget::column;
use iced::Fill;

use crate::app::{Message, SettingsField};
use crate::i18n::{Locale, tr};
use crate::theme::Tokens;
use crate::widgets::El;

use super::{number_select, row_label, string_select, switch_row};
use crate::widgets::settings;

/// The display state of the Inbox pane.
pub struct InboxView<'a> {
    /// The current settings.
    pub settings: &'a Settings,
    /// Locale for labels.
    pub locale: Locale,
}

/// `CONFLICT_OPTIONS`.
const CONFLICT_OPTIONS: [(&str, &str); 4] = [
    ("append_timestamp", "Append timestamp"),
    ("rename", "Rename with counter"),
    ("overwrite", "Overwrite"),
    ("skip", "Skip"),
];

/// `SIZE_LIMIT_OPTIONS`.
const SIZE_LIMIT_OPTIONS: [(&str, &str); 4] = [
    ("5", "5 GB"),
    ("10", "10 GB"),
    ("25", "25 GB"),
    ("50", "50 GB"),
];

/// `ARCHIVE_OPTIONS`.
const ARCHIVE_OPTIONS: [(&str, &str); 4] = [
    ("7", "7 days"),
    ("30", "30 days"),
    ("90", "90 days"),
    ("0", "Off"),
];

/// `UNDO_WINDOW_OPTIONS`.
const UNDO_WINDOW_OPTIONS: [(&str, &str); 4] = [
    ("10", "10 seconds"),
    ("30", "30 seconds"),
    ("60", "60 seconds"),
    ("120", "2 minutes"),
];

/// `UNDO_DEPTH_OPTIONS`.
const UNDO_DEPTH_OPTIONS: [(&str, &str); 4] = [
    ("3", "3 events"),
    ("5", "5 events"),
    ("10", "10 events"),
    ("25", "25 events"),
];

/// Render the Inbox pane.
pub fn view<'a>(tokens: &'a Tokens, state: InboxView<'a>) -> El<'a> {
    let locale = state.locale;
    let settings = state.settings;

    let folder = settings::section(
        tokens,
        tr(locale, "Inbox folder"),
        None,
        column![
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "inbox_location", "Location"),
                Some(tr(locale, "Files are organized by date inside this folder.")),
                false,
                settings::text_input(
                    tokens,
                    &settings.inbox_location,
                    260.0,
                    Message::TextCommit,
                    |value| Message::TextChanged(SettingsField::InboxLocation(value)),
                ),
            ),
            settings::row_with_label(
                tokens,
                row_label(
                    tokens,
                    locale,
                    "delete_source_after_ingest",
                    "On drop",
                ),
                // With Move selected the hint must say what the core ingest
                // actually does: the source goes away only once the inbox
                // copy hashes identically.
                Some(if settings.delete_source_after_ingest {
                    tr(locale, "The original is deleted after the copy is verified.")
                } else {
                    tr(
                        locale,
                        "'Move' takes the original off your desktop. 'Copy' leaves it.",
                    )
                }),
                false,
                settings::segmented(
                    tokens,
                    vec![
                        (
                            tr(locale, "Move"),
                            settings.delete_source_after_ingest,
                            Message::SettingChanged(
                                SettingsField::DeleteSourceAfterIngest(true),
                            ),
                        ),
                        (
                            tr(locale, "Copy"),
                            !settings.delete_source_after_ingest,
                            Message::SettingChanged(
                                SettingsField::DeleteSourceAfterIngest(false),
                            ),
                        ),
                    ],
                ),
            ),
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "conflict_resolution", "Conflict resolution"),
                Some(tr(locale, "When a file with the same name already exists.")),
                false,
                string_select(
                    tokens,
                    locale,
                    &CONFLICT_OPTIONS,
                    &settings.conflict_resolution,
                    SettingsField::ConflictResolution,
                ),
            ),
            switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "date_subfolders", "Date subfolders"),
                Some("Group ingested files into YYYY-MM-DD folders."),
                settings.date_subfolders,
                SettingsField::DateSubfolders,
                true,
            ),
        ]
        .spacing(0.0)
        .width(Fill)
        .into(),
    );

    let capacity = settings::section(
        tokens,
        tr(locale, "Capacity"),
        None,
        column![
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "inbox_size_limit_gb", "Inbox size limit"),
                Some(tr(locale, "Older files are flagged but not deleted.")),
                false,
                number_select(
                    tokens,
                    locale,
                    &SIZE_LIMIT_OPTIONS,
                    settings.inbox_size_limit_gb,
                    SettingsField::InboxSizeLimitGb,
                ),
            ),
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "auto_archive_days", "Auto-archive"),
                Some(tr(
                    locale,
                    "Move processed files into ~/Draction/Archive after…",
                )),
                true,
                number_select(
                    tokens,
                    locale,
                    &ARCHIVE_OPTIONS,
                    settings.auto_archive_days,
                    SettingsField::AutoArchiveDays,
                ),
            ),
        ]
        .spacing(0.0)
        .width(Fill)
        .into(),
    );

    let undo = settings::section(
        tokens,
        tr(locale, "Undo"),
        None,
        column![
            settings::row(
                tokens,
                tr(locale, "Undo window"),
                Some(tr(locale, "Time to 'oops' and restore a dropped file.")),
                false,
                number_select(
                    tokens,
                    locale,
                    &UNDO_WINDOW_OPTIONS,
                    settings.undo_window_seconds,
                    SettingsField::UndoWindowSeconds,
                ),
            ),
            settings::row(
                tokens,
                tr(locale, "Undo history depth"),
                Some(tr(
                    locale,
                    "Number of recent ingests Draky remembers.",
                )),
                true,
                number_select(
                    tokens,
                    locale,
                    &UNDO_DEPTH_OPTIONS,
                    settings.undo_history_depth,
                    SettingsField::UndoHistoryDepth,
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
            tr(locale, "Inbox"),
            Some(tr(
                locale,
                "Where dropped files land before workflows pick them up.",
            )),
        ),
        folder,
        capacity,
        undo,
    ]
    .spacing(0.0)
    .width(Fill)
    .into()
}