//! The overlay window's messages: the Draky previews, the window events
//! (press, hover, drop, move, tick) and the window lifecycle (open, close,
//! settle, snap), plus the drop-behavior routing of an overlay ingest.

use std::time::Instant;

use draction_app_core::IngestResult;

use crate::app::{App, IngestError, Message, draky_scale};
use crate::i18n::Locale;
use crate::overlay::behavior::{self, Personality};
use crate::overlay::platform;
use crate::overlay::position;
use crate::overlay::BASE_SIZE;

use super::tray;

/// The overlay-domain messages.
pub(super) fn handle(state: &mut App, message: &Message) -> Option<iced::Task<Message>> {
    match message {
        Message::DrakyWave => {
            state.draky_preview.wave();
            Some(iced::Task::none())
        }
        Message::DrakyPreviewTick => {
            state.draky_preview.tick();
            Some(iced::Task::none())
        }
        Message::OverlayPressed => Some(overlay_pressed(state)),
        Message::OverlayOpenMain => match state.window_id {
            Some(main) => Some(iced::window::gain_focus(main)),
            None => Some(iced::Task::none()),
        },
        Message::OverlayFilesHovered => {
            state.overlay.borrow_mut().hover();
            Some(iced::Task::none())
        }
        Message::OverlayFilesHoveredLeft => {
            state.overlay.borrow_mut().leave();
            Some(iced::Task::none())
        }
        Message::OverlayFileDropped(path) => {
            state.overlay.borrow_mut().mark_activity();
            // The first file of the batch starts the eat: the flow moves to
            // Eating, the chew frames follow the file type and the reaction
            // bubble shows. Later files just join the batch.
            if state.drop_batch.paths.is_empty() {
                let is_dir = path.is_dir();
                let (personality, locale) = overlay_voice(state);
                let generation =
                    state.overlay.borrow_mut().drop_started(path, is_dir, personality, locale);
                state.drop_batch.set_overlay_generation(generation);
            }
            state.drop_batch.push(path.clone());
            Some(iced::Task::none())
        }
        Message::OverlayWindowOpened => Some(overlay_window_opened(state)),
        Message::OverlayWindowClosed => {
            state.overlay.borrow_mut().window_id = None;
            Some(iced::Task::none())
        }
        Message::OverlayMoved(point) => {
            state.overlay.borrow_mut().record_move([point.x, point.y]);
            Some(iced::Task::none())
        }
        // The sprite widget drives the animation clock; this message only
        // rebuilds the view after a behavior transition it detected.
        Message::OverlayViewRefresh => Some(iced::Task::none()),
        Message::OverlaySettleCheck => Some(overlay_settle(state)),
        Message::OverlaySnapStep => Some(overlay_snap_step(state)),
        Message::OverlayMonitorSize(size) => {
            state.overlay.borrow_mut().set_monitor_size(size.map(|s| [s.width, s.height]));
            Some(iced::Task::none())
        }
        _ => None,
    }
}

/// The personality and locale the overlay's phrases use.
pub(super) fn overlay_voice(state: &App) -> (Personality, Locale) {
    let personality = state
        .settings
        .as_ref()
        .map(|s| Personality::from_setting(&s.draky_personality))
        .unwrap_or_default();
    (personality, state.locale())
}

/// The message an ingest error carries into the overlay's fail phrase. A
/// refusal is localized from its structured fields, never the core's English
/// message (step 7-3).
fn error_message(state: &App, error: &IngestError) -> String {
    match error {
        IngestError::Other(msg) => msg.clone(),
        IngestError::ConfirmationRefused {
            kind,
            code,
            file_count,
        } => crate::i18n::confirmation_refused_toast(
            state.locale(),
            kind.as_str(),
            code,
            *file_count,
        ),
    }
}

/// Route an overlay drop's ingest result into the behavior flow: classify it,
/// feed the flow (which enforces the eating minimum and the `RUN_FAILED` veto)
/// and let the overlay show the outcome toast.
pub(super) fn ingest_finished(
    state: &mut App,
    generation: u64,
    dropped: usize,
    result: Result<Vec<IngestResult>, IngestError>,
) -> iced::Task<Message> {
    let verdict = match &result {
        Ok(results) => behavior::classify(dropped, results),
        // A user-cancelled batch is information, not a failure: Draky returns
        // to idle without a fail reaction (step 7-3).
        Err(IngestError::ConfirmationRefused { code, .. })
            if *code == crate::safety_reason::CONFIRMATION_DECLINED =>
        {
            behavior::Verdict::Cancelled
        }
        Err(error) => behavior::classify_error(&error_message(state, error)),
    };
    let (personality, locale) = overlay_voice(state);
    let (toast_on_success, toast_on_failure) = state
        .settings
        .as_ref()
        .map(|s| (s.toast_on_success, s.toast_on_failure))
        .unwrap_or((true, true));

    state.overlay.borrow_mut().ingest_finished(
        generation,
        verdict,
        personality,
        locale,
        toast_on_success,
        toast_on_failure,
    );
    // The undo flag on the tray menu follows the remembered event.
    tray::sync_tray(state);
    // The matched rule may have created a run; refresh the lists.
    state.refresh()
}

/// A left press on the overlay: a double click opens the main window, a single
/// press drags it. The drag is a modal loop that ends on release, so the second
/// press of a double click still arrives here and is recognised.
fn overlay_pressed(state: &mut App) -> iced::Task<Message> {
    let double = state.overlay.borrow_mut().register_press(Instant::now());
    state.overlay.borrow_mut().mark_activity();

    if double {
        return super::window::show_main_window(state);
    }
    state.overlay.borrow_mut().begin_drag();
    match state.overlay.borrow().window_id {
        Some(overlay) => iced::window::drag(overlay),
        None => iced::Task::none(),
    }
}

/// The overlay window finished opening: greet with a wave, apply the macOS
/// platform tweaks and learn the monitor size for the clamp and the snap.
fn overlay_window_opened(state: &mut App) -> iced::Task<Message> {
    let Some(overlay) = state.overlay.borrow().window_id else {
        return iced::Task::none();
    };
    // The overlay greets with a wave each time it opens, mirroring React's
    // wave-on-mount.
    state.overlay.borrow_mut().greet();
    let tweaks = iced::Task::batch([
        platform::apply(overlay).discard(),
        iced::window::monitor_size(overlay).map(Message::OverlayMonitorSize),
    ]);
    // Snapshot mode: capture the overlay window once it has rendered.
    if matches!(
        state.snapshot.as_ref().map(|run| &run.stage),
        Some(crate::snapshot::Stage::Overlay)
    ) {
        return iced::Task::batch([tweaks, crate::snapshot::settle()]);
    }
    tweaks
}

/// The drag has been still long enough: clamp to the monitor, then snap to the
/// nearest corner (when enabled) or persist where the drag left it.
fn overlay_settle(state: &mut App) -> iced::Task<Message> {
    if !state.overlay.borrow().settle_due() {
        return iced::Task::none();
    }
    state.overlay.borrow_mut().move_pending = false;
    // The drag is over: later `Moved` events (the snap animation's own) no
    // longer count towards a settle.
    state.overlay.borrow_mut().dragging = false;

    let Some(pos) = state.overlay.borrow().position else {
        return iced::Task::none();
    };
    let scale = draky_scale(state.settings.as_ref());
    let window_size = [BASE_SIZE * scale, BASE_SIZE * scale];

    // Clamp to the monitor the window is on.
    let pos = match state.overlay.borrow().monitor_size() {
        Some(monitor) => position::clamp_to_monitor(pos, window_size, monitor),
        None => pos,
    };
    state.overlay.borrow_mut().position = Some(pos);

    let snap_enabled = state
        .settings
        .as_ref()
        .is_some_and(|s| s.draky_snap_to_corner);
    // Read the size first: a borrow in the `if let` would live through the whole
    // block and make the `borrow_mut` below panic.
    let monitor = state.overlay.borrow().monitor_size();
    if snap_enabled && let Some(monitor) = monitor {
        let target = position::nearest_corner(pos, window_size, monitor);
        state.overlay.borrow_mut().start_snap(target);
        return iced::Task::none();
    }

    // No snap: persist where the drag left it.
    persist_overlay_position(state);
    iced::Task::none()
}

/// One step of the corner-snap animation; persists the position once it lands.
fn overlay_snap_step(state: &mut App) -> iced::Task<Message> {
    let Some(overlay) = state.overlay.borrow().window_id else {
        return iced::Task::none();
    };
    let Some(pos) = state.overlay.borrow_mut().snap_step() else {
        return iced::Task::none();
    };

    let task = iced::window::move_to(overlay, iced::Point::new(pos[0], pos[1]));
    if !state.overlay.borrow().snapping() {
        // This step landed the snap: persist the final position.
        persist_overlay_position(state);
    }
    task
}

/// Open the overlay window at the persisted position, or the default.
/// Crate-visible: the snapshot flow opens it for the overlay screenshot.
pub(crate) fn open_overlay(state: &mut App) -> iced::Task<Message> {
    if state.overlay.borrow().window_id.is_some() {
        return iced::Task::none();
    }

    let scale = draky_scale(state.settings.as_ref());
    let size = BASE_SIZE * scale;

    // The persisted position, if the overlay was ever moved.
    let persisted = state
        .runtime
        .as_ref()
        .and_then(|runtime| position::load(&runtime.base_dir).overlay_position);
    state.overlay.borrow_mut().position = persisted;
    let position = persisted.unwrap_or(position::DEFAULT_POSITION);

    let always_on_top = state
        .settings
        .as_ref()
        .is_some_and(|s| s.draky_always_on_top);

    let (id, opened) = iced::window::open(iced::window::Settings {
        size: iced::Size::new(size, size),
        position: iced::window::Position::Specific(iced::Point::new(
            position[0], position[1],
        )),
        decorations: false,
        transparent: true,
        resizable: false,
        level: if always_on_top {
            iced::window::Level::AlwaysOnTop
        } else {
            iced::window::Level::Normal
        },
        ..iced::window::Settings::default()
    });
    state.overlay.borrow_mut().window_id = Some(id);
    // The open task completes once the window exists, which is the reliable
    // signal to apply the platform tweaks (the window-event stream restarts
    // when the overlay id changes, so it is not a safe trigger).
    opened.map(|_| Message::OverlayWindowOpened)
}

/// Close the overlay window.
pub(super) fn close_overlay(state: &mut App) -> iced::Task<Message> {
    match state.overlay.borrow_mut().window_id.take() {
        Some(id) => iced::window::close(id),
        None => iced::Task::none(),
    }
}

/// Write the overlay's current position to `<base_dir>/ui_state.json`.
fn persist_overlay_position(state: &mut App) {
    let Some(runtime) = state.runtime.as_ref() else {
        return;
    };
    let Some(pos) = state.overlay.borrow().position else {
        return;
    };
    let mut ui_state = position::load(&runtime.base_dir);
    ui_state.overlay_position = Some(pos);
    if let Err(error) = position::save(&runtime.base_dir, &ui_state) {
        tracing::warn!(%error, "overlay position save failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dropping Draky with "snap to corner" on (the default) must start the
    /// snap. It used to panic with "RefCell already borrowed" and abort the app.
    #[test]
    fn settling_a_drag_starts_the_corner_snap() {
        let mut state = App {
            settings: Some(Default::default()),
            ..App::default()
        };
        assert!(state.settings.as_ref().is_some_and(|s| s.draky_snap_to_corner));
        {
            let mut overlay = state.overlay.borrow_mut();
            overlay.set_monitor_size(Some([1920.0, 1080.0]));
            overlay.begin_drag();
            overlay.record_move([300.0, 200.0]);
        }
        std::thread::sleep(crate::overlay::SETTLE_DELAY + std::time::Duration::from_millis(20));

        let _ = overlay_settle(&mut state);

        assert!(state.overlay.borrow().snapping());
    }

    /// A drag that leaves the monitor is clamped back onto it before the snap
    /// (multi-monitor bounds): the settled position stays within the monitor.
    #[test]
    fn settling_clamps_a_drag_that_left_the_monitor() {
        let mut state = App {
            settings: Some(Default::default()),
            ..App::default()
        };
        let monitor = [1920.0, 1080.0];
        {
            let mut overlay = state.overlay.borrow_mut();
            overlay.set_monitor_size(Some(monitor));
            overlay.begin_drag();
            // Far off the bottom-right of the monitor.
            overlay.record_move([5000.0, 5000.0]);
        }
        std::thread::sleep(crate::overlay::SETTLE_DELAY + std::time::Duration::from_millis(20));

        let _ = overlay_settle(&mut state);

        let scale = draky_scale(state.settings.as_ref());
        let window_size = [BASE_SIZE * scale, BASE_SIZE * scale];
        let pos = state.overlay.borrow().position.expect("a settled position");
        let clamped = position::clamp_to_monitor(pos, window_size, monitor);
        assert_eq!(
            pos, clamped,
            "the settled position must be clamped onto the monitor"
        );
    }

    /// With "snap to corner" off, settling persists the drag's position and does
    /// not start a snap animation.
    #[test]
    fn settling_without_snap_persists_and_does_not_snap() {
        let mut state = App {
            settings: Some(draction_domain::settings::Settings {
                draky_snap_to_corner: false,
                ..Default::default()
            }),
            ..App::default()
        };
        {
            let mut overlay = state.overlay.borrow_mut();
            overlay.set_monitor_size(Some([1920.0, 1080.0]));
            overlay.begin_drag();
            overlay.record_move([400.0, 300.0]);
        }
        std::thread::sleep(crate::overlay::SETTLE_DELAY + std::time::Duration::from_millis(20));

        let _ = overlay_settle(&mut state);

        assert!(
            !state.overlay.borrow().snapping(),
            "snap is off, so no snap animation may start"
        );
    }
}
