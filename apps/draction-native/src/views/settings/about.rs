//! The About settings pane — ported from
//! `components/settings/panes/AboutPane.tsx`.
//!
//! Two deliberate deviations, recorded in the step-3 progress file: the hero
//! shows the animated Draky sprite (step 4-1 frames, step-4 engine) where React
//! shows a Lottie `DrakySprite`, and "Check for updates" asks GitHub
//! Releases and links to the release page; it does not download anything.

use iced::widget::{column, container, row, text};
use iced::{Alignment, Background, Border, Fill};

use crate::app::Message;
use crate::i18n::{Locale, tr};
use crate::overlay::anim::Pose;
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::{El, buttons, draction_sprite, settings};

/// The app version, from the crate manifest.
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The iced version the shell is built on, in place of the React "Tauri" row.
const ICED_VERSION: &str = "0.14";
/// The database schema the React pane reports.
const SCHEMA: &str = "v3 (2026-04-12)";

/// The sprite frame — the iced hero keeps a fixed box where React has none.
const SPRITE_BOX: f32 = 110.0;
/// The sprite inside the frame, sized to leave the tinted box visible.
const SPRITE_SIZE: f32 = 96.0;

/// The display state of the About pane.
pub struct AboutView<'a> {
    /// Locale for labels.
    pub locale: Locale,
    /// The animated preview pose for the hero card.
    pub pose: Pose,
    /// The rendered Lottie frame for the hero card, when the Smooth style is
    /// active and a valid Lottie loaded (step 8-3).
    pub lottie_frame: Option<&'a (Vec<u8>, u32, u32)>,
    /// The update check status.
    pub update: &'a crate::update_check::Status,
}

/// Render the About pane.
pub fn view<'a>(tokens: &'a Tokens, state: AboutView<'a>) -> El<'a> {
    let locale = state.locale;

    // The margin below the hero card, the same gap the Draky pane's hero
    // leaves before its first section; without it the System heading sits
    // against the card.
    let hero = container(hero(tokens, locale, state.pose, state.lottie_frame, state.update))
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

/// The hero card: animated sprite frame, version heading, description and
/// buttons. `mb-4 flex items-center gap-[18px] rounded-xl border border-border bg-surface p-5`.
fn hero<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    pose: Pose,
    lottie_frame: Option<&'a (Vec<u8>, u32, u32)>,
    update: &'a crate::update_check::Status,
) -> El<'a> {
    // The animated sprite replaces the static mark; the frame keeps its tinted
    // box and centers the sprite. With a Lottie frame (step 8-3) the hero shows
    // that frame instead.
    let frame = match lottie_frame {
        Some(f) => draction_sprite::lottie_hero_frame(tokens, f, SPRITE_SIZE, SPRITE_BOX),
        None => draction_sprite::hero_frame(tokens, &pose, SPRITE_SIZE, SPRITE_BOX),
    };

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

    let update_message = match update {
        crate::update_check::Status::Idle => Some(Message::CheckUpdates),
        crate::update_check::Status::Checking => None,
        crate::update_check::Status::Available(release) => {
            Some(Message::OpenReleasePage(release.url.clone()))
        }
    };

    let update_label = match update {
        crate::update_check::Status::Idle => tr(locale, "Check for updates"),
        crate::update_check::Status::Checking => tr(locale, "Checking…"),
        crate::update_check::Status::Available(_) => tr(locale, "Open release page"),
    };

    let buttons_row: El<'a> = row![
        buttons::button_widget(
            tokens,
            update_label,
            buttons::Variant::Primary,
            update_message,
        ),
        // With a known new version the primary button opens it, so checking
        // again gets its own button.
        matches!(update, crate::update_check::Status::Available(_)).then(|| {
            buttons::button_widget(
                tokens,
                tr(locale, "Check for updates"),
                buttons::Variant::Ghost,
                Some(Message::CheckUpdates),
            )
        }),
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

    let available_line: Option<El<'a>> = match update {
        crate::update_check::Status::Available(release) => Some(
            row![
                text(tr(locale, "A new version is available"))
                    .size(type_scale::SM)
                    .color(tokens.palette.text_muted),
                text(format!(" v{}", release.version))
                    .size(type_scale::SM)
                    .color(tokens.accent),
            ]
            .spacing(spacing::XS)
            .into(),
        ),
        _ => None,
    };

    let info = column![heading, description, buttons_row]
        .spacing(spacing::SM)
        .width(Fill);

    let info_with_update = match available_line {
        Some(line) => column![info, line].spacing(spacing::XS).width(Fill),
        None => info,
    };

    container(row![frame, info_with_update].spacing(18.0).align_y(Alignment::Center).width(Fill))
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