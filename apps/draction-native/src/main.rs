//! Entry point: boots the daemon, wires the update/view/subscription trio and
//! opens the main window.

mod app;
mod app_message;
#[cfg(test)]
mod app_tests;
mod app_update;
mod app_subscription;
mod format;
mod i18n;
mod keyboard;
mod logging;
// The overlay module carries the Draky sprite table and the animation engine.
// The Draky and About settings previews read both (step 4-2); the overlay
// window itself arrives in a later sub-step.
mod overlay;
mod platform;
mod safety_reason;
mod shell;
mod snapshot;
mod snapshot_flicker;
mod snapshot_flicker_lottie;
mod snapshot_gif;
mod snapshot_seed;
mod snapshot_shots;
mod snapshot_sheet;
mod theme;
mod tray;
mod update_check;
mod views;
mod widgets;

use iced::{Element, Size, Task, Theme, window};

use crate::app::{App, Message};
use crate::theme::ui_font;

/// Main window geometry, per the parity checklist.
pub(crate) const WINDOW_SIZE: Size = Size::new(900.0, 640.0);
pub(crate) const WINDOW_MIN_SIZE: Size = Size::new(720.0, 480.0);

fn main() -> iced::Result {
    // The subscriber carries a reloadable filter: the `log_level` setting
    // pushes into it through `logging::apply` once the settings load.
    logging::init();

    // A daemon rather than `iced::application`: the overlay window arrives later
    // and a daemon opens the main window itself instead of assuming one.
    iced::daemon(boot, update, view)
        .title("Draction")
        .theme(theme)
        .style(style)
        .subscription(subscription)
        .default_font(ui_font())
        .run()
}

/// Bootstrap the runtime. The main window opens once the settings load (see
/// `SettingsLoaded` in `app_update`), so `run_minimized` can start with only
/// the overlay and the tray.
fn boot() -> (App, Task<Message>) {
    let bootstrap = Task::perform(
        async {
            match draction_app_core::DractionRuntime::bootstrap().await {
                Ok(runtime) => Message::Bootstrapped(Ok(runtime)),
                // A second instance: ask the running one to show its window,
                // then exit.
                Err(e) if matches!(
                    e.downcast_ref::<draction_app_core::LockError>(),
                    Some(draction_app_core::LockError::AlreadyRunning { .. })
                ) => match handoff_to_running_instance().await {
                    Ok(()) => {
                        tracing::info!("Handed over to the running instance; exiting");
                        std::process::exit(0);
                    }
                    Err(he) => Message::Bootstrapped(Err(he.to_string())),
                },
                Err(e) => Message::Bootstrapped(Err(e.to_string())),
            }
        },
        |message| message,
    );

    // The OS theme mode, so `"system"` resolves to light or dark at once.
    let system_theme = iced::system::theme().map(Message::SystemTheme);

    // Decode the 64 sprite frames to RGBA on a background thread so the
    // overlay's (and the previews') first frame finds the `from_rgba` handles
    // ready instead of blocking on the decode.
    std::thread::spawn(crate::overlay::sprite::warm);

    // The tray icon and the macOS app menu need the event loop running on the
    // main thread, so they wait for this message instead of boot.
    let desktop_integration = Task::perform(async {}, |_| Message::DesktopIntegration);

    (
        App::default(),
        Task::batch([bootstrap, system_theme, desktop_integration]),
    )
}

/// Ask the running instance — found through the lifecycle state file — to
/// show its window. The second instance exits once the request lands.
async fn handoff_to_running_instance() -> anyhow::Result<()> {
    let base_dir = draction_app_core::single_instance::resolve_base_dir()?;
    draction_app_core::single_instance::request_show_window(&base_dir).await
}

fn update(state: &mut App, message: Message) -> Task<Message> {
    app_update::update(state, message)
}

fn view(state: &App, window: window::Id) -> Element<'_, Message> {
    // The overlay window draws Draky; the snapshot sheet window draws the
    // contact sheet; the snapshot GIF window draws one animation frame; every
    // other window draws the shell.
    if state.overlay.borrow().window_id == Some(window) {
        crate::overlay::view::view(state)
    } else if state
        .snapshot
        .as_ref()
        .and_then(|run| run.sheet_window)
        == Some(window)
    {
        crate::snapshot_sheet::view()
    } else if state
        .snapshot
        .as_ref()
        .and_then(|run| run.anim_window)
        == Some(window)
    {
        crate::snapshot::anim_view(state)
    } else if state
        .snapshot
        .as_ref()
        .and_then(|run| run.flicker.as_ref().and_then(|f| f.window))
        == Some(window)
    {
        crate::snapshot_flicker::view(state)
    } else if state
        .snapshot
        .as_ref()
        .and_then(|run| run.flicker_lottie.as_ref().and_then(|f| f.window))
        == Some(window)
    {
        crate::snapshot_flicker_lottie::view(state)
    } else {
        shell::view(state, state.tokens())
    }
}

/// The theme follows the settings: `theme` picks the scheme, `accent_color`
/// becomes the palette primary. The overlay window is transparent so the
/// desktop shows through behind Draky.
fn theme(state: &App, window: window::Id) -> Option<Theme> {
    if state.overlay.borrow().window_id == Some(window) {
        return Some(overlay_theme());
    }
    Some(state.tokens().iced_theme())
}

/// The overlay window's theme: a transparent background, so the window paints
/// nothing of its own and only the sprite is visible.
fn overlay_theme() -> Theme {
    Theme::custom(
        "draction-overlay",
        iced::theme::Palette {
            background: iced::Color::TRANSPARENT,
            text: iced::Color::WHITE,
            primary: iced::Color::WHITE,
            success: iced::Color::WHITE,
            warning: iced::Color::WHITE,
            danger: iced::Color::WHITE,
        },
    )
}

/// The window's clear colour comes from the style, so the transparent overlay
/// theme must carry through to it.
fn style(_state: &App, theme: &Theme) -> iced::theme::Style {
    let palette = theme.palette();
    iced::theme::Style {
        background_color: palette.background,
        text_color: palette.text,
    }
}

fn subscription(state: &App) -> iced::Subscription<Message> {
    app_subscription::subscription(state)
}
