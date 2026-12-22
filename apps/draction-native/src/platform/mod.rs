//! Platform integration for the native shell (step 5).
//!
//! - [`login_item`]: the launch-at-login LaunchAgent plist (macOS).
//! - [`dock`]: the macOS Dock icon click brings the main window back.
//! - [`window`]: the macOS window hide/show behind "closing the main window
//!   hides it".
//!
//! The modules that only make sense on macOS are gated; the rest of the app
//! calls them through the same names on every platform where they exist.

pub mod login_item;

#[cfg(target_os = "macos")]
pub mod dock;
#[cfg(target_os = "macos")]
pub mod window;
