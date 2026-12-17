//! The About settings pane — ported from
//! `components/settings/panes/AboutPane.tsx`.
//!
//! Two deliberate deviations, recorded in the step-3 progress file: the
//! `DrakySprite` Lottie animation has no iced asset, so the hero holds a
//! static Draky mark, and "Check for updates" says this build has no update
//! channel instead of claiming the app is up to date.

use iced::widget::{Space, column, container, row, text};
use iced::{Alignment, Background, Border, Fill};

use crate::app::Message;
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::{El, buttons, settings};

/// The app version, from the crate manifest.
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The iced version the shell is built on, in place of the React "Tauri" row.
const ICED_VERSION: &str = "0.14";
/// The database schema the React pane reports.
const SCHEMA: &str = "v3 (2026-04-12)";

/// The sprite frame — `DrakySprite size={110}`.
const SPRITE_BOX: f32 = 110.0;
/// The static mark standing in for the sprite.
const SPRITE_MARK: f32 = 44.0;

/// The display state of the About pane.
pub struct AboutView {
    /// Locale for labels.
    pub locale: Locale,
}

/// Render the About pane.
pub fn view<'a>(tokens: &'a Tokens, state: AboutView) -> El<'a> {
    let locale = state.locale;

    // The margin below the hero card, the same gap the Draky pane's hero
    // leaves before its first section; without it the System heading sits
    // against the card.
    let hero = container(hero(tokens, locale))
        .width(Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: 0.0,
            bottom: 24.0,
            left: 0.0,
        });

    column![
        settings::pane_header(tokens, tr(locale, "About"), None),
        hero,
        system(tokens, locale),
    ]
    .spacing(0.0)
    .width(Fill)
    .into()
}

/// The hero card: sprite frame, version heading, description and buttons.
/// `mb-4 flex items-center gap-[18px] rounded-xl border border-border bg-surface p-5`.
fn hero<'a>(tokens: &'a Tokens, locale: Locale) -> El<'a> {
    // iced has no Lottie asset, so the frame holds a static Draky mark, the
    // same stand-in the Draky pane's hero uses.
    let mark = container(Space::new().width(SPRITE_MARK).height(SPRITE_MARK))
        .width(SPRITE_MARK)
        .height(SPRITE_MARK)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(tokens.palette.draky)),
            border: Border {
                radius: radii::FULL.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        });

    // Align, not `center_x`/`center_y`: the latter overwrite the fixed box
    // with `Fill` and the frame would eat half the card.
    let frame = container(mark)
        .width(SPRITE_BOX)
        .height(SPRITE_BOX)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(tokens.palette.tint(
                tokens.palette.draky,
                0.12,
            ))),
            border: Border {
                radius: 14.0.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        });

    let heading = row![
        text("Draction")
            .size(type_scale::LG)
            .color(tokens.palette.text),
        text(format!("v{VERSION}"))
            .size(type_scale::SM)
            .color(tokens.palette.text_subtle),
    ]
    .spacing(spacing::XS)
    .align_y(Alignment::Center);

    let description = text(tr(
        locale,
        "A tiny, magical fairy living on your desktop. She happily munches your files and magically organizes them into folders. Made with love and a lot of caffeine.",
    ))
    .size(type_scale::MD)
    .color(tokens.palette.text_muted)
    .wrapping(iced::widget::text::Wrapping::WordOrGlyph);

    let buttons_row: El<'a> = row![
        buttons::button_widget(
            tokens,
            tr(locale, "Check for updates"),
            buttons::Variant::Primary,
            Some(Message::CheckUpdates),
        ),
        buttons::button_widget(
            tokens,
            tr(locale, "Release notes"),
            buttons::Variant::Ghost,
            Some(Message::ShowReleaseNotes),
        ),
        buttons::button_widget(
            tokens,
            tr(locale, "View on GitHub →"),
            buttons::Variant::Ghost,
            Some(Message::ViewOnGitHub),
        ),
    ]
    .spacing(spacing::SM)
    .align_y(Alignment::Center)
    .into();

    let info = column![heading, description, buttons_row]
        .spacing(spacing::SM)
        .width(Fill);

    container(row![frame, info].spacing(18.0).align_y(Alignment::Center).width(Fill))
        // `p-5`; the `mb-4` margin lives outside the card, below.
        .padding(20.0)
        .width(Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(tokens.palette.surface)),
            border: Border {
                color: tokens.palette.border,
                width: 1.0,
                radius: radii::XL.into(),
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// The System section: engine, iced and database schema versions.
fn system<'a>(tokens: &'a Tokens, locale: Locale) -> El<'a> {
    let body = column![
        version_row(tokens, tr(locale, "Engine"), format!("draction-engine {VERSION}"), false),
        version_row(tokens, "iced", ICED_VERSION.to_string(), false),
        version_row(tokens, tr(locale, "Database schema"), SCHEMA.to_string(), true),
    ]
    .spacing(0.0)
    .width(Fill);

    settings::section(tokens, tr(locale, "System"), None, body.into())
}

/// One version row: a mono, subtle value with no control.
fn version_row<'a>(
    tokens: &'a Tokens,
    label: impl Into<String>,
    value: String,
    last: bool,
) -> El<'a> {
    settings::row(
        tokens,
        label.into(),
        None,
        last,
        text(value)
            .size(type_scale::SM)
            .font(crate::theme::mono_font())
            .color(tokens.palette.text_subtle)
            .into(),
    )
}