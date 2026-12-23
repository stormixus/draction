//! Settings panes, ported from `components/settings/panes/*`.

pub mod about;
pub mod advanced;
pub mod connections;
pub mod draky;
pub mod general;
pub mod inbox;
pub mod rules_behavior;
pub mod safety;

use iced::widget::{Row, text};
use iced::Alignment;

use crate::app::{Message, SettingsField};
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, spacing, type_scale};
use crate::widgets::{El, pill, settings, switch};

/// Settings fields that the iced app stores and shows but does not act on yet.
///
/// Single source of truth for the "Not active yet" chips: every row whose
/// field is listed carries a muted chip next to its label. The checklist
/// section "Existing React controls that have no backend effect" mirrors it.
///
/// Fields with a real effect are deliberately absent: `theme`, `accent_color`,
/// `language` and `date_format` (General), `undo_window_seconds` and
/// `undo_history_depth` (Inbox) and `log_level` (Advanced) all change the
/// running app (step 3-6). `delete_source_after_ingest`, `conflict_resolution`
/// and `date_subfolders` are applied by the core ingest
/// (`crates/draction-app-core/src/lib.rs`), and step 6-2 added `inbox_location`
/// (the ingest root, with a fallback and an error event), `match_policy`,
/// `concurrency` and `auto_retry` (`crates/draction-app-core/src/ingest.rs`).
/// The three Safety fields — `allowed_path_scopes`, `allowed_dangerous_nodes`
/// and `require_confirmation_for` — are enforced by the core safety gate and
/// the confirm-before-run queue (steps 7-1/7-2).
/// The eight `draky_*` fields, the two toast toggles and `show_draky_on_launch`
/// act on the overlay window and its drop behavior (steps 4-3/4-4), and
/// `reduce_motion` now has an animated surface to act on. `launch_at_login`
/// writes or removes the macOS LaunchAgent and `run_minimized` controls the
/// main window at start and on toggle (step 5-3). `max_file_size_mb` is read by
/// ingest but has no iced control. `openclaw_paired` and `pairing_code` have no
/// row of their own: the status chip and the disabled pairing button with its
/// "Pairing is not available yet" hint already tell the truth.
pub const INERT_FIELDS: &[&str] = &[
    // Inbox — everything except the undo limits and the fields the core
    // ingest applies.
    "inbox_size_limit_gb",
    "auto_archive_days",
    // Rules behavior — the engine ignores all of it except the two toast
    // toggles, which the overlay and the main window now honour, and the
    // four fields the core ingest applies (step 6-2).
    "unmatched_files_policy",
    "node_failure_policy",
    "keep_partial_artifacts",
    "notification_sound",
    // Connections — the API bind and the bridge are fixed.
    "api_bind_address",
    "openclaw_auto_suggest_rules",
    "openclaw_send_file_metadata",
    // Advanced — logs are not persisted per the setting.
    "log_retention_days",
];

/// Whether `field` (a `Settings` field name) is stored but has no effect yet.
pub fn is_inert(field: &str) -> bool {
    INERT_FIELDS.contains(&field)
}

/// The muted "Not active yet" chip, when `field` is in [`INERT_FIELDS`].
pub fn inert_chip<'a>(tokens: &'a Tokens, locale: Locale, field: &str) -> Option<El<'a>> {
    is_inert(field).then(|| pill::muted_chip(tokens, tr(locale, "Not active yet")))
}

/// A row label with the "Not active yet" chip when `field` is inert.
///
/// `label` is the English source string and goes through `tr`.
pub fn row_label<'a>(tokens: &'a Tokens, locale: Locale, field: &str, label: &str) -> El<'a> {
    label_with_chip(
        tokens,
        locale,
        field,
        text(tr(locale, label))
            .size(type_scale::MD)
            .color(tokens.palette.text)
            .into(),
    )
}

/// Append the "Not active yet" chip to a caller-built label when `field` is
/// inert, for the rows whose label is not a single translated string (the
/// Safety pane's mono paths and node names).
pub fn label_with_chip<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    field: &str,
    label: El<'a>,
) -> El<'a> {
    let mut row = Row::new()
        .spacing(spacing::SM)
        .align_y(Alignment::Center);
    row = row.push(label);
    if let Some(chip) = inert_chip(tokens, locale, field) {
        row = row.push(chip);
    }
    row.into()
}

/// A dropdown bound to a string settings field.
///
/// `pairs` are `(value, label)`; the label goes through `tr`, so a label the
/// Korean table does not know falls back to English exactly like the React
/// `translate()`.
pub fn string_select<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    pairs: &[(&str, &str)],
    current: &str,
    field: fn(String) -> SettingsField,
) -> El<'a> {
    settings::select(
        tokens,
        translated_options(locale, pairs),
        current,
        move |value| Message::SettingChanged(field(value)),
    )
}

/// A dropdown bound to a numeric settings field.
///
/// The option values are the numbers as strings, matching the React
/// `String(settings.field)`. An unparseable value keeps `current` rather than
/// writing a number the validation would reject.
pub fn number_select<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    pairs: &[(&str, &str)],
    current: u32,
    field: fn(u32) -> SettingsField,
) -> El<'a> {
    settings::select(
        tokens,
        translated_options(locale, pairs),
        &current.to_string(),
        move |value| Message::SettingChanged(field(value.parse().unwrap_or(current))),
    )
}

/// A row whose control is a switch.
///
/// `label` is the caller-built label — pass it through [`row_label`] so the
/// "Not active yet" chip appears when the field is inert.
pub fn switch_row<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    label: El<'a>,
    hint: Option<&'static str>,
    value: bool,
    make: fn(bool) -> SettingsField,
    last: bool,
) -> El<'a> {
    settings::row_with_label(
        tokens,
        label,
        hint.map(|hint| tr(locale, hint)),
        last,
        switch::switch(
            tokens,
            value,
            Some(Message::SettingChanged(make(!value))),
        ),
    )
}

/// `(value, label)` pairs with translated labels.
fn translated_options(locale: Locale, pairs: &[(&str, &str)]) -> Vec<settings::SelectOption> {
    pairs
        .iter()
        .map(|(value, label)| settings::SelectOption {
            value: (*value).to_string(),
            label: tr(locale, label),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use draction_domain::settings::Settings;

    use super::*;
    use crate::app::DEFAULT_SCOPE_DRAFT;
    use crate::theme::Tokens;

    /// Every pane builds its widget tree from the default settings without
    /// panicking, in both locales.
    ///
    /// Building an `Element` needs no renderer, so this catches the mistakes
    /// that only show up at view time — a bad index, an empty option list, a
    /// missing translation — without booting iced.
    #[test]
    fn every_pane_builds_its_tree() {
        let tokens = Tokens::default();

        for locale in [Locale::En, Locale::Ko] {
            let settings = Settings::default();

            let _: El = general::view(
                &tokens,
                general::GeneralView {
                    settings: &settings,
                    locale,
                },
            );
            let _: El = inbox::view(
                &tokens,
                inbox::InboxView {
                    settings: &settings,
                    locale,
                },
            );
            let _: El = rules_behavior::view(
                &tokens,
                rules_behavior::RulesBehaviorView {
                    settings: &settings,
                    locale,
                },
            );
            let _: El = draky::view(
                &tokens,
                draky::DrakyView {
                    settings: &settings,
                    locale,
                    pose: crate::overlay::anim::static_pose(crate::overlay::anim::State::Idle),
                    animation_style: crate::overlay::lottie::AnimationStyle::default(),
                    lottie_frame: None,
                },
            );
            let _: El = safety::view(
                &tokens,
                safety::SafetyView {
                    settings: &settings,
                    locale,
                    scope_draft: DEFAULT_SCOPE_DRAFT,
                },
            );
            let _: El = connections::view(
                &tokens,
                connections::ConnectionsView {
                    settings: &settings,
                    locale,
                    api_port: 9400,
                    token: Some("abcdef0123456789abcdef0123456789"),
                },
            );
            let _: El = advanced::view(
                &tokens,
                advanced::AdvancedView {
                    settings: &settings,
                    locale,
                },
            );
            let _: El = about::view(
                &tokens,
                about::AboutView {
                    locale,
                    pose: crate::overlay::anim::static_pose(crate::overlay::anim::State::Wave),
                    lottie_frame: None,
                    update: &crate::update_check::Status::default(),
                },
            );
        }
    }

    /// The Safety pane also builds with an empty scope list and with a long
    /// one, so the row loop has no off-by-one at either end.
    #[test]
    fn the_safety_pane_builds_with_any_scope_count() {
        let tokens = Tokens::default();

        for count in [0usize, 1, 5] {
            let settings = Settings {
                allowed_path_scopes: (0..count)
                    .map(|index| format!("/scope/{index}"))
                    .collect(),
                ..Settings::default()
            };

            let _: El = safety::view(
                &tokens,
                safety::SafetyView {
                    settings: &settings,
                    locale: Locale::Ko,
                    scope_draft: DEFAULT_SCOPE_DRAFT,
                },
            );
        }
    }

    /// The Inbox and Rules behavior fields the core ingest applies must not
    /// carry the "Not active yet" chip: `ingest` reads `conflict_resolution`
    /// and `date_subfolders`, `delete_source_after_ingest` turns the ingest
    /// into a verified move (`crates/draction-app-core/src/lib.rs`), and step
    /// 6-2 added `inbox_location`, `match_policy`, `concurrency` and
    /// `auto_retry` (`crates/draction-app-core/src/ingest.rs`).
    #[test]
    fn the_ingest_fields_are_not_inert() {
        for field in [
            "delete_source_after_ingest",
            "conflict_resolution",
            "date_subfolders",
            "inbox_location",
            "match_policy",
            "concurrency",
            "auto_retry",
        ] {
            assert!(!is_inert(field), "{field} is applied by the core ingest");
        }
    }

    /// The inert list drives the chips: the fields that got a real effect are
    /// absent, the stored-but-inert ones are present, and no field is listed
    /// twice.
    #[test]
    fn the_inert_list_matches_what_the_app_acts_on() {
        for field in [
            "theme",
            "accent_color",
            "language",
            "date_format",
            "undo_window_seconds",
            "undo_history_depth",
            "log_level",
            // The overlay window and its drop behavior (steps 4-3/4-4).
            "show_draky_on_launch",
            "draky_overlay_visible",
            "draky_always_on_top",
            "draky_snap_to_corner",
            "draky_size",
            "draky_personality",
            "draky_burp_on_success",
            "draky_idle_behaviors",
            "draky_file_type_munch",
            "toast_on_success",
            "toast_on_failure",
            "reduce_motion",
            // Window behavior and the login item (step 5-3).
            "launch_at_login",
            "run_minimized",
            // The core ingest (step 6-2).
            "inbox_location",
            "match_policy",
            "concurrency",
            "auto_retry",
            // The Safety settings (steps 7-1/7-2).
            "allowed_path_scopes",
            "allowed_dangerous_nodes",
            "require_confirmation_for",
        ] {
            assert!(!is_inert(field), "{field} has a real effect");
        }
        for field in [
            "inbox_size_limit_gb",
            "unmatched_files_policy",
            "api_bind_address",
            "log_retention_days",
        ] {
            assert!(is_inert(field), "{field} is stored but inert");
        }

        let mut sorted = INERT_FIELDS.to_vec();
        let before = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), before, "INERT_FIELDS has duplicates");
    }

    /// The Connections pane builds without a token yet, so the mask falls
    /// back to "No token" instead of panicking.
    #[test]
    fn the_connections_pane_builds_without_a_token() {
        let tokens = Tokens::default();
        let settings = Settings::default();

        let _: El = connections::view(
            &tokens,
            connections::ConnectionsView {
                settings: &settings,
                locale: Locale::Ko,
                api_port: 9400,
                token: None,
            },
        );
    }
}