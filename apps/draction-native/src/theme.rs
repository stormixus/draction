//! Design tokens ported from `apps/draction-desktop/src/styles.css`.
//!
//! The React app drives its palette from CSS custom properties. This module
//! keeps the exact same hex values as a [`Tokens`] struct, builds the matching
//! iced [`Theme`], and exposes the shared radii/spacing/type scales so every
//! widget reads from one place instead of hard-coding numbers.

use iced::theme::Theme;
use iced::{Color, Font};

/// One palette, dark or light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Window background — `--ui-bg`.
    pub bg: Color,
    /// Card background — `--ui-surface`.
    pub surface: Color,
    /// Raised/secondary background — `--ui-surface-2`.
    pub surface_2: Color,
    /// Hairline border — `--ui-border`.
    pub border: Color,
    /// Emphasised border — `--ui-border-strong`.
    pub border_strong: Color,
    /// Primary text — `--ui-text`.
    pub text: Color,
    /// Secondary text — `--ui-text-muted`.
    pub text_muted: Color,
    /// Tertiary text — `--ui-text-subtle`.
    pub text_subtle: Color,
    /// Success accent — `--ui-success`.
    pub success: Color,
    /// Warning accent — `--ui-warning`.
    pub warning: Color,
    /// Danger accent — `--ui-danger`.
    pub danger: Color,
    /// Informational accent — `--ui-info`.
    pub info: Color,
    /// Sidebar background — `--ui-sidebar`.
    pub sidebar: Color,
    /// Draky brand teal — `--ui-draky`.
    pub draky: Color,
    /// Foreground drawn on top of the accent — `--ui-accent-fg`.
    pub accent_fg: Color,
}

impl Palette {
    /// The `:root` dark palette.
    pub const DARK: Self = Self {
        bg: hex(0x09090b),
        surface: hex(0x18181b),
        surface_2: hex(0x27272a),
        border: hex(0x27272a),
        border_strong: hex(0x3f3f46),
        text: hex(0xf4f4f5),
        text_muted: hex(0xa1a1aa),
        text_subtle: hex(0x71717a),
        success: hex(0x34d399),
        warning: hex(0xfbbf24),
        danger: hex(0xf87171),
        info: hex(0x60a5fa),
        sidebar: hex(0x101013),
        draky: hex(0x2dd4bf),
        accent_fg: hex(0x042f2e),
    };

    /// The `[data-theme="light"]` palette.
    pub const LIGHT: Self = Self {
        bg: hex(0xfdfcfb),
        surface: hex(0xffffff),
        surface_2: hex(0xf5f5f4),
        border: hex(0xe7e5e4),
        border_strong: hex(0xd6d3d1),
        text: hex(0x1c1917),
        text_muted: hex(0x57534e),
        text_subtle: hex(0x78716c),
        success: hex(0x34d399),
        warning: hex(0xf59e0b),
        danger: hex(0xfb7185),
        info: hex(0x60a5fa),
        sidebar: hex(0xf5f5f4),
        draky: hex(0x14b8a6),
        accent_fg: hex(0xffffff),
    };

    /// Backdrop tint drawn behind a modal dialog.
    pub fn backdrop(&self) -> Color {
        self.bg.scale_alpha(0.6)
    }

    /// A translucent wash of `color`, used for status pills and banners.
    pub fn tint(&self, color: Color, alpha: f32) -> Color {
        color.scale_alpha(alpha)
    }
}

/// Which palette to build from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scheme {
    /// Dark is the product default.
    #[default]
    Dark,
    /// The Soft-Pro light palette.
    Light,
}

impl Scheme {
    /// Resolve the raw `settings.theme` value into a scheme.
    ///
    /// `"system"` cannot be inspected from here without a platform API, so it
    /// stays on dark, which is what the React app paints before it reads
    /// `prefers-color-scheme`.
    pub fn from_setting(raw: &str) -> Self {
        match raw {
            "light" => Self::Light,
            _ => Self::Dark,
        }
    }

    /// Resolve the raw `settings.theme` value with the OS theme mode known.
    ///
    /// `"system"` follows the OS: light only when the OS reports light. An
    /// unknown mode (`None`) stays on dark, which is what the React app paints
    /// before it reads `prefers-color-scheme`.
    pub fn resolve(raw: &str, system: Option<iced::theme::Mode>) -> Self {
        if raw == "system" {
            return match system {
                Some(iced::theme::Mode::Light) => Self::Light,
                _ => Self::Dark,
            };
        }
        Self::from_setting(raw)
    }

    /// The palette this scheme uses.
    pub fn palette(self) -> Palette {
        match self {
            Self::Dark => Palette::DARK,
            Self::Light => Palette::LIGHT,
        }
    }
}

/// Everything a widget needs to draw: palette plus the spacing and type scales.
#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    /// Colors for the active scheme.
    pub palette: Palette,
    /// The accent color, taken from `settings.accent_color`.
    pub accent: Color,
    /// Text drawn on top of the accent.
    pub accent_fg: Color,
    /// Which scheme produced these tokens.
    pub scheme: Scheme,
}

impl Tokens {
    /// Tokens for the default state, before settings have loaded.
    ///
    /// The shell renders the "Initializing…" placeholder during that window, so
    /// these values are only ever seen on the splash and the sidebar frame.
    pub fn default() -> Self {
        Self::new("dark", "#34d399")
    }

    /// Build tokens for a settings snapshot.
    ///
    /// The accent comes from `settings.accent_color`; an unparsable value falls
    /// back to the scheme default rather than failing the whole view.
    ///
    /// Without an OS theme mode, `"system"` stays on dark. Use
    /// [`Tokens::with_system`] once the OS mode is known.
    pub fn new(theme: &str, accent_color: &str) -> Self {
        Self::with_system(theme, accent_color, None)
    }

    /// Build tokens for a settings snapshot, resolving `"system"` against the
    /// OS theme mode.
    pub fn with_system(
        theme: &str,
        accent_color: &str,
        system: Option<iced::theme::Mode>,
    ) -> Self {
        let scheme = Scheme::resolve(theme, system);
        let palette = scheme.palette();
        let accent = parse_hex(accent_color).unwrap_or_else(|| match scheme {
            Scheme::Dark => hex(0x34d399),
            Scheme::Light => hex(0xa78bfa),
        });

        Self {
            palette,
            accent,
            accent_fg: palette.accent_fg,
            scheme,
        }
    }

    /// Build the iced [`Theme`] whose built-in widgets match the palette.
    ///
    /// iced widgets read their colors from the theme, so the accent is mapped
    /// onto `Palette::primary` and the status colors onto their counterparts.
    pub fn iced_theme(&self) -> Theme {
        Theme::custom(
            match self.scheme {
                Scheme::Dark => "draction-dark",
                Scheme::Light => "draction-light",
            },
            iced::theme::Palette {
                background: self.palette.bg,
                text: self.palette.text,
                primary: self.accent,
                success: self.palette.success,
                warning: self.palette.warning,
                danger: self.palette.danger,
            },
        )
    }
}

// ---------------------------------------------------------------------------
// Radii
// ---------------------------------------------------------------------------

/// Corner radii — `--radius-*`.
pub mod radii {
    /// `--radius-xs`: 4px.
    pub const XS: f32 = 4.0;
    /// `--radius-sm`: 6px.
    pub const SM: f32 = 6.0;
    /// `--radius-md`: 8px.
    pub const MD: f32 = 8.0;
    /// `--radius-lg`: 12px.
    pub const LG: f32 = 12.0;
    /// `--radius-xl`: 16px.
    pub const XL: f32 = 16.0;
    /// Fully round, for dots and badges.
    pub const FULL: f32 = 999.0;
}

// ---------------------------------------------------------------------------
// Spacing
// ---------------------------------------------------------------------------

/// Spacing scale — 4/8/12/16/24.
pub mod spacing {
    /// 4px.
    pub const XS: f32 = 4.0;
    /// 8px.
    pub const SM: f32 = 8.0;
    /// 12px.
    pub const MD: f32 = 12.0;
    /// 16px.
    pub const LG: f32 = 16.0;
    /// 24px.
    pub const XL: f32 = 24.0;

    /// Sidebar width — `w-[196px]`.
    pub const SIDEBAR: f32 = 196.0;
    /// Modal width — `max-w-lg`.
    pub const DIALOG: f32 = 512.0;
    /// Toast width — `max-w-[320px]`.
    pub const TOAST: f32 = 320.0;
}

// ---------------------------------------------------------------------------
// Type scale
// ---------------------------------------------------------------------------

/// Type scale — 11/12/13/14/18.
pub mod type_scale {
    /// 11px — sidebar status row.
    pub const XS: f32 = 11.0;
    /// 12px — secondary labels, mono values.
    pub const SM: f32 = 12.0;
    /// 13px — nav items, run row titles.
    pub const MD: f32 = 13.0;
    /// 14px — rule row names, body text.
    pub const LG: f32 = 14.0;
    /// 18px — pane headings.
    pub const XL: f32 = 18.0;
    /// 10.5px — the brand version string.
    pub const MICRO: f32 = 10.5;
}

/// Sans-serif font that carries Korean glyphs on macOS.
///
/// The default iced font is a Latin-only family, so every label would render as
/// tofu under a Korean locale. `Apple SD Gothic Neo` ships with macOS and covers
/// both scripts; other platforms fall back through the family chain.
pub fn ui_font() -> Font {
    Font::with_name("Apple SD Gothic Neo")
}

/// Monospace font for IDs and file paths.
pub fn mono_font() -> Font {
    Font::MONOSPACE
}

/// Parse `#rrggbb` or `#rgb` into a [`Color`].
fn parse_hex(raw: &str) -> Option<Color> {
    let body = raw.strip_prefix('#')?;
    let nibbles: Vec<u8> = match body.len() {
        6 => (0..3)
            .map(|i| u8::from_str_radix(&body[i * 2..i * 2 + 2], 16).ok())
            .collect::<Option<Vec<u8>>>()?,
        3 => body
            .chars()
            .map(|c| u8::from_str_radix(&c.to_string(), 16).ok().map(|n| n * 17))
            .collect::<Option<Vec<u8>>>()?,
        _ => return None,
    };
    Some(hex_rgb(nibbles[0], nibbles[1], nibbles[2]))
}

/// Build a [`Color`] from 8-bit channels.
pub const fn hex_rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

/// Build a [`Color`] from a 24-bit integer, e.g. `hex(0x34d399)`.
pub const fn hex(value: u32) -> Color {
    Color::from_rgb8(
        ((value >> 16) & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        (value & 0xff) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_palette_matches_styles_css() {
        let p = Palette::DARK;
        assert_eq!(p.bg, hex(0x09090b));
        assert_eq!(p.surface, hex(0x18181b));
        assert_eq!(p.sidebar, hex(0x101013));
        assert_eq!(p.accent_fg, hex(0x042f2e));
    }

    #[test]
    fn light_palette_matches_styles_css() {
        let p = Palette::LIGHT;
        assert_eq!(p.bg, hex(0xfdfcfb));
        assert_eq!(p.text, hex(0x1c1917));
        assert_eq!(p.danger, hex(0xfb7185));
    }

    #[test]
    fn scales_use_the_documented_values() {
        assert_eq!(
            [
                radii::XS, radii::SM, radii::MD, radii::LG, radii::XL
            ],
            [4.0, 6.0, 8.0, 12.0, 16.0]
        );
        assert_eq!(
            [
                spacing::XS,
                spacing::SM,
                spacing::MD,
                spacing::LG,
                spacing::XL
            ],
            [4.0, 8.0, 12.0, 16.0, 24.0]
        );
        assert_eq!(
            [
                type_scale::XS,
                type_scale::SM,
                type_scale::MD,
                type_scale::LG,
                type_scale::XL
            ],
            [11.0, 12.0, 13.0, 14.0, 18.0]
        );
        assert_eq!(spacing::SIDEBAR, 196.0);
    }

    #[test]
    fn scheme_resolves_from_settings() {
        assert_eq!(Scheme::from_setting("dark"), Scheme::Dark);
        assert_eq!(Scheme::from_setting("light"), Scheme::Light);
        assert_eq!(Scheme::from_setting("system"), Scheme::Dark);
        assert_eq!(Scheme::from_setting("nonsense"), Scheme::Dark);
    }

    #[test]
    fn the_system_scheme_follows_the_os_mode() {
        use iced::theme::Mode;
        assert_eq!(Scheme::resolve("system", Some(Mode::Light)), Scheme::Light);
        assert_eq!(Scheme::resolve("system", Some(Mode::Dark)), Scheme::Dark);
        assert_eq!(Scheme::resolve("system", Some(Mode::None)), Scheme::Dark);
        assert_eq!(Scheme::resolve("system", None), Scheme::Dark);
        // An explicit theme ignores the OS.
        assert_eq!(Scheme::resolve("light", Some(Mode::Dark)), Scheme::Light);
        assert_eq!(Scheme::resolve("dark", Some(Mode::Light)), Scheme::Dark);
    }

    #[test]
    fn accent_comes_from_settings() {
        let tokens = Tokens::new("dark", "#f472b6");
        assert_eq!(tokens.accent, hex(0xf472b6));

        let light = Tokens::new("light", "#ffffff");
        assert_eq!(light.accent, hex(0xffffff));
        assert_eq!(light.accent_fg, hex(0xffffff));
    }

    #[test]
    fn unparsable_accent_falls_back_to_the_scheme_default() {
        assert_eq!(Tokens::new("dark", "not-a-color").accent, hex(0x34d399));
        assert_eq!(Tokens::new("light", "").accent, hex(0xa78bfa));
        assert_eq!(Tokens::new("dark", "#12g456").accent, hex(0x34d399));
    }

    #[test]
    fn short_hex_expands_each_nibble() {
        assert_eq!(parse_hex("#fff").unwrap(), hex(0xffffff));
        assert_eq!(parse_hex("#000").unwrap(), hex(0x000000));
        assert_eq!(parse_hex("#34d399").unwrap(), hex(0x34d399));
        assert!(parse_hex("#34d39").is_none());
        assert!(parse_hex("34d399").is_none());
    }

    #[test]
    fn iced_theme_carries_the_accent() {
        let tokens = Tokens::new("dark", "#a78bfa");
        let theme = tokens.iced_theme();
        assert_eq!(theme.palette().primary, hex(0xa78bfa));
        assert_eq!(theme.palette().background, hex(0x09090b));
    }

    #[test]
    fn backdrop_is_a_translucent_wash_of_the_background() {
        let backdrop = Palette::DARK.backdrop();
        assert!((backdrop.a - 0.6).abs() < f32::EPSILON);
    }
}
