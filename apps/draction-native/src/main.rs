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
mod shell;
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
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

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
    // A daemon opens no window by default, so ask for the main one.
    // `window::open` reports the id of the window it created; the task is
    // mapped away because the id is already known from the tuple.
    let (window_id, _opened) = window::open(window::Settings {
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

    (
        App::with_window(window_id),
        bootstrap,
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
