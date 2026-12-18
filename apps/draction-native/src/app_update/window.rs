//! The main window's lifecycle: open, show (unhide-or-reopen + focus) and
//! hide (close hides on macOS; the daemon stays alive).

use crate::app::{App, Message};

/// The main-window messages.
pub(super) fn handle(state: &mut App, message: &Message) -> Option<iced::Task<Message>> {
    match message {
        Message::MainCloseRequested => Some(hide_main_window(state)),
        _ => None,
    }
}

/// Open the main window. It is opened with `exit_on_close_request: false`, so
/// the close button arrives as [`Message::MainCloseRequested`] and hides the
/// window instead of destroying it (step 5, item 4).
pub(super) fn open_main_window(state: &mut App) -> iced::Task<Message> {
    let (id, opened) = iced::window::open(iced::window::Settings {
        size: crate::WINDOW_SIZE,
        min_size: Some(crate::WINDOW_MIN_SIZE),
        exit_on_close_request: false,
        ..iced::window::Settings::default()
    });
    state.window_id = Some(id);
    state.main_window_hidden = false;
    opened.discard()
}

/// Bring the main window back: unhide it when it was hidden, open it when it
/// is gone (run minimized, or closed on a platform without a hide API), then
/// focus it. The tray menu, the tray-icon click, the Dock icon, the overlay's
/// double click and a second instance's show request all land here.
pub(super) fn show_main_window(state: &mut App) -> iced::Task<Message> {
    match state.window_id {
        Some(main) => {
            let mut tasks = vec![iced::window::gain_focus(main)];
            #[cfg(target_os = "macos")]
            if std::mem::replace(&mut state.main_window_hidden, false) {
                tasks.insert(0, crate::platform::window::show(main).discard());
            }
            iced::Task::batch(tasks)
        }
        None => open_main_window(state),
    }
}

/// Hide the main window. On macOS the window is ordered out and kept alive;
/// winit has no hide API elsewhere, so the window is closed there and the
/// daemon stays alive with the overlay and the tray — "Open Draction" reopens
/// it.
pub(super) fn hide_main_window(state: &mut App) -> iced::Task<Message> {
    let Some(main) = state.window_id else {
        return iced::Task::none();
    };
    #[cfg(target_os = "macos")]
    {
        state.main_window_hidden = true;
        crate::platform::window::hide(main).discard()
    }
    #[cfg(not(target_os = "macos"))]
    {
        state.window_id = None;
        iced::window::close(main)
    }
}