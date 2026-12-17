//! The Draky overlay: sprite table, animation engine and (from a later step)
//! the overlay window.
//!
//! `anim` is the pure animation engine (no iced types); `sprite` is the embedded
//! frame table. The settings-pane previews consume both; the overlay window
//! itself arrives in a later sub-step.

pub mod anim;
pub mod preview;
pub mod sprite;
