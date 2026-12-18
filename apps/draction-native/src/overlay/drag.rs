//! The overlay's window-drag methods: double-click detection, the monitor
//! size, the drag bookkeeping and the corner-snap animation.

use std::time::{Duration, Instant};

use super::{Overlay, position};
use super::{SETTLE_DELAY, Snap};

impl Overlay {
    /// Whether a left press at `now` is a double click (two presses within
    /// 300 ms). Records the press either way.
    pub fn register_press(&mut self, now: Instant) -> bool {
        let double = self
            .last_press
            .is_some_and(|prev| now.duration_since(prev) < Duration::from_millis(300));
        self.last_press = Some(now);
        double
    }

    /// Record the monitor the window is on, for the clamp and the snap.
    pub fn set_monitor_size(&mut self, size: Option<[f32; 2]>) {
        self.monitor_size = size;
    }

    /// The monitor size, if it has arrived.
    pub fn monitor_size(&self) -> Option<[f32; 2]> {
        self.monitor_size
    }

    /// A left press started a window drag: moves now count towards the settle
    /// check.
    pub fn begin_drag(&mut self) {
        self.dragging = true;
    }

    /// Record a window move. Only moves during a drag count: the `Moved` event
    /// a window emits when it first opens is ignored, and so are the moves of
    /// the snap animation (which is time-based, not drag-based).
    pub fn record_move(&mut self, position: [f32; 2]) {
        if !self.dragging {
            return;
        }
        self.position = Some(position);
        if self.snap.is_none() {
            self.move_pending = true;
            self.last_move = Instant::now();
        }
    }

    /// Whether the drag has been still long enough to settle.
    pub fn settle_due(&self) -> bool {
        self.move_pending && self.last_move.elapsed() >= SETTLE_DELAY
    }

    /// Begin a corner-snap animation from the current position to `to`.
    pub fn start_snap(&mut self, to: [f32; 2]) {
        if let Some(from) = self.position {
            self.snap = Some(Snap {
                from,
                to,
                started: Instant::now(),
            });
        }
    }

    /// Advance the snap animation, returning the position to move to. `None`
    /// when no snap runs or it has finished (the caller then persists).
    pub fn snap_step(&mut self) -> Option<[f32; 2]> {
        let snap = self.snap.as_ref()?;
        // Copy the fields out so the borrow of `self.snap` ends before the
        // assignment below.
        let from = snap.from;
        let to = snap.to;
        let started = snap.started;

        let elapsed = started.elapsed();
        let position = position::snap_position(from, to, elapsed);
        if elapsed >= position::SNAP_DURATION {
            self.snap = None;
            self.position = Some(to);
        } else {
            self.position = Some(position);
        }
        Some(position)
    }

    /// Whether a corner-snap animation is running.
    pub fn snapping(&self) -> bool {
        self.snap.is_some()
    }
}