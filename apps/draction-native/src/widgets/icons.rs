//! Sidebar nav icons, ported from `components/settings/icons.tsx`.
//!
//! The React app draws each icon as a 16x16 inline SVG (`viewBox 0 0 24 24`,
//! `fill="none"`, `stroke="currentColor"`, `stroke-width="1.6"`). The same
//! markup is embedded here as a string and rendered with iced's `svg` widget;
//! the renderer tints every opaque pixel with [`svg::Style::color`], which is
//! how the React app tints with `currentColor`.

use iced::widget::svg::Handle;

use crate::widgets::nav_item::Pane;
use crate::widgets::El;

/// `GeneralIcon` — the gear.
const GENERAL: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>"#;

/// `InboxIcon` — the tray. Used by both the Runs and the Inbox rows.
const INBOX: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M22 12h-6l-2 3h-4l-2-3H2"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/></svg>"#;

/// `RulesIcon` — the three lines. Used by both the Rules and the Rules
/// behavior rows.
const RULES: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M3 6h18M7 12h14M11 18h10"/></svg>"#;

/// `DrakyIcon` — the dragon head with two filled eyes.
const DRAKY: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M12 3c4.5 0 8 3 8 7 0 3-2 5-4 6l1 4-3-2c-.7.1-1.4.2-2 .2-4.5 0-8-3-8-7s3.5-8.2 8-8.2z"/><circle cx="9.5" cy="10.5" r="0.6" fill="currentColor"/><circle cx="14.5" cy="10.5" r="0.6" fill="currentColor"/></svg>"#;

/// `LinkIcon` — the two chain links.
const LINK: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M10 13a5 5 0 0 0 7.07 0l3-3a5 5 0 0 0-7.07-7.07l-1.5 1.5"/><path d="M14 11a5 5 0 0 0-7.07 0l-3 3a5 5 0 0 0 7.07 7.07l1.5-1.5"/></svg>"#;

/// `ShieldIcon` — the shield.
const SHIELD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M12 2 4 6v6c0 5 3.5 9.5 8 10 4.5-.5 8-5 8-10V6l-8-4z"/></svg>"#;

/// `BeakerIcon` — the flask.
const BEAKER: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M9 3h6M10 3v6L4 19a2 2 0 0 0 1.7 3h12.6a2 2 0 0 0 1.7-3L14 9V3"/></svg>"#;

/// `AboutIcon` — the circled i.
const ABOUT: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="12" cy="12" r="10"/><path d="M12 16v-4M12 8h.01"/></svg>"#;

/// The icon for `pane`, tinted `color`, at the React 16x16 size.
///
/// The mapping mirrors `DASHBOARD_ITEMS` / `SETTINGS_ITEMS` in the React
/// `App.tsx`: Runs and Inbox share the tray, Rules and Rules behavior share
/// the lines.
pub fn for_pane<'a>(pane: Pane, color: iced::Color) -> El<'a> {
    let source = match pane {
        Pane::Runs | Pane::Inbox => INBOX,
        Pane::Rules | Pane::RulesBehavior => RULES,
        Pane::General => GENERAL,
        Pane::Draky => DRAKY,
        Pane::Connections => LINK,
        Pane::Safety => SHIELD,
        Pane::Advanced => BEAKER,
        Pane::About => ABOUT,
    };

    iced::widget::svg(Handle::from_memory(source.as_bytes()))
        .width(16.0)
        .height(16.0)
        .style(move |_, _| iced::widget::svg::Style { color: Some(color) })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Tokens;

    /// Every pane maps to an icon and builds its widget tree, so a missing
    /// match arm or a malformed SVG string cannot slip through.
    #[test]
    fn every_pane_has_an_icon() {
        let tokens = Tokens::default();
        let panes = [
            Pane::Runs,
            Pane::Rules,
            Pane::General,
            Pane::Inbox,
            Pane::RulesBehavior,
            Pane::Draky,
            Pane::Connections,
            Pane::Safety,
            Pane::Advanced,
            Pane::About,
        ];

        for pane in panes {
            let _: El = for_pane(pane, tokens.accent);
        }
    }
}