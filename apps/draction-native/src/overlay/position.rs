//! Overlay window position persistence and corner snapping.
//!
//! The overlay's last position is stored in `<base_dir>/ui_state.json` so it
//! survives a restart. With `draky_snap_to_corner` the window is moved to the
//! screen corner it is closest to (with a margin) after a drag, and it is
//! always clamped so the whole window stays on a visible monitor.
//!
//! The geometry helpers are pure functions of plain `[f32; 2]` arrays so they
//! are easy to unit-test; the app layer converts to and from iced's `Point`
//! and `Size`.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The file that persists the overlay position, `<base_dir>/ui_state.json`.
pub const UI_STATE_FILE: &str = "ui_state.json";

/// The corner-snap margin, 24 px, per the step-4 spec.
pub const SNAP_MARGIN: f32 = 24.0;

/// How long the corner-snap animation takes.
pub const SNAP_DURATION: Duration = Duration::from_millis(200);

/// The overlay's default top-left position when it was never moved, matching
/// the Tauri window definition (`x=100, y=100`).
pub const DEFAULT_POSITION: [f32; 2] = [100.0, 100.0];

/// The persisted UI state.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct UiState {
    /// The overlay window's top-left position in logical pixels, if it was
    /// ever moved. `None` means "never placed", so the app picks a default.
    #[serde(default)]
    pub overlay_position: Option<[f32; 2]>,
    /// The Draky "Animation style" (step 8-3). Stored in the native app's own
    /// file so old `settings.json` files and the Tauri app keep working.
    #[serde(default)]
    pub animation_style: crate::overlay::lottie::AnimationStyle,
}

/// Load the UI state from `<base_dir>/ui_state.json`.
///
/// A missing, unreadable or malformed file yields the default (no stored
/// position) rather than failing: the overlay simply opens at its default spot.
pub fn load(base_dir: &Path) -> UiState {
    std::fs::read_to_string(base_dir.join(UI_STATE_FILE))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Save the UI state to `<base_dir>/ui_state.json`.
pub fn save(base_dir: &Path, state: &UiState) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(base_dir.join(UI_STATE_FILE), raw).map_err(|e| e.to_string())
}

/// The top-left position the window should take to sit in the corner it is
/// closest to, inset by [`SNAP_MARGIN`].
///
/// `window_pos` is the window's current top-left and `window_size` /
/// `monitor_size` are in logical pixels. "Closest" compares the window's
/// centre against the monitor's midpoint on each axis.
pub fn nearest_corner(
    window_pos: [f32; 2],
    window_size: [f32; 2],
    monitor_size: [f32; 2],
) -> [f32; 2] {
    let centre_x = window_pos[0] + window_size[0] / 2.0;
    let centre_y = window_pos[1] + window_size[1] / 2.0;
    let x = if centre_x < monitor_size[0] / 2.0 {
        SNAP_MARGIN
    } else {
        (monitor_size[0] - window_size[0] - SNAP_MARGIN).max(0.0)
    };
    let y = if centre_y < monitor_size[1] / 2.0 {
        SNAP_MARGIN
    } else {
        (monitor_size[1] - window_size[1] - SNAP_MARGIN).max(0.0)
    };
    [x, y]
}

/// Clamp a window position so the whole window stays on the monitor.
///
/// A window larger than the monitor is pinned to the top-left corner.
pub fn clamp_to_monitor(
    window_pos: [f32; 2],
    window_size: [f32; 2],
    monitor_size: [f32; 2],
) -> [f32; 2] {
    let max_x = (monitor_size[0] - window_size[0]).max(0.0);
    let max_y = (monitor_size[1] - window_size[1]).max(0.0);
    [
        window_pos[0].clamp(0.0, max_x),
        window_pos[1].clamp(0.0, max_y),
    ]
}

/// The position part-way through the corner-snap animation.
///
/// `elapsed` is the time since the snap started; the motion eases out over
/// [`SNAP_DURATION`], so it arrives at `to` quickly and settles gently. At or
/// past the duration the position is exactly `to`.
pub fn snap_position(
    from: [f32; 2],
    to: [f32; 2],
    elapsed: Duration,
) -> [f32; 2] {
    let t = (elapsed.as_secs_f32() / SNAP_DURATION.as_secs_f32()).clamp(0.0, 1.0);
    // Ease-out quadratic: fast at the start, gentle at the end.
    let ease = 1.0 - (1.0 - t) * (1.0 - t);
    [
        from[0] + (to[0] - from[0]) * ease,
        from[1] + (to[1] - from[1]) * ease,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: [f32; 2] = [300.0, 300.0];
    const MONITOR: [f32; 2] = [1920.0, 1080.0];

    #[test]
    fn nearest_corner_picks_the_closest_corner() {
        // Centre in the top-left quadrant.
        assert_eq!(
            nearest_corner([100.0, 100.0], WINDOW, MONITOR),
            [SNAP_MARGIN, SNAP_MARGIN]
        );
        // Centre in the bottom-right quadrant.
        assert_eq!(
            nearest_corner([1500.0, 800.0], WINDOW, MONITOR),
            [
                MONITOR[0] - WINDOW[0] - SNAP_MARGIN,
                MONITOR[1] - WINDOW[1] - SNAP_MARGIN
            ]
        );
        // Centre in the top-right quadrant.
        assert_eq!(
            nearest_corner([1500.0, 100.0], WINDOW, MONITOR),
            [MONITOR[0] - WINDOW[0] - SNAP_MARGIN, SNAP_MARGIN]
        );
    }

    /// Regression cover for the brief's "snap to each corner": every quadrant
    /// resolves to a distinct, on-monitor corner inset by the margin.
    #[test]
    fn nearest_corner_resolves_all_four_corners() {
        let right = MONITOR[0] - WINDOW[0] - SNAP_MARGIN;
        let bottom = MONITOR[1] - WINDOW[1] - SNAP_MARGIN;
        // A point well inside each quadrant's half of the monitor.
        let cases: [([f32; 2], [f32; 2]); 4] = [
            ([100.0, 100.0], [SNAP_MARGIN, SNAP_MARGIN]),                       // top-left
            ([1500.0, 100.0], [right, SNAP_MARGIN]),                            // top-right
            ([100.0, 900.0], [SNAP_MARGIN, bottom]),                           // bottom-left
            ([1500.0, 900.0], [right, bottom]),                                 // bottom-right
        ];
        for (pos, expected) in cases {
            assert_eq!(nearest_corner(pos, WINDOW, MONITOR), expected, "corner for {pos:?}");
            // Every snap target keeps the window fully on the monitor.
            let clamped = clamp_to_monitor(expected, WINDOW, MONITOR);
            assert_eq!(clamped, expected, "snap target {expected:?} must already be on-monitor");
        }
        // The four corners are distinct.
        let mut corners: Vec<[f32; 2]> = cases.iter().map(|(_, c)| *c).collect();
        corners.sort_by(|a, b| a.partial_cmp(b).unwrap());
        corners.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3);
        assert_eq!(corners.len(), 4, "the four snap corners must be distinct");
    }

    #[test]
    fn clamp_keeps_the_window_on_the_monitor() {
        assert_eq!(clamp_to_monitor([-50.0, -50.0], WINDOW, MONITOR), [0.0, 0.0]);
        assert_eq!(
            clamp_to_monitor([2000.0, 2000.0], WINDOW, MONITOR),
            [MONITOR[0] - WINDOW[0], MONITOR[1] - WINDOW[1]]
        );
        // Already inside: unchanged.
        assert_eq!(clamp_to_monitor([500.0, 400.0], WINDOW, MONITOR), [500.0, 400.0]);
    }

    #[test]
    fn a_window_larger_than_the_monitor_pins_to_the_corner() {
        let big = [3000.0, 2000.0];
        assert_eq!(clamp_to_monitor([100.0, 100.0], big, MONITOR), [0.0, 0.0]);
    }

    #[test]
    fn ui_state_round_trips_through_json() {
        let dir = tempfile::tempdir().expect("a temp directory");
        let state = UiState {
            overlay_position: Some([120.0, 80.0]),
            ..Default::default()
        };
        save(dir.path(), &state).expect("the save succeeds");
        assert_eq!(load(dir.path()), state);
    }

    /// A `ui_state.json` written before step 8-3 has no `animation_style`
    /// field; it must still parse, defaulting the style.
    #[test]
    fn an_old_ui_state_without_animation_style_parses() {
        let dir = tempfile::tempdir().expect("a temp directory");
        std::fs::write(
            dir.path().join(UI_STATE_FILE),
            r#"{"overlay_position":[10.0,20.0]}"#,
        )
        .unwrap();
        let state = load(dir.path());
        assert_eq!(state.overlay_position, Some([10.0, 20.0]));
        assert_eq!(
            state.animation_style,
            crate::overlay::lottie::AnimationStyle::default()
        );
    }

    #[test]
    fn a_missing_or_malformed_ui_state_is_the_default() {
        let dir = tempfile::tempdir().expect("a temp directory");
        assert_eq!(load(dir.path()), UiState::default());

        std::fs::write(dir.path().join(UI_STATE_FILE), "not json").unwrap();
        assert_eq!(load(dir.path()), UiState::default());
    }

    #[test]
    fn the_snap_animation_eases_out_to_the_target() {
        let from = [0.0, 0.0];
        let to = [100.0, 50.0];
        // At the start it is still at `from`.
        assert_eq!(snap_position(from, to, Duration::ZERO), [0.0, 0.0]);
        // Halfway through the eased time it has covered more than half the
        // distance (ease-out is fast at the start).
        let mid = snap_position(from, to, SNAP_DURATION / 2);
        assert!(mid[0] > 50.0, "ease-out covers >50% in the first half");
        // At and past the duration it is exactly at `to`.
        assert_eq!(snap_position(from, to, SNAP_DURATION), [100.0, 50.0]);
        assert_eq!(
            snap_position(from, to, SNAP_DURATION * 3),
            [100.0, 50.0]
        );
    }
}