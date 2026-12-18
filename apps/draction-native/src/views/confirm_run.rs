//! The confirm-before-run modal (step 7-2): what will happen, the rule name and
//! the paths or the file count, with Cancel and Run.
//!
//! The backdrop, the close button and Escape are the Cancel (they route through
//! `Message::CloseDialog`, which declines the front confirmation). Enter never
//! approves: iced 0.14 buttons are not keyboard-focusable, so no key reaches
//! the Run button.

use draction_app_core::{ConfirmationKind, PendingConfirmation};
use iced::widget::{Space, row, text};
use iced::{Alignment, Fill};

use crate::app::Message;
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, mono_font, spacing, type_scale};
use crate::widgets::{El, buttons, dialog};

/// Render the modal for the front confirmation.
pub fn view<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    confirmation: &'a PendingConfirmation,
) -> El<'a> {
    let mut dialog = dialog::Dialog::new(tokens, tr(locale, "Confirmation needed"))
        .close_label(tr(locale, "Close"));

    match confirmation.kind {
        ConfirmationKind::SystemFolders => {
            dialog = dialog.push(body_text(
                tokens,
                tr(
                    locale,
                    "A rule would write to a system folder. Nothing is written until you confirm.",
                ),
            ));
            if let Some(rule) = &confirmation.rule_name {
                dialog = dialog.push(rule_line(tokens, locale, rule));
            }
            for path in &confirmation.paths {
                dialog = dialog.push(path_line(tokens, path));
            }
        }
        ConfirmationKind::BatchIngest => {
            let count = confirmation.file_count.unwrap_or(0);
            dialog = dialog.push(body_text(
                tokens,
                tr(locale, "This drop has {count} files. Ingest all of them?")
                    .replace("{count}", &count.to_string()),
            ));
        }
    }

    // Cancel and Run, right-aligned with Cancel first, as the other dialogs.
    let buttons = row![
        Space::new().width(Fill),
        buttons::button_widget(
            tokens,
            tr(locale, "Cancel"),
            buttons::Variant::Ghost,
            Some(Message::AnswerConfirmation {
                id: confirmation.id.clone(),
                approved: false,
            }),
        ),
        buttons::button_widget(
            tokens,
            tr(locale, "Run"),
            buttons::Variant::Primary,
            Some(Message::AnswerConfirmation {
                id: confirmation.id.clone(),
                approved: true,
            }),
        ),
    ]
    .spacing(spacing::SM)
    .align_y(Alignment::Center)
    .width(Fill);
    dialog = dialog.push(buttons.into());

    dialog.into_element()
}

/// The wrapped description line.
fn body_text<'a>(tokens: &'a Tokens, message: String) -> El<'a> {
    text(message)
        .size(type_scale::SM)
        .color(tokens.palette.text)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .into()
}

/// The rule name, with a subtle "Rule" label.
fn rule_line<'a>(tokens: &'a Tokens, locale: Locale, rule: &str) -> El<'a> {
    row![
        text(tr(locale, "Rule"))
            .size(type_scale::SM)
            .color(tokens.palette.text_subtle),
        text(rule.to_string())
            .size(type_scale::SM)
            .color(tokens.palette.text),
    ]
    .spacing(spacing::SM)
    .align_y(Alignment::Center)
    .into()
}

/// One system-folder path, in mono.
fn path_line<'a>(tokens: &'a Tokens, path: &str) -> El<'a> {
    text(path.to_string())
        .size(type_scale::SM)
        .font(mono_font())
        .color(tokens.palette.text_muted)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Tokens;

    fn confirmation(kind: ConfirmationKind) -> PendingConfirmation {
        PendingConfirmation {
            id: "confirm_1".to_string(),
            kind,
            rule_name: Some("TXT -> Work".to_string()),
            paths: vec!["/usr/local".to_string()],
            file_count: Some(101),
        }
    }

    /// The modal builds for both kinds in both locales.
    #[test]
    fn the_modal_builds_for_both_kinds_and_locales() {
        let tokens = Tokens::default();
        for kind in [ConfirmationKind::SystemFolders, ConfirmationKind::BatchIngest] {
            for locale in [Locale::En, Locale::Ko] {
                let confirmation = confirmation(kind);
                let _: El = view(&tokens, locale, &confirmation);
            }
        }
    }
}
