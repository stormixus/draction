//! Keyboard shortcuts, ported from the `keydown` handler in `App.tsx` plus the
//! undo shortcut the checklist adds.

use iced::keyboard::{Event, Key, Modifiers};
use iced::Subscription;

/// A shortcut the app recognises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// `Cmd/Ctrl + ,` — open the General settings pane.
    Settings,
    /// `Cmd/Ctrl + Z` — undo the last ingest.
    Undo,
}

/// Match a key press against the shortcut table.
///
/// Only plain (unmodified except for the required modifier) presses match, so
/// `Cmd+Shift+Z` does not undo.
pub fn shortcut_for(key: &Key, modifiers: Modifiers) -> Option<Shortcut> {
    let command = modifiers.contains(Modifiers::COMMAND) || modifiers.contains(Modifiers::CTRL);
    if !command || modifiers.shift() {
        return None;
    }

    match key {
        Key::Character(c) if c == "," => Some(Shortcut::Settings),
        Key::Character(c) if c.eq_ignore_ascii_case("z") => Some(Shortcut::Undo),
        _ => None,
    }
}

/// Subscribe to key presses.
///
/// `iced::keyboard::listen` already filters to ignored events and yields
/// [`Event`], so the mapping is a plain filter.
pub fn subscription() -> Subscription<Shortcut> {
    iced::keyboard::listen().filter_map(|event| match event {
        Event::KeyPressed { key, modifiers, .. } => shortcut_for(&key, modifiers),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::Key;

    fn char(c: &str) -> Key {
        Key::Character((*c).into())
    }

    #[test]
    fn command_comma_opens_settings() {
        assert_eq!(
            shortcut_for(&char(","), Modifiers::COMMAND),
            Some(Shortcut::Settings)
        );
    }

    #[test]
    fn control_comma_opens_settings_off_mac() {
        assert_eq!(
            shortcut_for(&char(","), Modifiers::CTRL),
            Some(Shortcut::Settings)
        );
    }

    #[test]
    fn command_z_undoes() {
        assert_eq!(
            shortcut_for(&char("z"), Modifiers::COMMAND),
            Some(Shortcut::Undo)
        );
    }

    #[test]
    fn undo_is_case_insensitive() {
        assert_eq!(
            shortcut_for(&char("Z"), Modifiers::COMMAND),
            Some(Shortcut::Undo)
        );
    }

    #[test]
    fn a_plain_keypress_matches_nothing() {
        assert_eq!(shortcut_for(&char("z"), Modifiers::NONE), None);
        assert_eq!(shortcut_for(&char(","), Modifiers::NONE), None);
    }

    #[test]
    fn a_shifted_shortcut_matches_nothing() {
        assert_eq!(
            shortcut_for(&char("z"), Modifiers::COMMAND | Modifiers::SHIFT),
            None,
            "Cmd+Shift+Z must not undo"
        );
    }

    #[test]
    fn unrelated_keys_match_nothing() {
        assert_eq!(shortcut_for(&char("x"), Modifiers::COMMAND), None);
        assert_eq!(shortcut_for(&Key::Named(iced::keyboard::key::Named::Escape), Modifiers::COMMAND), None);
    }
}
