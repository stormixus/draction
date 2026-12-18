//! The overlay's drop-behavior methods: the drop start, the ingest progress
//! and result, the bus-driven failure and watched-folder reactions, and the
//! outcome toast. The pure transition logic lives in [`behavior`]; this is the
//! [`Overlay`] glue that feeds it and shows its verdict.

use std::time::{Duration, Instant};

use super::{Overlay, OverlayProgress, OverlayToast, anim, behavior, phrases};
use super::{PendingToast, file_kind};
use crate::i18n::Locale;
use behavior::Personality;

impl Overlay {
    /// A drop started on the overlay: begin eating, pick the chew frames from
    /// the first file's type and show its reaction bubble. Returns the
    /// generation the ingest must carry.
    pub fn drop_started(&mut self, first: &std::path::Path, is_dir: bool, personality: Personality, locale: Locale) -> u64 {
        let now = self.started.elapsed();
        let generation = self.flow.drop(now);
        self.sync_phase(now);

        let kind = file_kind(first, is_dir);
        self.animator.set_eating_file(kind.unwrap_or(anim::FileKind::Other));
        self.progress = None;
        self.toast = None;
        self.pending_toast = None;
        self.bubble = phrases::phrase(personality, locale, phrases::PhraseContext::Reaction(kind));
        generation
    }

    /// An ingest progress update arrived for the current drop.
    pub fn ingest_progress(&mut self, percent: f64) {
        self.progress = Some(OverlayProgress { percent });
    }

    /// The ingest result for `generation` arrived: feed the flow and, when it
    /// is the current drop, show the outcome toast.
    pub fn ingest_finished(
        &mut self,
        generation: u64,
        verdict: behavior::Verdict,
        personality: Personality,
        locale: Locale,
        toast_on_success: bool,
        toast_on_failure: bool,
    ) {
        let now = self.started.elapsed();
        // A stale generation (an interrupted drop) changes nothing.
        if generation != self.flow.generation() {
            return;
        }

        // A cancelled batch (the user declined the confirmation): Draky stops
        // eating at once — no fail reaction, no outcome toast (step 7-3). The
        // eating minimum does not apply: the user said stop.
        if matches!(verdict, behavior::Verdict::Cancelled) {
            self.flow.cancel();
            self.sync_phase(now);
            self.progress = None;
            self.bubble = None;
            self.pending_toast = None;
            self.toast = None;
            return;
        }

        self.flow.verdict(generation, verdict.clone(), now);
        self.sync_phase(now);

        // The toast waits for the phase to actually leave eating; while the
        // verdict is held the reaction bubble is still on screen, so the toast
        // is held too and shown by `tick` when the eating minimum passes.
        if self.flow.phase() == behavior::Phase::Eating {
            self.pending_toast = Some(PendingToast {
                verdict,
                personality,
                locale,
                toast_on_success,
                toast_on_failure,
            });
            return;
        }
        self.progress = None;
        self.bubble = None;
        self.show_outcome_toast(&verdict, personality, locale, toast_on_success, toast_on_failure);
    }

    /// A `RUN_FAILED` from the event bus: override the phase and, when it is a
    /// failure, show the fail toast.
    pub fn run_failed(&mut self, personality: Personality, locale: Locale, toast_on_failure: bool) {
        let now = self.started.elapsed();
        self.flow.run_failed();
        self.sync_phase(now);
        // The override replaces whatever outcome was pending.
        self.pending_toast = None;
        if self.flow.phase() == behavior::Phase::Fail && toast_on_failure {
            self.progress = None;
            self.bubble = None;
            self.push_toast(
                phrases::phrase(personality, locale, phrases::PhraseContext::Failed { message: None }),
                false,
                true,
            );
        }
    }

    /// A watched-folder ingest: a short eat+burp, no toast.
    pub fn watched_ingest(&mut self) {
        let now = self.started.elapsed();
        self.flow.watched_ingest(now);
        self.sync_phase(now);
    }

    /// Build and push the outcome toast for a verdict, honouring the two
    /// settings toggles and the personality.
    pub(super) fn show_outcome_toast(
        &mut self,
        verdict: &behavior::Verdict,
        personality: Personality,
        locale: Locale,
        toast_on_success: bool,
        toast_on_failure: bool,
    ) {
        let context = match verdict {
            behavior::Verdict::Success { files } => {
                if !toast_on_success {
                    return;
                }
                phrases::PhraseContext::Success { files: *files }
            }
            behavior::Verdict::TooBig => {
                if !toast_on_failure {
                    return;
                }
                phrases::PhraseContext::TooBig
            }
            behavior::Verdict::Partial { .. } | behavior::Verdict::Failed { .. } => {
                if !toast_on_failure {
                    return;
                }
                phrases::PhraseContext::Failed {
                    message: verdict_message(verdict),
                }
            }
            // A cancelled batch has no outcome toast; `ingest_finished`
            // returns before reaching here, so this only satisfies the match.
            behavior::Verdict::Cancelled => return,
        };
        let success = matches!(verdict, behavior::Verdict::Success { .. });
        let error_link = !success;
        self.push_toast(
            phrases::phrase(personality, locale, context),
            success,
            error_link,
        );
    }

    /// Push a toast bubble, or clear it when the phrase is `None` (silent).
    fn push_toast(&mut self, text: Option<String>, success: bool, error_link: bool) {
        let Some(text) = text else {
            self.toast = None;
            return;
        };
        let now = Instant::now();
        // React holds the success toast 3 s, the error toast 4 s and the
        // too-big toast 2 s; the error/too-big share the 4 s window here.
        let duration = if success {
            Duration::from_secs(3)
        } else {
            Duration::from_secs(4)
        };
        self.toast = Some(OverlayToast {
            text,
            success,
            error_link,
            created: now,
            expires_at: now + duration,
        });
    }
}

/// The message a failure verdict carries, for the fail phrase. A partial
/// verdict has no message of its own, so it falls back to the generic line.
fn verdict_message(verdict: &behavior::Verdict) -> Option<String> {
    match verdict {
        behavior::Verdict::Failed { message } => message.clone(),
        _ => None,
    }
}