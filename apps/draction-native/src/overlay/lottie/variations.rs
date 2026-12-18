//! The idle-variation scheduler for the Draky Lottie player (step 9-1).
//!
//! While Draky idles, the [`ClipPlayer`](super::anim::ClipPlayer) plays the
//! idle loop. On top of it, small one-shot variations — a blink, a look
//! around, a tail sway — fire from timers with random gaps, so the idle never
//! looks metronomic. The gaps follow the sprite engine's idle behaviour:
//! blinks every [`BLINK_MIN_GAP`]..[`BLINK_MAX_GAP`] seconds, the bigger acts
//! every [`ACT_MIN_GAP`]..[`ACT_MAX_GAP`] seconds.
//!
//! Two rules the task names:
//! * the gaps are random (a seeded [`Rng`], so a run is reproducible);
//! * **never two at once** — a variation only starts when none is playing, and
//!   a timer that comes due during a variation waits for it to finish.
//!
//! The scheduler is pure: it owns no clock of its own, the caller passes the
//! current time in, which is what makes the timers testable with an injected
//! clock.

use crate::overlay::anim::spring::Rng;

/// Shortest gap between blinks, seconds (the sprite engine's `BLINK_MIN_GAP`).
pub const BLINK_MIN_GAP: f32 = 2.5;
/// Longest gap between blinks, seconds.
pub const BLINK_MAX_GAP: f32 = 6.0;
/// Shortest gap between the bigger idle acts, seconds.
pub const ACT_MIN_GAP: f32 = 12.0;
/// Longest gap between the bigger idle acts, seconds.
pub const ACT_MAX_GAP: f32 = 25.0;

/// The blink variation.
pub const BLINK: usize = 0;
/// The "look around" variation.
pub const LOOK: usize = 1;
/// The tail-sway variation.
pub const TAIL: usize = 2;
/// How many variations there are.
pub const COUNT: usize = 3;

/// The scheduler's decision for one tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decision {
    /// Which variation to play (`BLINK` / `LOOK` / `TAIL`).
    pub kind: usize,
    /// How long its clip runs, seconds.
    pub duration: f32,
}

/// The random-gap idle-variation timers. See the module docs.
pub struct Scheduler {
    rng: Rng,
    next_blink: f32,
    next_act: f32,
    /// The playing variation: `(kind, end time)`. `None` when idle.
    active: Option<(usize, f32)>,
}

impl Scheduler {
    /// A scheduler seeded with `seed`, its first gaps drawn from `now`.
    pub fn new(seed: u64, now: f32) -> Self {
        let mut rng = Rng::new(seed);
        let next_blink = now + rng.range(BLINK_MIN_GAP, BLINK_MAX_GAP);
        let next_act = now + rng.range(ACT_MIN_GAP, ACT_MAX_GAP);
        Self {
            rng,
            next_blink,
            next_act,
            active: None,
        }
    }

    /// Re-anchor both gaps to `now` and drop any playing variation. Called
    /// when Draky enters the idle state, so a stale timer from a previous
    /// state does not fire a variation the moment she settles.
    pub fn reschedule(&mut self, now: f32) {
        self.active = None;
        self.next_blink = now + self.rng.range(BLINK_MIN_GAP, BLINK_MAX_GAP);
        self.next_act = now + self.rng.range(ACT_MIN_GAP, ACT_MAX_GAP);
    }

    /// Drop a playing variation without re-anchoring the gaps. Used when
    /// Draky leaves the idle state, so a half-played variation stops.
    pub fn cancel(&mut self) {
        self.active = None;
    }

    /// The kind of the playing variation, if any.
    pub fn active_kind(&self) -> Option<usize> {
        self.active.map(|(kind, _)| kind)
    }

    /// Decide whether a variation should start at `now`.
    ///
    /// `available[kind]` says whether variation `kind` has a clip in the
    /// animation, `durations[kind]` how long it runs. Returns `None` when a
    /// variation is already playing (never two at once) or no timer is due.
    pub fn poll(
        &mut self,
        now: f32,
        available: [bool; COUNT],
        durations: [f32; COUNT],
    ) -> Option<Decision> {
        if self.active.is_some() {
            return None;
        }
        let kind = if now >= self.next_blink && available[BLINK] {
            BLINK
        } else if now >= self.next_act {
            // Prefer a random act; fall back to the other when one is missing.
            let first = if self.rng.chance(0.5) { LOOK } else { TAIL };
            let second = 3 - first; // LOOK (1) <-> TAIL (2)
            if available[first] {
                first
            } else if available[second] {
                second
            } else {
                return None;
            }
        } else {
            return None;
        };
        let duration = durations[kind].max(0.0);
        self.active = Some((kind, now + duration));
        Some(Decision { kind, duration })
    }

    /// The playing variation's clip finished at `now`: clear it and re-anchor
    /// that variation's own gap. The other timer keeps its schedule, so a
    /// variation that came due during the play starts on the next poll.
    pub fn finish(&mut self, now: f32) {
        let Some((kind, _)) = self.active.take() else {
            return;
        };
        match kind {
            BLINK => {
                self.next_blink = now + self.rng.range(BLINK_MIN_GAP, BLINK_MAX_GAP);
            }
            _ => {
                self.next_act = now + self.rng.range(ACT_MIN_GAP, ACT_MAX_GAP);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All three variations available, each 0.5 s long.
    fn avail() -> [bool; COUNT] {
        [true; COUNT]
    }
    fn durs() -> [f32; COUNT] {
        [0.5; COUNT]
    }

    /// A blink gap (start to start) stays inside the bounds over a long run.
    /// Only the blink variation is available, so no act can delay a blink and
    /// blur the measurement.
    #[test]
    fn blink_gaps_stay_in_bounds() {
        let mut sched = Scheduler::new(42, 0.0);
        let blink_only = [true, false, false];
        let mut last_start: Option<f32> = None;
        let mut now = 0.0;
        let mut blinks = 0;
        // 200 s at 60 fps.
        while now < 200.0 {
            now += 1.0 / 60.0;
            let Some(decision) = sched.poll(now, blink_only, durs()) else {
                continue;
            };
            assert_eq!(decision.kind, BLINK, "only the blink is available");
            if let Some(prev) = last_start {
                let gap = now - prev;
                // Start-to-start is the re-anchored gap plus the 0.5 s clip.
                assert!(
                    gap >= BLINK_MIN_GAP,
                    "blink gap {gap} below the {BLINK_MIN_GAP}s minimum"
                );
                assert!(
                    gap <= BLINK_MAX_GAP + 0.5 + 1.0 / 60.0,
                    "blink gap {gap} above the {BLINK_MAX_GAP}s maximum"
                );
            }
            last_start = Some(now);
            blinks += 1;
            // Play the variation out, then re-anchor.
            let end = now + decision.duration;
            while now < end {
                now += 1.0 / 60.0;
            }
            sched.finish(now);
        }
        assert!(blinks >= 30, "only {blinks} blinks in 200 s");
    }

    /// Never two variations at once: `poll` returns `None` while one plays.
    #[test]
    fn never_two_at_once() {
        let mut sched = Scheduler::new(7, 0.0);
        // Force the first poll to fire by winding the clock past both gaps.
        let mut now = ACT_MAX_GAP + 1.0;
        let first = sched.poll(now, avail(), durs());
        assert!(first.is_some(), "a variation should be due");
        // While it plays, no second variation may start.
        for _ in 0..100 {
            now += 1.0 / 60.0;
            assert!(
                sched.poll(now, avail(), durs()).is_none(),
                "a second variation started while one was playing"
            );
        }
        sched.finish(now);
        assert!(sched.active_kind().is_none());
    }

    /// `reschedule` re-anchors the gaps: nothing fires immediately after.
    #[test]
    fn reschedule_delays_the_first_variation() {
        let mut sched = Scheduler::new(3, 0.0);
        sched.reschedule(100.0);
        // Before the shortest blink gap, nothing is due (the act gap is longer).
        assert!(sched
            .poll(100.0 + BLINK_MIN_GAP - 0.5, avail(), durs())
            .is_none());
        // Past the longest blink gap a blink is due; the act gap (>= 12 s) is
        // still ahead, so the decision is the blink.
        let decision = sched.poll(100.0 + BLINK_MAX_GAP + 0.1, avail(), durs());
        assert_eq!(decision.map(|d| d.kind), Some(BLINK));
    }

    /// A missing variation clip is never chosen.
    #[test]
    fn missing_clips_are_never_chosen() {
        let mut sched = Scheduler::new(11, 0.0);
        sched.reschedule(0.0);
        let now = ACT_MAX_GAP + 1.0;
        // Only the tail exists: the act timer must pick it, never look/blink.
        let available = [false, false, true];
        let decision = sched.poll(now, available, durs());
        assert_eq!(decision.map(|d| d.kind), Some(TAIL));
    }
}
