//! Unit tests for the drop-behavior state machine and the result classifier.
//!
//! These cover the cases the step-4 sub-step names: the minimum eating time,
//! partial failures, a late success after `RUN_FAILED`, and two drops in a row.

use super::*;

fn result(inbox_path: &str, action: Option<&str>) -> IngestResult {
    IngestResult {
        original: "file".to_string(),
        inbox_path: inbox_path.to_string(),
        size_bytes: 10,
        sha256: "abc".to_string(),
        action: action.map(str::to_string),
    }
}

/// A drop starts eating; the verdict is held until the 900 ms minimum even
/// when the ingest finishes in 5 ms.
#[test]
fn minimum_eating_time_holds_a_fast_verdict() {
    let mut flow = DropFlow::new();
    let generation = flow.drop(Duration::ZERO);
    assert_eq!(flow.phase(), Phase::Eating);

    // The ingest finishes almost immediately.
    flow.verdict(generation, Verdict::Success { files: 1 }, Duration::from_millis(5));
    assert_eq!(flow.phase(), Phase::Eating, "left eating before 900 ms");

    // Still eating at 800 ms.
    flow.tick(Duration::from_millis(800));
    assert_eq!(flow.phase(), Phase::Eating);

    // Past 900 ms the held success applies.
    flow.tick(Duration::from_millis(950));
    assert_eq!(flow.phase(), Phase::Success);
}

/// A verdict that arrives after the minimum applies at once.
#[test]
fn slow_verdict_applies_immediately() {
    let mut flow = DropFlow::new();
    let generation = flow.drop(Duration::ZERO);
    flow.tick(Duration::from_millis(1000));
    flow.verdict(generation, Verdict::Success { files: 2 }, Duration::from_millis(1100));
    assert_eq!(flow.phase(), Phase::Success);
}

/// Empty `inbox_path` results and a short result count are failures.
#[test]
fn partial_failures_are_failures() {
    // One of two files was skipped (empty inbox_path).
    let results = vec![
        result("/inbox/a.txt", Some("moved")),
        result("", Some("Skipped: a file with this name is already in the Inbox")),
    ];
    assert_eq!(
        classify(2, &results),
        Verdict::Partial { ok: 1, rejected: 1, missing: 0 }
    );

    // Fewer results than dropped files: one item produced nothing.
    let results = vec![result("/inbox/a.txt", Some("moved"))];
    assert_eq!(
        classify(2, &results),
        Verdict::Partial { ok: 1, rejected: 0, missing: 1 }
    );

    // All rejected as too large.
    let results = vec![result("", Some("File 'big.bin' (9.0 GB) exceeds max size (500 MB)"))];
    assert_eq!(classify(1, &results), Verdict::TooBig);

    // All rejected, none too large.
    let results = vec![result("", Some("Skipped: duplicate"))];
    assert_eq!(
        classify(1, &results),
        Verdict::Failed { message: Some("Skipped: duplicate".to_string()) }
    );

    // Everything landed.
    let results = vec![result("/inbox/a.txt", Some("moved"))];
    assert_eq!(classify(1, &results), Verdict::Success { files: 1 });

    // A folder expands past the dropped path count: not a failure.
    let results = vec![
        result("/inbox/a.txt", Some("moved")),
        result("/inbox/b.txt", Some("moved")),
    ];
    assert_eq!(classify(1, &results), Verdict::Success { files: 2 });
}

/// The error arm detects too-large messages.
#[test]
fn error_classification_detects_too_large() {
    assert_eq!(classify_error("File too large for the inbox"), Verdict::TooBig);
    assert_eq!(
        classify_error("disk full"),
        Verdict::Failed { message: Some("disk full".to_string()) }
    );
}

/// A cancelled batch (the user declined the confirmation) is information, not
/// a failure: the verdict maps to idle, and `cancel` leaves eating at once —
/// even before the eating minimum — without a fail reaction (step 7-3).
#[test]
fn a_cancelled_batch_returns_to_idle_without_a_fail_reaction() {
    assert_eq!(Verdict::Cancelled.phase(), Phase::Idle);
    assert!(!Verdict::Cancelled.is_success());

    let mut flow = DropFlow::new();
    flow.drop(Duration::ZERO);
    assert_eq!(flow.phase(), Phase::Eating);
    // The user cancels 5 ms into the chew: the minimum does not protect it.
    flow.cancel();
    assert_eq!(flow.phase(), Phase::Idle, "a cancel must not move to Fail");
}

/// A `RUN_FAILED` overrides a success that is already showing, and vetoes a
/// success that arrives late.
#[test]
fn run_failed_overrides_success() {
    // Success is showing, then RUN_FAILED arrives: fail wins.
    let mut flow = DropFlow::new();
    let generation = flow.drop(Duration::ZERO);
    flow.tick(Duration::from_millis(1000));
    flow.verdict(generation, Verdict::Success { files: 1 }, Duration::from_millis(1000));
    assert_eq!(flow.phase(), Phase::Success);
    flow.run_failed();
    assert_eq!(flow.phase(), Phase::Fail, "RUN_FAILED did not override success");

    // RUN_FAILED arrives while eating; the eating phase is left alone (the
    // ingest result owns it), but a late success is vetoed to a failure.
    let mut flow = DropFlow::new();
    let generation = flow.drop(Duration::ZERO);
    flow.run_failed();
    assert_eq!(flow.phase(), Phase::Eating, "RUN_FAILED preempted the eat");
    flow.verdict(generation, Verdict::Success { files: 1 }, Duration::from_millis(1000));
    assert_eq!(flow.phase(), Phase::Fail, "late success overrode the RUN_FAILED veto");
}

/// Two drops in a row: the second interrupts the first, and the first's
/// stale verdict is ignored.
#[test]
fn two_drops_in_a_row() {
    let mut flow = DropFlow::new();
    let first = flow.drop(Duration::ZERO);
    flow.tick(Duration::from_millis(1000));
    // A second drop interrupts before the first verdict lands.
    let second = flow.drop(Duration::from_millis(1000));
    assert_eq!(flow.phase(), Phase::Eating);
    assert_ne!(first, second);

    // The first drop's verdict is stale and ignored.
    flow.verdict(first, Verdict::Success { files: 1 }, Duration::from_millis(1100));
    assert_eq!(flow.phase(), Phase::Eating, "a stale verdict moved the phase");

    // The second drop's verdict applies.
    flow.verdict(second, Verdict::Success { files: 1 }, Duration::from_millis(2000));
    assert_eq!(flow.phase(), Phase::Success);
}

/// A watched-folder ingest gives a short eat+burp, but only when idle.
#[test]
fn watched_ingest_eats_then_burps() {
    let mut flow = DropFlow::new();
    flow.watched_ingest(Duration::ZERO);
    assert_eq!(flow.phase(), Phase::Eating);
    flow.tick(Duration::from_millis(950));
    assert_eq!(flow.phase(), Phase::Success);

    // While a drop is in progress, a watched event is ignored.
    let mut flow = DropFlow::new();
    flow.drop(Duration::ZERO);
    flow.watched_ingest(Duration::from_millis(10));
    assert_eq!(flow.phase(), Phase::Eating, "watched event hijacked a drop");
}

/// The personality setting resolves to the three variants.
#[test]
fn personality_resolves() {
    assert_eq!(Personality::from_setting("friendly"), Personality::Friendly);
    assert_eq!(Personality::from_setting("professional"), Personality::Professional);
    assert_eq!(Personality::from_setting("silent"), Personality::Silent);
    assert_eq!(Personality::from_setting("nonsense"), Personality::Friendly);
}

/// With `reduce_motion` the overlay does not tick, so a verdict applies at
/// once (no eating minimum) and the watched eat+burp is skipped.
#[test]
fn reduce_motion_applies_verdicts_immediately() {
    let mut flow = DropFlow::new();
    flow.set_reduce_motion(true);
    let generation = flow.drop(Duration::ZERO);
    assert_eq!(flow.phase(), Phase::Eating);

    // A verdict 5 ms after the drop applies at once, with no tick.
    flow.verdict(generation, Verdict::Success { files: 1 }, Duration::from_millis(5));
    assert_eq!(flow.phase(), Phase::Success);

    // The watched eat+burp is skipped.
    let mut flow = DropFlow::new();
    flow.set_reduce_motion(true);
    flow.watched_ingest(Duration::ZERO);
    assert_eq!(flow.phase(), Phase::Idle);
}
