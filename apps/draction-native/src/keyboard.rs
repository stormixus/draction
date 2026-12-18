//! Keyboard shortcuts, ported from the `keydown` handler in `App.tsx` plus the
//! undo shortcut the checklist adds.

use iced::keyboard::{Event, Key, Modifiers, key::Named};
use iced::Subscription;

/// A shortcut the app recognises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// `Cmd/Ctrl + ,` — open the General settings pane.
    Settings,
    /// `Cmd/Ctrl + Z` — undo the last ingest.
    Undo,
    /// `Cmd/Ctrl + Shift + D` — toggle the Draky overlay window.
    ToggleOverlay,
    /// `Escape` — close the open dialog.
    CloseDialog,
}

/// Match a key press against the shortcut table.
///
/// Each shortcut carries its own modifier requirement, so `Cmd+Shift+Z` does
/// not undo while `Cmd+Shift+D` toggles the overlay.
pub fn shortcut_for(key: &Key, modifiers: Modifiers) -> Option<Shortcut> {
    // Escape closes the open dialog; it needs no modifier.
    if matches!(key, Key::Named(Named::Escape)) && modifiers.is_empty() {
        return Some(Shortcut::CloseDialog);
    }

    let command = modifiers.contains(Modifiers::COMMAND) || modifiers.contains(Modifiers::CTRL);
    if !command {
        return None;
    }

    match key {
        Key::Character(c) if c == "," && !modifiers.shift() => Some(Shortcut::Settings),
        Key::Character(c) if c.eq_ignore_ascii_case("z") && !modifiers.shift() => {
            Some(Shortcut::Undo)
        }
        Key::Character(c) if c.eq_ignore_ascii_case("d") && modifiers.shift() => {
            Some(Shortcut::ToggleOverlay)
        }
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
    fn command_shift_d_toggles_the_overlay() {
        assert_eq!(
            shortcut_for(&char("d"), Modifiers::COMMAND | Modifiers::SHIFT),
            Some(Shortcut::ToggleOverlay)
        );
        // Without shift it is not the overlay shortcut.
        assert_eq!(shortcut_for(&char("d"), Modifiers::COMMAND), None);
        // Without the command modifier it is not a shortcut either.
        assert_eq!(
            shortcut_for(&char("d"), Modifiers::SHIFT),
            None
        );
    }

    #[test]
    fn unrelated_keys_match_nothing() {
        assert_eq!(shortcut_for(&char("x"), Modifiers::COMMAND), None);
        assert_eq!(shortcut_for(&Key::Named(Named::Escape), Modifiers::COMMAND), None);
    }

    #[test]
    fn escape_closes_the_dialog_without_modifiers() {
        assert_eq!(
            shortcut_for(&Key::Named(Named::Escape), Modifiers::NONE),
            Some(Shortcut::CloseDialog)
        );
        // With a modifier it is not the dialog shortcut.
        assert_eq!(
            shortcut_for(&Key::Named(Named::Escape), Modifiers::SHIFT),
            None
        );
    }

    /// Enter is not a shortcut, with or without modifiers.
    ///
    /// The confirm dialog relies on this: iced 0.14 buttons are not
    /// keyboard-focusable (only text inputs implement `Focusable`), and no
    /// shortcut maps to Enter, so the destructive confirm button can never
    /// be reached by the keyboard — Escape closes the dialog instead.
    #[test]
    fn enter_is_not_a_shortcut() {
        assert_eq!(
            shortcut_for(&Key::Named(Named::Enter), Modifiers::NONE),
            None
        );
        assert_eq!(
            shortcut_for(&Key::Named(Named::Enter), Modifiers::COMMAND),
            None
        );
    }
}
