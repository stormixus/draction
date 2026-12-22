//! The macOS Dock icon: clicking it while the main window is hidden brings
//! the window back (step 5, item 4).
//!
//! winit's app delegate does not implement `applicationShouldHandleReopen`,
//! so the method is added to the delegate's class at runtime. The handler
//! forwards a "show the main window" request through the tray's menu-event
//! channel; the iced subscription turns it into the usual tray action.
//!
//! This is deliberately conservative: if anything is missing (no delegate,
//! not on the main thread, a future winit that already implements the
//! method), [`install`] reports it and the app keeps running without the
//! Dock handler.

use objc2::runtime::{AnyObject, Sel};

/// Add the reopen handler to winit's app delegate. Call on the main thread
/// once the event loop runs, together with the other desktop integration.
pub fn install() -> Result<(), String> {
    use objc2::ffi;
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSApplication, NSApplicationDelegate};
    use objc2_foundation::MainThreadMarker;
    use std::ffi::CString;

    let mtm = MainThreadMarker::new().ok_or("the Dock handler needs the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let delegate = unsafe { app.delegate() }
        .ok_or("the app has no delegate to attach the reopen handler to")?;

    // `ProtocolObject` is `#[repr(C)]` with the `AnyObject` as its first
    // field, so a reference to it is the reference to the underlying object;
    // `object_getClass` then yields the delegate's own class.
    let obj_ptr = &*delegate as *const ProtocolObject<dyn NSApplicationDelegate>
        as *const ffi::objc_object;
    let cls = unsafe { ffi::object_getClass(obj_ptr) };

    let sel = Sel::register("applicationShouldHandleReopen:hasVisibleWindows:");
    // Return BOOL, then self, _cmd, the sender and the flag. The runtime uses
    // this string for introspection only; the call itself follows the C ABI.
    let types = CString::new("c@:@c").map_err(|e| e.to_string())?;
    let imp: ffi::IMP = Some(unsafe {
        std::mem::transmute::<
            unsafe extern "C" fn(&AnyObject, Sel, &AnyObject, bool) -> bool,
            unsafe extern "C" fn(),
        >(dock_reopen)
    });

    // `class_addMethod` does not overwrite an existing implementation, so a
    // future winit that grows the method keeps its own; the return value only
    // says whether the add happened.
    let added = unsafe { ffi::class_addMethod(cls as *mut _, sel.as_ptr(), imp, types.as_ptr()) };
    tracing::debug!(added, "the Dock reopen handler was added to the app delegate");
    Ok(())
}

/// The reopen handler: ask the app to show the main window, then report the
/// event as handled.
unsafe extern "C" fn dock_reopen(
    _this: &AnyObject,
    _sel: Sel,
    _sender: &AnyObject,
    _has_visible_windows: bool,
) -> bool {
    crate::tray::send_action(crate::tray::TrayAction::Open);
    true
}
