//! The pure drop → eat → outcome behavior logic for the Draky overlay.
//!
//! This module is the BEHAVIOR section of the step-4 spec turned into a state
//! machine with no iced types and no clock of its own: every method takes the
//! animation engine's virtual time (`Duration` since the overlay started), so
//! the whole flow is unit-testable headlessly.
//!
//! The [`DropFlow`] decides which [`Phase`] Draky is in. The app maps a phase
//! onto the animation engine's [`State`](crate::overlay::anim::State) and owns
//! the toasts, the progress ring and the phrases; this module only decides
//! *what* happens and *when*.
//!
//! The rules it encodes, straight from the spec:
//! - a drop starts eating, and eating is never left before the 900 ms minimum,
//!   even when the ingest finishes in 5 ms;
//! - the ingest result owns the transition; a result with an empty
//!   `inbox_path` (too large / skipped) or fewer results than dropped files is
//!   a failure;
//! - a `RUN_FAILED` from the event bus overrides a success;
//! - a watched-folder ingest triggers a short eat+burp;
//! - a second drop interrupts the first, and a stale verdict from the first is
//!   ignored.

use std::time::Duration;

use draction_app_core::IngestResult;

/// The minimum visible eating duration, mirroring the animation engine's
/// `EATING_MIN`. A verdict that arrives earlier is held until this has passed.
pub const EATING_MIN: Duration = Duration::from_millis(900);

/// What Draky is behaviorally doing with dropped files.
///
/// This is the drop-behavior phase, separate from the animation engine's full
/// state set (which also has hover, sleep and wave). The app maps each phase
/// onto the matching animation state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    /// Nothing is being ingested.
    #[default]
    Idle,
    /// Files are being ingested: the chew animation.
    Eating,
    /// The ingest succeeded: the burp (or a single hop).
    Success,
    /// The ingest failed: the shake and droop.
    Fail,
    /// A file was too large: the strain and shrug.
    TooBig,
}

/// The outcome of classifying one drop's ingest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Every dropped file landed in the Inbox.
    Success {
        /// How many files were ingested.
        files: usize,
    },
    /// Some files landed, others were rejected or produced no result. The spec
    /// treats this as a failure, but the toast can still report the counts.
    Partial {
        /// Files that landed in the Inbox.
        ok: usize,
        /// Files rejected (too large or skipped).
        rejected: usize,
        /// Dropped items that produced no result at all.
        missing: usize,
    },
    /// Everything was rejected because the files were too large.
    TooBig,
    /// The ingest failed outright.
    Failed {
        /// The first rejection or error message, if there is one.
        message: Option<String>,
    },
    /// The user cancelled the batch (a declined confirmation): information,
    /// not a failure. Draky returns to idle without a reaction (step 7-3).
    Cancelled,
}

impl Verdict {
    /// Whether this verdict is a success (used by the `RUN_FAILED` veto).
    pub fn is_success(&self) -> bool {
        matches!(self, Self::Success { .. })
    }

    /// The phase this verdict moves the flow to.
    pub fn phase(&self) -> Phase {
        match self {
            Self::Success { .. } => Phase::Success,
            Self::TooBig => Phase::TooBig,
            Self::Partial { .. } | Self::Failed { .. } => Phase::Fail,
            // A cancelled batch is not a failure: back to idle, no reaction.
            Self::Cancelled => Phase::Idle,
        }
    }
}

/// Whether an ingest action or error message says the file was too large.
///
/// The core's oversized rejection reads "File '…' (…) exceeds max size (… MB)"
/// and React also matches "too large" / "size exceeds" / "file size" in the
/// thrown error, so both spellings are accepted.
fn is_too_large(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("exceeds max size")
        || lower.contains("too large")
        || lower.contains("size exceeds")
        || lower.contains("file size")
}

/// Classify an ingest result set against the number of dropped items.
///
/// `dropped` is the number of top-level paths in the drop batch. A folder
/// expands into many files inside the core, so `results.len()` can exceed it;
/// the comparison only flags items that produced *no* result.
pub fn classify(dropped: usize, results: &[IngestResult]) -> Verdict {
    let ok = results
        .iter()
        .filter(|result| !result.inbox_path.is_empty())
        .count();
    let rejected = results.len() - ok;
    let missing = dropped.saturating_sub(results.len());

    if ok == 0 {
        // Nothing landed: too large if any rejection says so, else a failure.
        if results
            .iter()
            .any(|result| is_too_large(result.action.as_deref().unwrap_or("")))
        {
            return Verdict::TooBig;
        }
        return Verdict::Failed {
            message: results
                .first()
                .and_then(|result| result.action.clone())
                .filter(|action| !action.is_empty()),
        };
    }

    if rejected > 0 || missing > 0 {
        return Verdict::Partial {
            ok,
            rejected,
            missing,
        };
    }

    Verdict::Success { files: ok }
}

/// Classify an ingest error (the `Err` arm of `ingest_paths`).
///
/// Mirrors the React overlay, which inspects the thrown message for the
/// too-large keywords.
pub fn classify_error(error: &str) -> Verdict {
    if is_too_large(error) {
        Verdict::TooBig
    } else {
        Verdict::Failed {
            message: Some(error.to_string()),
        }
    }
}

/// The `draky_personality` setting, resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Personality {
    /// The React phrases ("Yum! Tucked into Inbox.").
    #[default]
    Friendly,
    /// Neutral, matter-of-fact phrasing.
    Professional,
    /// No phrases at all.
    Silent,
}

impl Personality {
    /// Resolve the raw `settings.draky_personality` value.
    pub fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "professional" => Self::Professional,
            "silent" => Self::Silent,
            _ => Self::Friendly,
        }
    }
}

/// The pure drop-behavior state machine. See the module docs.
#[derive(Debug, Clone, Default)]
pub struct DropFlow {
    phase: Phase,
    /// Bumped on every drop; a verdict carries the generation it belongs to so
    /// a stale result from an interrupted drop is ignored.
    generation: u64,
    /// When the current eating phase started, for the minimum-duration gate.
    eating_started: Option<Duration>,
    /// A verdict waiting for the eating minimum to elapse.
    pending: Option<Verdict>,
    /// A `RUN_FAILED` arrived for this drop: a later success is vetoed.
    run_failed: bool,
    /// `reduce_motion`: the overlay's animation tick is off, so the eating
    /// minimum (which protects an animation) is skipped and verdicts apply at
    /// once. The watched eat+burp is skipped too — it is pure animation.
    reduce_motion: bool,
}

impl DropFlow {
    /// A fresh flow, idle.
    pub fn new() -> Self {
        Self::default()
    }

    /// Push the `reduce_motion` flag. With it on, verdicts apply immediately
    /// and the watched eat+burp is skipped, because the overlay does not tick.
    pub fn set_reduce_motion(&mut self, reduce_motion: bool) {
        self.reduce_motion = reduce_motion;
    }

    /// The current phase.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The generation of the most recent drop, so the app can tell whether an
    /// ingest result is still current.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// A drop started: begin eating and return the generation the ingest must
    /// carry. Any pending verdict and the `RUN_FAILED` veto are cleared, so a
    /// second drop cleanly interrupts the first.
    pub fn drop(&mut self, now: Duration) -> u64 {
        self.generation += 1;
        self.phase = Phase::Eating;
        self.eating_started = Some(now);
        self.pending = None;
        self.run_failed = false;
        self.generation
    }

    /// The ingest result for `generation` arrived.
    ///
    /// A stale generation (an interrupted drop) is ignored. Otherwise the
    /// verdict is applied at once, or held until the eating minimum has
    /// elapsed. A `RUN_FAILED` veto downgrades a success to a failure.
    pub fn verdict(&mut self, generation: u64, verdict: Verdict, now: Duration) {
        if generation != self.generation {
            return;
        }
        let verdict = if self.run_failed && verdict.is_success() {
            Verdict::Failed { message: None }
        } else {
            verdict
        };

        // With reduce_motion the overlay does not tick, so the eating minimum
        // (which protects an animation) is skipped and the verdict applies at
        // once.
        if self.phase == Phase::Eating && !self.reduce_motion {
            let elapsed = now.saturating_sub(self.eating_started.unwrap_or(now));
            if elapsed >= EATING_MIN {
                self.apply(verdict);
            } else {
                self.pending = Some(verdict);
            }
        } else {
            self.apply(verdict);
        }
    }

    /// A `RUN_FAILED` from the event bus.
    ///
    /// It vetoes the current drop's success (a later success verdict is
    /// downgraded) and overrides a success that is already on screen with the
    /// fail phase. An eating phase is left alone: the ingest result owns that
    /// transition, and the veto flag downgrades its verdict when it lands.
    pub fn run_failed(&mut self) {
        self.run_failed = true;
        if self.phase == Phase::Success {
            self.phase = Phase::Fail;
            self.pending = None;
            self.eating_started = None;
        }
    }

    /// The user cancelled the batch (a declined confirmation): leave eating at
    /// once and return to idle, bypassing the eating minimum — the user said
    /// stop, so the chew is not protected. Clears the pending verdict and the
    /// `RUN_FAILED` veto (step 7-3).
    pub fn cancel(&mut self) {
        self.phase = Phase::Idle;
        self.pending = None;
        self.eating_started = None;
        self.run_failed = false;
    }

    /// A watched-folder ingest (`EVENT_INGESTED` with no local drop): a short
    /// eat+burp, only when nothing else is happening. Skipped under
    /// `reduce_motion`, which has no tick to play it back.
    pub fn watched_ingest(&mut self, now: Duration) {
        if self.reduce_motion || self.phase != Phase::Idle {
            return;
        }
        self.phase = Phase::Eating;
        self.eating_started = Some(now);
        self.pending = Some(Verdict::Success { files: 1 });
        self.run_failed = false;
    }

    /// Advance the clock: apply a held verdict once the eating minimum passes.
    pub fn tick(&mut self, now: Duration) {
        if let Some(verdict) = self.pending.clone() {
            let elapsed = now.saturating_sub(self.eating_started.unwrap_or(now));
            if elapsed >= EATING_MIN {
                self.apply(verdict);
            }
        }
    }

    fn apply(&mut self, verdict: Verdict) {
        self.phase = verdict.phase();
        self.pending = None;
        self.eating_started = None;
    }
}

#[cfg(test)]
mod tests;
