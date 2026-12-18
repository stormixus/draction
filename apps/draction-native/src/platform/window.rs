//! The macOS window hide/show behind "closing the main window hides it"
//! (step 5, item 4).
//!
//! winit has no hide API, so the `NSWindow` behind the window handle is
//! ordered out (`orderOut:`) and back (`makeKeyAndOrderFront:`) — the same
//! AppKit calls the Tauri app's `window.hide()` / `window.show()` make. iced
//! runs window actions on the main thread, which is where AppKit window
//! properties may be set.

use objc2_app_kit::{NSView, NSWindow};
use raw_window_handle::{RawWindowHandle, WindowHandle};

/// Order the window out of sight; it stays alive and keeps its state.
pub fn hide(window_id: iced::window::Id) -> iced::Task<()> {
    iced::window::run(window_id, |window| {
        let Ok(handle) = window.window_handle() else {
            return;
        };
        with_ns_window(handle, |ns_window| {
            ns_window.orderOut(None);
        });
    })
}

/// Order the window back to the front and make it key.
pub fn show(window_id: iced::window::Id) -> iced::Task<()> {
    iced::window::run(window_id, |window| {
        let Ok(handle) = window.window_handle() else {
            return;
        };
        with_ns_window(handle, |ns_window| {
            ns_window.makeKeyAndOrderFront(None);
        });
    })
}

/// Run `f` with the `NSWindow` behind `handle`, if it is an AppKit handle.
fn with_ns_window(handle: WindowHandle, f: impl FnOnce(&NSWindow)) {
    // The handle is AppKit on macOS; any other platform has nothing to do.
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };

    // SAFETY: winit owns the view (and its window) for the whole callback,
    // so the pointer is a live `NSView`; objc2 extern classes are
    // pointer-compatible with the Objective-C object they represent.
    let ns_view: &NSView = unsafe { &*appkit.ns_view.as_ptr().cast::<NSView>() };
    if let Some(ns_window) = ns_view.window() {
        // SAFETY: window properties may only be set on the main thread,
        // which is where iced runs window actions. `Retained<NSWindow>`
        // derefs to the `NSWindow`.
        f(&ns_window);
    }
}
