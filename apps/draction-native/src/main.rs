//! Entry point: boots the daemon, wires the update/view/subscription trio and
//! opens the main window.

mod app;
#[cfg(test)]
mod app_tests;
mod app_update;
mod app_subscription;
mod format;
mod i18n;
mod keyboard;
mod logging;
// The overlay module carries the Draky sprite table and, from step 4-2 on, the
// overlay window. It is compiled for tests only until then: the binary must not
// ship an asset table nothing reads, and rustc would flag the unused table as
// dead code. Step 4-2 drops the gate when the overlay view lands.
#[cfg(test)]
mod overlay;
mod shell;
mod snapshot;
mod theme;
mod views;
mod widgets;

use iced::{Element, Size, Task, Theme, window};

use crate::app::{App, Message};
use crate::theme::ui_font;

/// Main window geometry, per the parity checklist.
const WINDOW_SIZE: Size = Size::new(900.0, 640.0);
const WINDOW_MIN_SIZE: Size = Size::new(720.0, 480.0);

fn main() -> iced::Result {
    // The subscriber carries a reloadable filter: the `log_level` setting
    // pushes into it through `logging::apply` once the settings load.
    logging::init();

    // A daemon rather than `iced::application`: the overlay window arrives later
    // and a daemon opens the main window itself instead of assuming one.
    iced::daemon(boot, update, view)
        .title("Draction")
        .theme(theme)
        .subscription(subscription)
        .default_font(ui_font())
        .run()
}

/// Bootstrap the runtime and open the main window.
fn boot() -> (App, Task<Message>) {
    // A daemon opens no window by default: the window is created when the
    // task from `window::open` runs, so that task must be part of the batch
    // boot returns. Its output (the id) is already known from the tuple, so
    // the result is discarded and only the side effect — opening the window —
    // is kept.
    let (window_id, opened) = window::open(window::Settings {
        size: WINDOW_SIZE,
        min_size: Some(WINDOW_MIN_SIZE),
        ..window::Settings::default()
    });

    let bootstrap = Task::perform(
        async {
            draction_app_core::DractionRuntime::bootstrap()
                .await
                .map_err(|e| e.to_string())
        },
        Message::Bootstrapped,
    );

    // The OS theme mode, so `"system"` resolves to light or dark at once.
    let system_theme = iced::system::theme().map(Message::SystemTheme);

    (
        App::with_window(window_id),
        Task::batch([bootstrap, system_theme, opened.discard()]),
    )
}

fn update(state: &mut App, message: Message) -> Task<Message> {
    app_update::update(state, message)
}

fn view(state: &App, _window: window::Id) -> Element<'_, Message> {
    shell::view(state, state.tokens())
}

/// The theme follows the settings: `theme` picks the scheme, `accent_color`
/// becomes the palette primary.
fn theme(state: &App, _window: window::Id) -> Option<Theme> {
    Some(state.tokens().iced_theme())
}

fn subscription(state: &App) -> iced::Subscription<Message> {
    app_subscription::subscription(state)
}
