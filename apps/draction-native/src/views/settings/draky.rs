//! The Draky settings pane — ported from
//! `components/settings/panes/DrakyPane.tsx`.
//!
//! The hero card shows the animated Draky sprite (step 4-1 frames driven by the
//! step-4 animation engine) instead of the static mark the Lottie-less build
//! used, plus the React "Wave hello" button that drives the preview. Every
//! setting row is ported.

use draction_domain::settings::Settings;
use iced::widget::{column, container, row, slider, text};
use iced::{Alignment, Background, Border, Color, Fill, Padding};

use crate::app::{Message, SettingsField};
use crate::i18n::{Locale, tr};
use crate::overlay::anim::Pose;
use crate::overlay::lottie::AnimationStyle;
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::{El, buttons, draction_sprite, pill, settings, switch};

use super::{row_label, string_select};

/// The display state of the Draky pane.
pub struct DrakyView<'a> {
    /// The current settings.
    pub settings: &'a Settings,
    /// Locale for labels.
    pub locale: Locale,
    /// The animated preview pose for the hero card.
    pub pose: Pose,
    /// The Draky "Animation style" (step 8-3), from the native app's own
    /// `ui_state.json`.
    pub animation_style: AnimationStyle,
    /// The rendered Lottie frame for the hero card, when the Smooth style is
    /// active and a valid Lottie loaded (step 8-3).
    pub lottie_frame: Option<&'a (Vec<u8>, u32, u32)>,
}

/// `DRAKY_PERSONALITY_OPTIONS`.
const PERSONALITY_OPTIONS: [(&str, &str); 3] = [
    ("friendly", "Friendly (default)"),
    ("professional", "Professional"),
    ("silent", "Silent"),
];

/// The sprite frame — `h-[168px] w-[168px]`.
const SPRITE_BOX: f32 = 168.0;
/// The sprite inside the frame — React's `DrakySprite size={150}`.
const SPRITE_SIZE: f32 = 150.0;
/// The size track — `w-[120px]`.
const TRACK_WIDTH: f32 = 120.0;
/// The thumb — `h-3 w-3`.
const THUMB_RADIUS: f32 = 6.0;

/// Render the Draky pane.
pub fn view<'a>(tokens: &'a Tokens, state: DrakyView<'a>) -> El<'a> {
    let locale = state.locale;
    let settings = state.settings;

    column![
        settings::pane_header(
            // The React pane does not translate its title.
            tokens,
            "Draky".to_string(),
            Some(tr(
                locale,
                "Your desktop fairy. Tune how she looks, where she lives and how chatty she is.",
            )),
        ),
        hero(tokens, locale, state.pose, state.lottie_frame),
        presence(tokens, locale, settings),
        animation(tokens, locale, state.animation_style),
        personality(tokens, locale, settings),
        file_reactions(tokens, locale, settings),
    ]
    .spacing(0.0)
    .width(Fill)
    .into()
}

/// The Animation section (step 8-3): the "Animation style" option and a
/// "Reload" button that re-reads a Lottie override file from the base dir.
fn animation<'a>(tokens: &'a Tokens, locale: Locale, style: AnimationStyle) -> El<'a> {
    let options = vec![
        settings::SelectOption {
            value: "smooth".to_string(),
            label: tr(locale, "Smooth (Lottie)"),
        },
        settings::SelectOption {
            value: "classic".to_string(),
            label: tr(locale, "Classic (sprites)"),
        },
    ];
    let current = match style {
        AnimationStyle::Smooth => "smooth",
        AnimationStyle::Classic => "classic",
    };
    let select = settings::select(tokens, options, current, |value| {
        Message::AnimationStyleChanged(if value == "classic" {
            AnimationStyle::Classic
        } else {
            AnimationStyle::Smooth
        })
    });
    let reload = buttons::button_widget(
        tokens,
        tr(locale, "Reload"),
        buttons::Variant::Ghost,
        Some(Message::DrakyReloadLottie),
    );
    let control: El<'a> = row![select, reload]
        .spacing(spacing::SM)
        .align_y(Alignment::Center)
        .into();

    settings::section(
        tokens,
        tr(locale, "Animation"),
        None,
        column![settings::row_with_label(
            tokens,
            text(tr(locale, "Animation style"))
                .size(type_scale::MD)
                .color(tokens.palette.text)
                .into(),
            Some(tr(
                locale,
                "Smooth plays the Lottie animation; Classic uses the sprite frames. Reload re-reads an override file.",
            )),
            true,
            control,
        )]
        .spacing(0.0)
        .width(Fill)
        .into(),
    )
}

/// The hero card: animated sprite frame, heading, chip, description and the
/// wave/reset buttons. `mb-6 flex gap-[18px] rounded-xl border border-border p-[18px]`.
fn hero<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    pose: Pose,
    lottie_frame: Option<&'a (Vec<u8>, u32, u32)>,
) -> El<'a> {
    // The animated sprite replaces the static mark; the frame keeps its tinted
    // box and centers the sprite. With a Lottie frame (step 8-3) the hero shows
    // that frame instead.
    let frame = match lottie_frame {
        Some(f) => draction_sprite::lottie_hero_frame(tokens, f, SPRITE_SIZE, SPRITE_BOX),
        None => draction_sprite::hero_frame(tokens, &pose, SPRITE_SIZE, SPRITE_BOX),
    };

    let heading = row![
        text("Draky")
            .size(type_scale::LG)
            .color(tokens.palette.text),
        pill::tinted_chip(tokens, tr(locale, "Idle · awake"), tokens.palette.draky),
    ]
    .spacing(spacing::SM)
    .align_y(Alignment::Center);

    let description = text(tr(
        locale,
        "A tiny teal dragon that lives at the corner of your screen. Drop files onto her — she eats them, sorts them, and burps a little log.",
    ))
    .size(type_scale::MD)
    .color(tokens.palette.text_muted)
    .wrapping(iced::widget::text::Wrapping::WordOrGlyph);

    // React's "Wave hello" uses the default `Btn`; the iced buttons widget has
    // no default variant, so it shares the ghost style with "Reset position".
    let buttons_row: El<'a> = row![
        buttons::button_widget(
            tokens,
            tr(locale, "Wave hello"),
            buttons::Variant::Ghost,
            Some(Message::DrakyWave),
        ),
        buttons::button_widget(
            tokens,
            tr(locale, "Reset position"),
            buttons::Variant::Ghost,
            Some(Message::DrakyPositionReset),
        ),
    ]
    .spacing(spacing::SM)
    .align_y(Alignment::Center)
    .into();

    let info = column![heading, description, buttons_row]
        .spacing(spacing::SM)
        .width(Fill);

    let card = container(
        row![frame, info]
            .spacing(18.0)
            .align_y(Alignment::Center)
            .width(Fill),
    )
    .padding(18.0)
    .width(Fill)
    .style(move |_| iced::widget::container::Style {
        background: Some(Background::Color(tokens.palette.surface)),
        border: Border {
            color: tokens.palette.border,
            width: 1.0,
            radius: radii::XL.into(),
        },
        ..iced::widget::container::Style::default()
    });

    // `mb-6`.
    container(card)
        .width(Fill)
        .padding(Padding {
            top: 0.0,
            right: 0.0,
            bottom: 24.0,
            left: 0.0,
        })
        .into()
}

/// The Presence section, including the S/M/L size slider.
fn presence<'a>(tokens: &'a Tokens, locale: Locale, settings: &Settings) -> El<'a> {
    settings::section(
        tokens,
        tr(locale, "Presence"),
        None,
        column![
            draky_switch_row(
                tokens,
                locale,
                row_label(
                    tokens,
                    locale,
                    "draky_overlay_visible",
                    "Show overlay",
                ),
                Some("Hide Draky entirely; ingests still work via menu bar."),
                settings.draky_overlay_visible,
                SettingsField::DrakyOverlayVisible,
                false,
            ),
            draky_switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "draky_always_on_top", "Always on top"),
                None,
                settings.draky_always_on_top,
                SettingsField::DrakyAlwaysOnTop,
                false,
            ),
            draky_switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "draky_snap_to_corner", "Snap to corner"),
                Some("Lock Draky to whichever corner you drag her to."),
                settings.draky_snap_to_corner,
                SettingsField::DrakySnapToCorner,
                false,
            ),
            size_row(tokens, locale, &settings.draky_size),
        ]
        .spacing(0.0)
        .width(Fill)
        .into(),
    )
}

/// The Personality section.
fn personality<'a>(tokens: &'a Tokens, locale: Locale, settings: &Settings) -> El<'a> {
    settings::section(
        tokens,
        tr(locale, "Personality"),
        None,
        column![
            settings::row_with_label(
                tokens,
                row_label(tokens, locale, "draky_personality", "Voice"),
                Some(tr(locale, "How chatty Draky's toasts and tooltips are.")),
                false,
                string_select(
                    tokens,
                    locale,
                    &PERSONALITY_OPTIONS,
                    &settings.draky_personality,
                    SettingsField::DrakyPersonality,
                ),
            ),
            draky_switch_row(
                tokens,
                locale,
                row_label(
                    tokens,
                    locale,
                    "draky_burp_on_success",
                    "Burp on success",
                ),
                Some("The cute exhale animation after eating files."),
                settings.draky_burp_on_success,
                SettingsField::DrakyBurpOnSuccess,
                false,
            ),
            draky_switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "draky_idle_behaviors", "Idle behaviors"),
                Some("Yawn, stretch, look at the cursor when bored."),
                settings.draky_idle_behaviors,
                SettingsField::DrakyIdleBehaviors,
                true,
            ),
        ]
        .spacing(0.0)
        .width(Fill)
        .into(),
    )
}

/// The File reactions section.
fn file_reactions<'a>(tokens: &'a Tokens, locale: Locale, settings: &Settings) -> El<'a> {
    settings::section(
        tokens,
        tr(locale, "File reactions"),
        None,
        column![draky_switch_row(
            tokens,
            locale,
            row_label(
                tokens,
                locale,
                "draky_file_type_munch",
                "Show file-type munch",
            ),
            Some("Different chew animation per common type."),
            settings.draky_file_type_munch,
            SettingsField::DrakyFileTypeMunch,
            true,
        )]
        .spacing(0.0)
        .width(Fill)
        .into(),
    )
}

/// A row whose switch is Draky-tinted, matching the React
/// `data-[state=checked]:bg-draky` class.
///
/// `label` is the caller-built label — pass it through [`row_label`] so the
/// "Not active yet" chip appears.
fn draky_switch_row<'a>(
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
        switch::tinted(
            tokens,
            value,
            Some(Message::SettingChanged(make(!value))),
            tokens.palette.draky,
        ),
    )
}

/// The Size row: an `S` label, a three-stop slider and an `L` label.
///
/// The React control snaps to 33% / 66% / 100%; the iced slider does the same
/// with a step of 1 over `0..=2`.
fn size_row<'a>(tokens: &'a Tokens, locale: Locale, current: &str) -> El<'a> {
    let index: u32 = match current {
        "small" => 0,
        "large" => 2,
        _ => 1,
    };

    // The annotation pins the slider's `Theme`/`Renderer` so `.into()` knows
    // which `Element` to build.
    let track: El = slider(0..=2u32, index, |value| {
        Message::SettingChanged(SettingsField::DrakySize(
            size_from_index(value).to_string(),
        ))
    })
    .width(TRACK_WIDTH)
    .step(1u32)
    .style(move |_: &iced::Theme, _: iced::widget::slider::Status| {
        iced::widget::slider::Style {
            rail: iced::widget::slider::Rail {
                // The filled part comes first, the rest second.
                backgrounds: (
                    Background::Color(tokens.palette.draky),
                    Background::Color(tokens.palette.surface_2),
                ),
                width: 4.0,
                border: Border {
                    radius: radii::FULL.into(),
                    ..Border::default()
                },
            },
            handle: iced::widget::slider::Handle {
                shape: iced::widget::slider::HandleShape::Circle {
                    radius: THUMB_RADIUS,
                },
                background: Background::Color(Color::WHITE),
                border_width: 0.0,
                border_color: Color::WHITE,
            },
        }
    })
    .into();

    settings::row_with_label(
        tokens,
        row_label(tokens, locale, "draky_size", "Size"),
        Some(tr(
            locale,
            "Affects the overlay window only — not the dashboard preview.",
        )),
        true,
        row![
            text("S")
                .size(type_scale::XS)
                .color(tokens.palette.text_subtle),
            track,
            text("L")
                .size(type_scale::XS)
                .color(tokens.palette.text_subtle),
        ]
        .spacing(spacing::SM)
        .align_y(Alignment::Center)
        .into(),
    )
}

/// The settings value behind a slider index.
fn size_from_index(index: u32) -> &'static str {
    match index {
        0 => "small",
        2 => "large",
        _ => "medium",
    }
}