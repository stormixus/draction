//! The overlay window's macOS platform tweaks.
//!
//! The overlay must not cast a shadow and must stay visible on every Space
//! (and be allowed to accompany a fullscreen window). AppKit exposes these as
//! `NSWindow` properties. iced hands out the raw window handle through
//! [`iced::window::run`], so this module reaches the `NSWindow` behind the
//! handle and sets them. On other platforms it is a no-op.

/// Apply the overlay window's macOS platform tweaks.
///
/// iced runs window actions on the main thread, which is where AppKit window
/// properties may be set. No-op on non-macOS platforms.
#[cfg(target_os = "macos")]
pub fn apply(window_id: iced::window::Id) -> iced::Task<()> {
    use objc2_app_kit::{NSView, NSWindowCollectionBehavior};
    use raw_window_handle::RawWindowHandle;

    iced::window::run(window_id, |window| {
        // The handle is AppKit on macOS; an error or any other platform means
        // there is nothing to tweak.
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
            return;
        };

        // SAFETY: winit owns the view (and its window) for the whole callback,
        // so the pointer is a live `NSView`. objc2 extern classes are
        // pointer-compatible with the Objective-C object they represent.
        let ns_view: &NSView =
            unsafe { &*appkit.ns_view.as_ptr().cast::<NSView>() };

        if let Some(ns_window) = ns_view.window() {
            // SAFETY: window properties may only be set on the main thread,
            // which is where iced runs window actions.
            unsafe {
                ns_window.setHasShadow(false);
                ns_window.setCollectionBehavior(
                    NSWindowCollectionBehavior::CanJoinAllSpaces
                        | NSWindowCollectionBehavior::FullScreenAuxiliary,
                );
            }
        }
    })
}

/// No-op on non-macOS platforms.
#[cfg(not(target_os = "macos"))]
pub fn apply(_window_id: iced::window::Id) -> iced::Task<()> {
    iced::Task::none()
}