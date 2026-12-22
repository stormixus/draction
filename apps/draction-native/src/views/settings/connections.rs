//! The Connections settings pane — ported from
//! `components/settings/panes/ConnectionsPane.tsx`.
//!
//! The pairing "Approve incoming" button is disabled with a hint: the iced
//! app has no pairing backend yet, and a dead button would be a fake.

use draction_domain::settings::Settings;
use iced::widget::{canvas, column, container, row, text};
use iced::{Alignment, Color, Fill, Point, Size};

use crate::app::{Message, SettingsField};
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, spacing, type_scale};
use crate::widgets::{El, buttons, pill, settings};

/// The display state of the Connections pane.
pub struct ConnectionsView<'a> {
    /// The current settings.
    pub settings: &'a Settings,
    /// Locale for labels.
    pub locale: Locale,
    /// The port the API actually listens on, from the runtime.
    pub api_port: u16,
    /// The current bearer token, masked for display.
    pub token: Option<&'a str>,
}

/// The QR placeholder: 96×96px, `rounded-lg`.
const QR_BOX: f32 = 96.0;
/// One checkerboard cell — the 12px tile of the React gradient, halved.
const QR_CELL: f32 = 6.0;

/// `maskToken`: the first six characters, ten dots, the last four.
///
/// An empty token reads "No token", exactly like the React helper.
pub fn mask_token(token: &str) -> String {
    if token.is_empty() {
        return "No token".to_string();
    }
    let head: String = token.chars().take(6).collect();
    let tail: String = token
        .chars()
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("{head}··········{tail}")
}

/// Render the Connections pane.
pub fn view<'a>(tokens: &'a Tokens, state: ConnectionsView<'a>) -> El<'a> {
    let locale = state.locale;
    let settings = state.settings;

    column![
        settings::pane_header(
            tokens,
            tr(locale, "Connections"),
            Some(tr(
                locale,
                "Local services that can talk to Draction.",
            )),
        ),
        local_api(tokens, state),
        openclaw_bridge(tokens, locale, settings),
        pairing(tokens, locale, settings),
    ]
    .spacing(0.0)
    .width(Fill)
    .into()
}

/// The Local API section: port, bind address and the bearer token.
fn local_api<'a>(tokens: &'a Tokens, state: ConnectionsView<'a>) -> El<'a> {
    let locale = state.locale;
    let settings = state.settings;

    let token_row = row![
        settings::read_only_input(
            tokens,
            mask_token(state.token.unwrap_or_default()),
            200.0,
        ),
        buttons::button_widget(
            tokens,
            tr(locale, "Rotate"),
            buttons::Variant::Ghost,
            Some(Message::RotateToken),
        ),
    ]
    .spacing(spacing::SM)
    .align_y(Alignment::Center);

    let body = column![
        settings::row(
            tokens,
            tr(locale, "HTTP port"),
            None,
            false,
            settings::read_only_input(tokens, state.api_port.to_string(), 100.0),
        ),
        settings::row_with_label(
            tokens,
            super::row_label(tokens, locale, "api_bind_address", "Bind address"),
            Some(tr(
                locale,
                "Localhost only — never exposed to the network.",
            )),
            false,
            settings::text_input(
                tokens,
                &settings.api_bind_address,
                140.0,
                Message::TextCommit,
                |value| Message::TextChanged(SettingsField::ApiBindAddress(value)),
            ),
        ),
        settings::row(
            tokens,
            tr(locale, "Bearer token"),
            Some(tr(
                locale,
                "Required for OpenClaw and other clients.",
            )),
            true,
            token_row.into(),
        ),
    ]
    .spacing(0.0)
    .width(Fill);

    settings::section(tokens, tr(locale, "Local API"), None, body.into())
}

/// The OpenClaw bridge section: status chip and the two switches.
fn openclaw_bridge<'a>(tokens: &'a Tokens, locale: Locale, settings: &Settings) -> El<'a> {
    let status = if settings.openclaw_paired {
        pill::tinted_chip(tokens, tr(locale, "Connected"), tokens.accent)
    } else {
        pill::tinted_chip(tokens, tr(locale, "Not connected"), tokens.palette.warning)
    };

    let body = column![
        settings::row(tokens, tr(locale, "Status"), None, false, status),
        super::switch_row(
            tokens,
            locale,
            super::row_label(
                tokens,
                locale,
                "openclaw_auto_suggest_rules",
                "Auto-suggest rules",
            ),
            Some("Draky asks 'always do this?' after each ingest."),
            settings.openclaw_auto_suggest_rules,
            SettingsField::OpenclawAutoSuggestRules,
            false,
        ),
        super::switch_row(
            tokens,
            locale,
            super::row_label(
                tokens,
                locale,
                "openclaw_send_file_metadata",
                "Send file metadata",
            ),
            Some("Filename, size, mime — never file contents."),
            settings.openclaw_send_file_metadata,
            SettingsField::OpenclawSendFileMetadata,
            true,
        ),
    ]
    .spacing(0.0)
    .width(Fill);

    settings::section(
        tokens,
        tr(locale, "OpenClaw bridge"),
        Some(tr(locale, "The optional AI peer that suggests rules.")),
        body.into(),
    )
}

/// The Pairing section: the QR placeholder, the heading and the code row.
fn pairing<'a>(tokens: &'a Tokens, locale: Locale, settings: &Settings) -> El<'a> {
    // The pairing backend does not exist yet, so the approve button stays
    // inert and the hint says why.
    let approve = buttons::button_widget(
        tokens,
        tr(locale, "Approve incoming"),
        buttons::Variant::Primary,
        None,
    );

    let code_row: El<'a> = row![
        settings::text_input(
            tokens,
            &settings.pairing_code,
            140.0,
            Message::TextCommit,
            |value| Message::TextChanged(SettingsField::PairingCode(value)),
        ),
        approve,
    ]
    .spacing(spacing::SM)
    .align_y(Alignment::Center)
    .into();

    let info = column![
        text(tr(locale, "Pair OpenClaw"))
            .size(type_scale::MD)
            .color(tokens.palette.text),
        text(tr(
            locale,
            "Scan from OpenClaw's \"Add bridge\" screen, or enter the code manually. Pairing approval is required from this device.",
        ))
        .size(type_scale::SM)
        .color(tokens.palette.text_muted)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        code_row,
        text(tr(locale, "Pairing is not available yet"))
            .size(11.5)
            .color(tokens.palette.text_subtle),
    ]
    .spacing(spacing::SM)
    .width(Fill);

    // `flex items-center gap-[18px] p-[18px]`.
    let body = container(
        row![qr_placeholder(), info]
            .spacing(18.0)
            .align_y(Alignment::Center)
            .width(Fill),
    )
    .padding(18.0)
    .width(Fill);

    settings::section(tokens, tr(locale, "Pairing"), None, body.into())
}

/// The 96×96 QR placeholder: the React `repeating-conic-gradient(#000 0 25%,
/// #fff 0 50%)` at 12px tiles, which is a 6px black/white checker. iced has
/// no conic gradient, so a canvas draws the same checker; the square corners
/// are the one place the stand-in differs from `rounded-lg`.
fn qr_placeholder() -> El<'static> {
    container(canvas(Checkerboard))
        .width(QR_BOX)
        .height(QR_BOX)
        .into()
}

/// The checkerboard canvas program.
struct Checkerboard;

impl canvas::Program<Message> for Checkerboard {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry<iced::Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let cols = (bounds.size().width / QR_CELL).ceil() as usize;
        let rows = (bounds.size().height / QR_CELL).ceil() as usize;

        for row in 0..rows {
            for col in 0..cols {
                let color = if (row + col) % 2 == 0 {
                    Color::BLACK
                } else {
                    Color::WHITE
                };
                frame.fill(
                    &canvas::Path::rectangle(
                        Point::new(col as f32 * QR_CELL, row as f32 * QR_CELL),
                        Size::new(QR_CELL, QR_CELL),
                    ),
                    color,
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_token_keeps_the_head_and_the_tail() {
        assert_eq!(
            mask_token("abcdefghij1234"),
            "abcdef··········1234"
        );
    }

    #[test]
    fn mask_token_of_an_empty_token_says_so() {
        assert_eq!(mask_token(""), "No token");
    }

    #[test]
    fn mask_token_of_a_short_token_overlaps_like_the_react_slice() {
        // `slice(0, 6)` and `slice(-4)` of an 8-char token share characters.
        assert_eq!(mask_token("abcdefgh"), "abcdef··········efgh");
    }
}