//! Sidebar navigation rows — ported from `components/settings/NavItem.tsx`.

use std::sync::LazyLock;

use iced::widget::{button, container, image, row, text};
use iced::{Alignment, Border, ContentFit, Padding};

use crate::app::Message;
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::El;

/// The Draky head (cropped from the idle frame) on the brand square. Built once:
/// a fresh `image::Handle` gets a unique id, so rebuilding it per frame would
/// re-decode the PNG every time the sidebar renders.
static HEAD_BYTES: &[u8] = include_bytes!("../../assets/draky_head.png");
static HEAD_HANDLE: LazyLock<iced::widget::image::Handle> =
    LazyLock::new(|| iced::widget::image::Handle::from_bytes(HEAD_BYTES));

/// Which pane the sidebar selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    /// The Runs list.
    #[default]
    Runs,
    /// The Rules list.
    Rules,
    /// General settings.
    General,
    /// Inbox settings.
    Inbox,
    /// Rules behavior settings.
    RulesBehavior,
    /// Draky settings.
    Draky,
    /// Connections settings.
    Connections,
    /// Safety settings.
    Safety,
    /// Advanced settings.
    Advanced,
    /// About settings.
    About,
}

impl Pane {
    /// The dashboard panes, in sidebar order.
    pub const DASHBOARD: [Self; 2] = [Self::Runs, Self::Rules];

    /// The settings panes, in sidebar order.
    pub const SETTINGS: [Self; 8] = [
        Self::General,
        Self::Inbox,
        Self::RulesBehavior,
        Self::Draky,
        Self::Connections,
        Self::Safety,
        Self::Advanced,
        Self::About,
    ];

    /// Every pane in sidebar order: the dashboard group, then the settings.
    pub const ALL: [Self; 10] = [
        Self::Runs,
        Self::Rules,
        Self::General,
        Self::Inbox,
        Self::RulesBehavior,
        Self::Draky,
        Self::Connections,
        Self::Safety,
        Self::Advanced,
        Self::About,
    ];

    /// The pane `Cmd+<digit>` selects, where `digit` is 1-based.
    ///
    /// The sidebar has ten panes but the shortcut has nine digits, so the
    /// mapping covers the first nine in sidebar order and About has no number.
    pub fn from_shortcut_digit(digit: usize) -> Option<Self> {
        match digit {
            1..=9 => Self::ALL.get(digit - 1).copied(),
            _ => None,
        }
    }

    /// The English label, which the i18n table translates.
    pub fn label(self) -> &'static str {
        match self {
            Self::Runs => "Runs",
            Self::Rules => "Rules",
            Self::General => "General",
            Self::Inbox => "Inbox",
            Self::RulesBehavior => "Rules behavior",
            Self::Draky => "Draky",
            Self::Connections => "Connections",
            Self::Safety => "Safety",
            Self::Advanced => "Advanced",
            Self::About => "About",
        }
    }

    /// The badge the Connections row carries.
    pub fn badge(self) -> Option<&'static str> {
        match self {
            Self::Connections => Some("OpenClaw"),
            _ => None,
        }
    }

    /// The Draky row tints its icon with the Draky teal, not the accent.
    pub fn is_draky(self) -> bool {
        matches!(self, Self::Draky)
    }
}

/// One sidebar row.
///
/// Active rows get `bg-surface-2 text-text`; inactive rows stay transparent and
/// use the muted text color, matching the React `NavItem`.
pub fn nav_item<'a>(tokens: &'a Tokens, pane: Pane, active: Pane, locale: crate::i18n::Locale) -> El<'a> {
    let is_active = pane == active;
    let icon_color = if is_active {
        if pane.is_draky() {
            tokens.palette.draky
        } else {
            tokens.accent
        }
    } else {
        tokens.palette.text_subtle
    };

    // The 18x18 icon slot holds the 16x16 SVG glyph ported from the React
    // `icons.tsx`, centered in the slot as the React `NavItem` does.
    let icon = crate::widgets::icons::for_pane(pane, icon_color);

    let mut content = row![
        container(icon)
            .width(18)
            .height(18)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
        text(crate::i18n::tr(locale, pane.label())).size(type_scale::MD),
    ]
    .spacing(spacing::SM)
    .width(iced::Fill);

    if let Some(badge) = pane.badge() {
        content = content.push(crate::widgets::pill::badge(
            tokens,
            badge.to_string(),
        ));
    }

    // React `NavItem`: active rows get `bg-surface-2`, inactive rows stay
    // transparent until hover (`bg-transparent ... hover:text-text`).
    let background = if is_active {
        Some(iced::Background::Color(tokens.palette.surface_2))
    } else {
        None
    };
    let text_color = if is_active {
        tokens.palette.text
    } else {
        tokens.palette.text_muted
    };

    button(content)
        .width(iced::Fill)
        .padding(Padding {
            top: 7.0,
            right: spacing::SM,
            bottom: 7.0,
            left: spacing::SM,
        })
        .style(move |_, status| iced::widget::button::Style {
            background,
            text_color: if !is_active
                && matches!(status, iced::widget::button::Status::Hovered)
            {
                tokens.palette.text
            } else {
                text_color
            },
            border: Border {
                radius: radii::MD.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        })
        .on_press(Message::PaneSelected(pane))
        .into()
}

/// The sidebar brand block: the Draky head on a teal rounded square, plus the
/// name and version.
pub fn brand<'a>(tokens: &'a Tokens, api_port: u16) -> El<'a> {
    // The head sits centred in the square with a little breathing room.
    let head = image(HEAD_HANDLE.clone())
        .width(20)
        .height(20)
        .content_fit(ContentFit::Contain);
    let mark = container(head)
        .width(28)
        .height(28)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(
                // radial-gradient(circle at 40% 40%, #2dd4bf, #0f766e)
                // iced has no radial gradient, so the mid tone stands in.
                crate::theme::hex(0x1ba99a),
            )),
            border: iced::Border {
                radius: radii::MD.into(),
                ..iced::Border::default()
            },
            ..iced::widget::container::Style::default()
        });

    let label = iced::widget::column![
        text("Draction")
            .size(type_scale::MD)
            .color(tokens.palette.text),
        text(format!(
            "v{} · {api_port}",
            env!("CARGO_PKG_VERSION")
        ))
            .size(type_scale::MICRO)
            .font(crate::theme::mono_font())
            .color(tokens.palette.text_subtle),
    ]
    .spacing(2);

    row![mark, label]
        .spacing(spacing::SM)
        .align_y(Alignment::Center)
        .into()
}
