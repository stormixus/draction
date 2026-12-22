//! The run detail modal — ported from `RunDetail` in `RunsPanel.tsx`.

use draction_app_core::RunDetail;
use iced::widget::{Space, column, row, text};
use iced::{Alignment, Fill};

use crate::app::Message;
use crate::format::{duration, format_time};
use crate::i18n::{Locale, tr};
use crate::safety_reason;
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::{El, buttons, dialog, pill};
use crate::widgets::pill::RunStatus;

/// One `{ label, value }` card in the 2-column grid.
///
/// Both strings are owned: `text()` copies them into the widget tree, so the
/// element does not borrow from the caller's stack.
fn id_card<'a>(tokens: &'a Tokens, label: String, value: String) -> El<'a> {
    let content = column![
        text(label)
            .size(type_scale::SM)
            .color(tokens.palette.text_subtle),
        text(value)
            .size(type_scale::SM)
            .font(crate::theme::mono_font())
            .color(tokens.palette.text)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(2.0);

    crate::widgets::card::surface_card(tokens, content.into())
}

/// Render the modal for `run`.
///
/// `date_format` is the General pane's date pattern, applied to the Started
/// and Finished timestamps.
pub fn view<'a>(
    tokens: &'a Tokens,
    run: &'a RunDetail,
    locale: Locale,
    retrying: bool,
    date_format: &str,
) -> El<'a> {
    let status = RunStatus::parse(&run.summary.status);

    // The header's status pill already names the failure; a separate
    // "Run failed" line would only repeat it.
    let mut dialog = dialog::Dialog::new(tokens, tr(locale, "Run Detail"))
        .header_slot(pill::status_marker(tokens, status, locale))
        .close_label(tr(locale, "Close"));

    // Four ID cards in two rows of two. Explicit rows (not `grid::Grid`) keep
    // each card at its content height; the grid stretched the cells to fill.
    let ids = column![
        row![
            id_card(tokens, tr(locale, "Run ID"), run.summary.id.clone()),
            id_card(
                tokens,
                tr(locale, "Event ID"),
                run.summary.event_id.clone()
            ),
        ]
        .spacing(spacing::SM),
        row![
            id_card(tokens, tr(locale, "Rule ID"), run.summary.rule_id.clone()),
            id_card(
                tokens,
                tr(locale, "Workflow ID"),
                run.summary.workflow_id.clone()
            ),
        ]
        .spacing(spacing::SM),
    ]
    .spacing(spacing::SM);
    dialog = dialog.push(ids.into());

    // Started / Finished / Duration. Finished only appears once the run ended.
    let mut times: Vec<El<'a>> = vec![id_card(
        tokens,
        tr(locale, "Started"),
        format_time(&run.summary.started_at, date_format),
    )];

    if let Some(finished) = &run.summary.finished_at {
        times.push(id_card(
            tokens,
            tr(locale, "Finished"),
            format_time(finished, date_format),
        ));
    }

    times.push(id_card(
        tokens,
        tr(locale, "Duration"),
        duration(
            &run.summary.started_at,
            run.summary.finished_at.as_deref(),
            chrono::Utc::now(),
            locale,
        ),
    ));

    // Started / Finished / Duration in one row, at content height.
    let times = iced::widget::Row::with_children(times).spacing(spacing::SM);
    dialog = dialog.push(times.into());

    // File path, when the event recorded one.
    if let Some(path) = &run.file_path {
        dialog = dialog.push(id_card(tokens, tr(locale, "File"), path.clone()));
    }

    // Error section.
    if let Some(error) = run.summary.error_json.as_deref() {
        dialog = dialog.push(error_section(tokens, locale, error));
    }

    // Artifacts section. The parsed list is bound outside the `if` so it
    // outlives the element that borrows it.
    let artifacts = artifacts_of(run.summary.artifacts_json.as_deref());
    if let Some(artifacts) = artifacts.as_ref().filter(|a| !a.is_empty()) {
        dialog = dialog.push(artifacts_section(tokens, locale, artifacts));
    }

    // Retry, mirroring the button on the failed row.
    if status == RunStatus::Failed {
        dialog = dialog.push(retry_button(tokens, locale, run, retrying));
    }

    dialog.into_element()
}

/// The retry button, disabled while the request is in flight.
fn retry_button<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    run: &RunDetail,
    retrying: bool,
) -> El<'a> {
    let label: String = if retrying {
        tr(locale, "Retrying…")
    } else {
        tr(locale, "Retry")
    };
    let on_press = if retrying {
        None
    } else {
        Some(Message::RetryRun(run.summary.id.clone()))
    };

    // Right-aligned so it reads as a dialog action, not another data card.
    // The primary style matches the retry button on the failed run row:
    // retrying is the safe, expected action here, not a destructive one.
    row![
        Space::new().width(Fill),
        buttons::button_widget(tokens, label, buttons::Variant::Primary, on_press),
    ]
    .width(Fill)
    .align_y(Alignment::Center)
    .into()
}

/// The danger box holding the run's error payload.
///
/// A safety- or confirmation-blocked run shows a localized reason built from
/// the error `code`/`kind`/`subject` (step 7-2), never the raw JSON or an
/// English message in a Korean UI; a path-scope block also offers the
/// "Open Safety settings" button. Any other error keeps its message.
fn error_section<'a>(tokens: &'a Tokens, locale: Locale, error_json: &str) -> El<'a> {
    let value: serde_json::Value = serde_json::from_str(error_json).unwrap_or_default();
    let code = value.get("code").and_then(|c| c.as_str());
    let kind = value.get("kind").and_then(|k| k.as_str());
    let subject = value.get("subject").and_then(|s| s.as_str());

    let reason = safety_reason::localized_reason(locale, code, kind, subject)
        .unwrap_or_else(|| pretty_error(error_json));

    let mut content = column![
        text(tr(locale, "Error"))
            .size(type_scale::SM)
            .color(tokens.palette.danger),
        text(reason)
            .size(type_scale::SM)
            .color(tokens.palette.danger)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(radii::XS);

    // A path-scope block is fixed in the Safety pane, so offer a shortcut.
    if safety_reason::opens_safety_settings(code, kind) {
        content = content.push(
            row![
                Space::new().width(Fill),
                buttons::button_widget(
                    tokens,
                    tr(locale, "Open Safety settings"),
                    buttons::Variant::Ghost,
                    Some(Message::OpenSafetySettings),
                ),
            ]
            .width(Fill)
            .align_y(Alignment::Center),
        );
    }

    crate::widgets::card::banner(tokens, tokens.palette.danger, content.into())
}

/// Render an error payload: the `message` field when present, else the raw text.
///
/// The React app stringifies the parsed JSON; showing the message first is
/// friendlier and still shows everything the payload carries.
fn pretty_error(raw: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return raw.to_string();
    };

    if let Some(message) = value.get("message").and_then(|m| m.as_str()) {
        return message.to_string();
    }

    serde_json::to_string_pretty(&value).unwrap_or_else(|_| raw.to_string())
}

/// One artifact row: a kind chip plus its path or URL.
fn artifact_row<'a>(tokens: &'a Tokens, kind: String, location: String) -> El<'a> {
    row![
        pill::kind_chip(tokens, kind.clone()),
        text(location)
            .size(type_scale::SM)
            .font(crate::theme::mono_font())
            .color(tokens.palette.text_muted)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(radii::SM)
    .align_y(Alignment::Center)
    .into()
}

/// Parse the artifacts array, ignoring a malformed payload.
fn artifacts_of(raw: Option<&str>) -> Option<Vec<(String, String)>> {
    let raw = raw?;
    let parsed: Vec<serde_json::Value> = serde_json::from_str(raw).ok()?;

    Some(
        parsed
            .iter()
            .map(|entry| {
                let kind = entry
                    .get("kind")
                    .and_then(|k| k.as_str())
                    .unwrap_or("file")
                    .to_string();
                let location = entry
                    .get("path")
                    .and_then(|p| p.as_str())
                    .or_else(|| entry.get("url").and_then(|u| u.as_str()))
                    .unwrap_or("—")
                    .to_string();
                (kind, location)
            })
            .collect(),
    )
}

/// The artifacts list with its heading.
fn artifacts_section<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    artifacts: &[(String, String)],
) -> El<'a> {
    let mut list = column![
        text(tr(locale, "Artifacts"))
            .size(type_scale::SM)
            .color(tokens.palette.text_subtle),
    ]
    .spacing(radii::SM);

    for (kind, location) in artifacts {
        list = list.push(artifact_row(tokens, kind.clone(), location.clone()));
    }

    column![Space::new().height(0), list].spacing(radii::SM).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_error_prefers_the_message_field() {
        let raw = r#"{"code":"WORKFLOW_ERROR","message":"move failed","retryable":false}"#;
        assert_eq!(pretty_error(raw), "move failed");
    }

    #[test]
    fn pretty_error_falls_back_to_the_pretty_json() {
        let pretty = pretty_error(r#"{"code":"X"}"#);
        assert!(pretty.contains("\"code\""), "{pretty}");
        assert!(pretty.contains('X'), "{pretty}");
    }

    #[test]
    fn pretty_error_passes_plain_text_through() {
        assert_eq!(pretty_error("disk on fire"), "disk on fire");
    }

    #[test]
    fn artifacts_read_kind_path_and_url() {
        let raw = r#"[
            {"kind":"file","path":"/out/a.pdf","url":null},
            {"kind":"link","path":null,"url":"https://example.com"}
        ]"#;
        let parsed = artifacts_of(Some(raw)).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0], ("file".to_string(), "/out/a.pdf".to_string()));
        assert_eq!(
            parsed[1],
            ("link".to_string(), "https://example.com".to_string())
        );
    }

    #[test]
    fn artifacts_default_the_kind_and_the_missing_location() {
        let parsed = artifacts_of(Some(r#"[{}]"#)).unwrap();
        assert_eq!(parsed[0], ("file".to_string(), "—".to_string()));
    }

    #[test]
    fn artifacts_ignore_malformed_and_absent_payloads() {
        assert!(artifacts_of(None).is_none());
        assert!(artifacts_of(Some("not json")).is_none());
        assert!(artifacts_of(Some("[]")).unwrap().is_empty());
    }

    /// A safety-blocked run's detail builds in both locales: the error section
    /// shows the localized reason and the path-scope block offers the Safety
    /// shortcut (step 7-2).
    #[test]
    fn a_blocked_run_detail_builds_with_the_localized_reason() {
        let tokens = Tokens::default();
        let run = RunDetail {
            summary: draction_app_core::RunSummary {
                id: "run_1".to_string(),
                event_id: "evt_1".to_string(),
                rule_id: "rule_1".to_string(),
                workflow_id: "wf_1".to_string(),
                status: "failed".to_string(),
                started_at: "2026-05-04T13:45:00Z".to_string(),
                finished_at: None,
                error_json: Some(
                    r#"{"code":"SAFETY_BLOCKED","kind":"path_scope","subject":"/usr/local/bin","message":"raw english","retryable":false}"#
                        .to_string(),
                ),
                artifacts_json: None,
            },
            file_name: Some("a.txt".to_string()),
            file_path: None,
            rule_name: Some("rule".to_string()),
        };
        for locale in [Locale::En, Locale::Ko] {
            let _: El = view(&tokens, &run, locale, false, "YYYY-MM-DD");
        }
    }
}
