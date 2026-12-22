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
    /// `Cmd/Ctrl + W` — close (hide) the main window.
    CloseWindow,
    /// `Cmd/Ctrl + Q` — quit the app.
    Quit,
    /// `Cmd/Ctrl + R` — refresh the runs and rules lists.
    Refresh,
    /// `Cmd/Ctrl + <1-9>` — select the pane at that 1-based sidebar position.
    SelectPane(usize),
    /// `Escape` — close the open dialog.
    CloseDialog,
    /// `Tab` — move focus to the next focusable widget.
    FocusNext,
    /// `Shift + Tab` — move focus to the previous focusable widget.
    FocusPrevious,
}

/// Whether the platform's command modifier (Cmd on macOS, Ctrl elsewhere) —
/// or, for parity with the existing table, either of them — is held.
fn has_command(modifiers: Modifiers) -> bool {
    modifiers.contains(Modifiers::COMMAND) || modifiers.contains(Modifiers::CTRL)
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

    // Tab / Shift+Tab move focus between the focusable widgets. iced 0.14 only
    // makes text inputs focusable, so this cycles the text fields; the command
    // modifiers are left alone so Cmd/Ctrl+Tab keep their platform meaning.
    if matches!(key, Key::Named(Named::Tab)) && !has_command(modifiers) {
        return Some(if modifiers.shift() {
            Shortcut::FocusPrevious
        } else {
            Shortcut::FocusNext
        });
    }

    if !has_command(modifiers) {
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
        Key::Character(c) if c.eq_ignore_ascii_case("w") && !modifiers.shift() => {
            Some(Shortcut::CloseWindow)
        }
        Key::Character(c) if c.eq_ignore_ascii_case("q") && !modifiers.shift() => {
            Some(Shortcut::Quit)
        }
        Key::Character(c) if c.eq_ignore_ascii_case("r") && !modifiers.shift() => {
            Some(Shortcut::Refresh)
        }
        // `Cmd+<1-9>` selects the pane at that sidebar position.
        Key::Character(c) if !modifiers.shift() => digit_shortcut(c),
        _ => None,
    }
}

/// The pane shortcut for a single digit character, if `c` is `1`-`9`.
fn digit_shortcut(c: &str) -> Option<Shortcut> {
    let mut chars = c.chars();
    let digit = match (chars.next(), chars.next()) {
        (Some(d), None) if d.is_ascii_digit() && d != '0' => d as usize - '0' as usize,
        _ => return None,
    };
    Some(Shortcut::SelectPane(digit))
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

    #[test]
    fn command_w_closes_the_window() {
        assert_eq!(
            shortcut_for(&char("w"), Modifiers::COMMAND),
            Some(Shortcut::CloseWindow)
        );
        // Shifted it is not the close shortcut.
        assert_eq!(
            shortcut_for(&char("w"), Modifiers::COMMAND | Modifiers::SHIFT),
            None
        );
    }

    #[test]
    fn command_q_quits() {
        assert_eq!(
            shortcut_for(&char("q"), Modifiers::COMMAND),
            Some(Shortcut::Quit)
        );
        assert_eq!(
            shortcut_for(&char("Q"), Modifiers::COMMAND),
            Some(Shortcut::Quit)
        );
    }

    #[test]
    fn command_r_refreshes() {
        assert_eq!(
            shortcut_for(&char("r"), Modifiers::COMMAND),
            Some(Shortcut::Refresh)
        );
        assert_eq!(
            shortcut_for(&char("R"), Modifiers::COMMAND),
            Some(Shortcut::Refresh)
        );
    }

    #[test]
    fn command_digits_select_panes() {
        assert_eq!(
            shortcut_for(&char("1"), Modifiers::COMMAND),
            Some(Shortcut::SelectPane(1))
        );
        assert_eq!(
            shortcut_for(&char("9"), Modifiers::COMMAND),
            Some(Shortcut::SelectPane(9))
        );
        // 0 is not a pane, and a shifted digit is not the pane shortcut.
        assert_eq!(shortcut_for(&char("0"), Modifiers::COMMAND), None);
        assert_eq!(
            shortcut_for(&char("1"), Modifiers::COMMAND | Modifiers::SHIFT),
            None
        );
    }

    #[test]
    fn tab_moves_focus() {
        assert_eq!(
            shortcut_for(&Key::Named(Named::Tab), Modifiers::NONE),
            Some(Shortcut::FocusNext)
        );
        assert_eq!(
            shortcut_for(&Key::Named(Named::Tab), Modifiers::SHIFT),
            Some(Shortcut::FocusPrevious)
        );
        // With the command modifier Tab keeps its platform meaning.
        assert_eq!(
            shortcut_for(&Key::Named(Named::Tab), Modifiers::COMMAND),
            None
        );
    }

    #[test]
    fn pane_digit_mapping_covers_the_first_nine_panes() {
        use crate::widgets::nav_item::Pane;

        assert_eq!(Pane::from_shortcut_digit(1), Some(Pane::Runs));
        assert_eq!(Pane::from_shortcut_digit(2), Some(Pane::Rules));
        assert_eq!(Pane::from_shortcut_digit(3), Some(Pane::General));
        assert_eq!(Pane::from_shortcut_digit(9), Some(Pane::Advanced));
        // About is the tenth pane and has no digit; out-of-range is None.
        assert_eq!(Pane::from_shortcut_digit(10), None);
        assert_eq!(Pane::from_shortcut_digit(0), None);
    }
}
