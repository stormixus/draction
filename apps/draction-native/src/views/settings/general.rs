//! The General settings pane — ported from
//! `components/settings/panes/GeneralPane.tsx`.

use draction_domain::settings::Settings;
use iced::widget::{Row, Space, column, container, mouse_area};
use iced::{Background, Border, Color, Fill};

use crate::app::{Message, SettingsField};
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, hex, radii};
use crate::widgets::{El, settings};

use super::{row_label, switch_row};

/// The display state of the General pane.
pub struct GeneralView<'a> {
    /// The current settings.
    pub settings: &'a Settings,
    /// Locale for labels.
    pub locale: Locale,
}

/// Accent swatches in sidebar order: value, color.
/// The five accent swatches: the hex value, its colour and the i18n key of the
/// colour name the tooltip shows. The swatch is icon-only, so the tooltip is
/// the only way it can say which accent it is.
const ACCENT_SWATCHES: [(&str, u32, &str); 5] = [
    ("#34d399", 0x34d399, "Emerald"),
    ("#2dd4bf", 0x2dd4bf, "Teal"),
    ("#a78bfa", 0xa78bfa, "Violet"),
    ("#f472b6", 0xf472b6, "Pink"),
    ("#fbbf24", 0xfbbf24, "Amber"),
];

/// Swatch diameter — `h-[22px] w-[22px]`.
const SWATCH: f32 = 22.0;
/// Gap between swatches — `gap-1.5`.
const SWATCH_GAP: f32 = 6.0;

/// Render the General pane.
pub fn view<'a>(tokens: &'a Tokens, state: GeneralView<'a>) -> El<'a> {
    let locale = state.locale;
    let settings = state.settings;

    let startup = settings::section(
        tokens,
        tr(locale, "Startup"),
        None,
        column![
            switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "launch_at_login", "Launch at login"),
                Some("Draction starts when you sign in to your Mac."),
                settings.launch_at_login,
                SettingsField::LaunchAtLogin,
                false,
            ),
            switch_row(
                tokens,
                locale,
                row_label(
                    tokens,
                    locale,
                    "show_draky_on_launch",
                    "Show Draky on launch",
                ),
                Some("The desktop overlay appears immediately."),
                settings.show_draky_on_launch,
                SettingsField::ShowDrakyOnLaunch,
                false,
            ),
            switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "run_minimized", "Run minimized"),
                Some("Hide the dashboard window; only the overlay stays visible."),
                settings.run_minimized,
                SettingsField::RunMinimized,
                true,
            ),
        ]
        .spacing(0.0)
        .width(Fill)
        .into(),
    );

    let appearance = settings::section(
        tokens,
        tr(locale, "Appearance"),
        None,
        column![
            settings::row(
                tokens,
                tr(locale, "Theme"),
                Some(tr(locale, "Soft-Pro light is in preview.")),
                false,
                settings::select(
                    tokens,
                    theme_options(locale),
                    &settings.theme,
                    |value| Message::SettingChanged(SettingsField::Theme(value)),
                ),
            ),
            settings::row(
                tokens,
                tr(locale, "Accent color"),
                Some(tr(locale, "Used by buttons, switches and Draky's glow.")),
                false,
                swatch_row(tokens, &settings.accent_color, locale),
            ),
            switch_row(
                tokens,
                locale,
                row_label(tokens, locale, "reduce_motion", "Reduce motion"),
                Some("Drops Draky's idle bobbing and most transitions."),
                settings.reduce_motion,
                SettingsField::ReduceMotion,
                true,
            ),
        ]
        .spacing(0.0)
        .width(Fill)
        .into(),
    );

    let language_region = settings::section(
        tokens,
        tr(locale, "Language & region"),
        None,
        column![
            settings::row(
                tokens,
                tr(locale, "Display language"),
                None,
                false,
                settings::select(
                    tokens,
                    language_options(),
                    &settings.language,
                    |value| Message::SettingChanged(SettingsField::Language(value)),
                ),
            ),
            settings::row(
                tokens,
                tr(locale, "Date format"),
                None,
                true,
                settings::select(
                    tokens,
                    date_format_options(),
                    &settings.date_format,
                    |value| Message::SettingChanged(SettingsField::DateFormat(value)),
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
            tr(locale, "General"),
            Some(tr(locale, "App-wide preferences.")),
        ),
        startup,
        appearance,
        language_region,
    ]
    .spacing(0.0)
    .width(Fill)
    .into()
}

/// The five accent swatches, `gap-1.5` apart.
fn swatch_row<'a>(tokens: &'a Tokens, current: &str, locale: Locale) -> El<'a> {
    let mut swatches = Row::new().spacing(SWATCH_GAP);
    for (value, color, label) in ACCENT_SWATCHES {
        swatches = swatches.push(swatch(
            tokens,
            value,
            color,
            label,
            locale,
            value == current,
        ));
    }
    swatches.into()
}

/// One accent swatch: 22px round; the selected one carries a 2px white ring,
/// the others a 1px `border-strong` ring. The swatch is icon-only, so it
/// carries a tooltip naming the accent.
fn swatch<'a>(
    tokens: &'a Tokens,
    value: &'static str,
    color: u32,
    label: &'static str,
    locale: Locale,
    selected: bool,
) -> El<'a> {
    let border_color = if selected {
        Color::WHITE
    } else {
        tokens.palette.border_strong
    };
    let border_width = if selected { 2.0 } else { 1.0 };

    let dot = mouse_area(
        container(Space::new().width(SWATCH).height(SWATCH))
            .width(SWATCH)
            .height(SWATCH)
            .style(move |_| iced::widget::container::Style {
                background: Some(Background::Color(hex(color))),
                border: Border {
                    color: border_color,
                    width: border_width,
                    radius: radii::FULL.into(),
                },
                ..iced::widget::container::Style::default()
            }),
    )
    .on_press(Message::SettingChanged(SettingsField::AccentColor(
        value.to_string(),
    )))
    .interaction(iced::mouse::Interaction::Pointer);

    crate::widgets::tooltip_label(tokens, dot.into(), tr(locale, label))
}

/// `THEME_OPTIONS`, labels translated.
fn theme_options(locale: Locale) -> Vec<settings::SelectOption> {
    [
        ("system", "System (Dark)"),
        ("dark", "Dark"),
        ("light", "Light"),
    ]
    .into_iter()
    .map(|(value, label)| settings::SelectOption {
        value: value.to_string(),
        label: tr(locale, label),
    })
    .collect()
}

/// `SUPPORTED_LANGUAGES`: native labels, never translated.
fn language_options() -> Vec<settings::SelectOption> {
    vec![
        settings::SelectOption {
            value: "ko".into(),
            label: "한국어".into(),
        },
        settings::SelectOption {
            value: "en".into(),
            label: "English".into(),
        },
    ]
}

/// `DATE_FORMAT_OPTIONS`: the pattern as its own example date.
fn date_format_options() -> Vec<settings::SelectOption> {
    ["YYYY-MM-DD", "MM/DD/YYYY", "DD/MM/YYYY"]
        .into_iter()
        .map(|value| settings::SelectOption {
            label: match value {
                "YYYY-MM-DD" => "2026-05-04",
                "MM/DD/YYYY" => "05/04/2026",
                _ => "04/05/2026",
            }
            .to_string(),
            value: value.to_string(),
        })
        .collect()
}