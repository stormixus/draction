//! Snapshot-mode database seeding.
//!
//! A fresh temp base dir has no runs, so the Runs pane, the run-detail modal and
//! the undo toast would all render their empty states. When snapshot mode runs
//! against a temp directory (`DRACTION_SNAPSHOT_DIR` and `DRACTION_BASE_DIR`
//! both set), this seeds a handful of realistic runs through the real
//! [`DractionDb`] API so those views have something honest to show.

use chrono::{Duration, Utc};
use draction_app_core::DractionRuntime;

/// The id of the seeded failed run; the `run-detail` shot opens it.
pub const FAILED_RUN_ID: &str = "run_seed_failed";
/// The id of the seeded safety-blocked run; the `run-blocked` shot opens it.
pub const BLOCKED_RUN_ID: &str = "run_seed_blocked";

/// Whether snapshot mode should seed: both `DRACTION_SNAPSHOT_DIR` and
/// `DRACTION_BASE_DIR` must be set (a temp base dir we are allowed to write to).
pub fn should_seed() -> bool {
    let set = |key: &str| {
        std::env::var(key)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .is_some()
    };
    set("DRACTION_SNAPSHOT_DIR") && set("DRACTION_BASE_DIR")
}

/// One seeded run: the file it ingested, the rule/workflow that ran, its status
/// and how long ago it started.
struct SeedRun {
    run_id: &'static str,
    file_name: &'static str,
    rule_id: &'static str,
    workflow_id: &'static str,
    status: &'static str,
    started_mins_ago: i64,
    duration_secs: i64,
    error: Option<&'static str>,
}

/// The seeded runs: two completed, one failed with an ordinary error, one
/// safety-blocked, one running. The ordinary failed run carries a long file
/// name so the row's truncation is visible.
const SEED_RUNS: [SeedRun; 5] = [
    SeedRun {
        run_id: "run_seed_done_1",
        file_name: "vacation-photo.jpg",
        rule_id: "rule_images_to_photos",
        workflow_id: "wf_move_to_photos",
        status: "completed",
        started_mins_ago: 5,
        duration_secs: 3,
        error: None,
    },
    SeedRun {
        run_id: "run_seed_done_2",
        file_name: "quarterly-report.pdf",
        rule_id: "rule_docs_to_documents",
        workflow_id: "wf_move_to_documents",
        status: "completed",
        started_mins_ago: 62,
        duration_secs: 7,
        error: None,
    },
    SeedRun {
        run_id: FAILED_RUN_ID,
        file_name: "a-very-long-file-name-that-should-be-truncated-or-wrapped-in-the-runs-list.mp4",
        rule_id: "rule_videos_to_videos",
        workflow_id: "wf_move_to_videos",
        status: "failed",
        started_mins_ago: 128,
        duration_secs: 2,
        error: Some(
            r#"{"code":"WORKFLOW_ERROR","message":"move failed: destination is not writable","retryable":false}"#,
        ),
    },
    // A safety-blocked run (step 7-2): the `run-blocked` shot opens it, and the
    // detail shows the localized path-scope reason plus the Safety shortcut.
    SeedRun {
        run_id: BLOCKED_RUN_ID,
        file_name: "installer.sh",
        rule_id: "rule_txt_to_work",
        workflow_id: "wf_move_to_work",
        status: "failed",
        started_mins_ago: 30,
        duration_secs: 1,
        error: Some(
            r#"{"code":"SAFETY_BLOCKED","kind":"path_scope","subject":"/usr/local/bin","message":"The 'move' node would write to /usr/local/bin, which is outside allowed_path_scopes. Add the destination in Settings > Safety.","retryable":false}"#,
        ),
    },
    SeedRun {
        run_id: "run_seed_running",
        file_name: "screenshot.png",
        rule_id: "rule_images_to_photos",
        workflow_id: "wf_move_to_photos",
        status: "running",
        started_mins_ago: 0,
        duration_secs: 0,
        error: None,
    },
];

/// Seed the runtime's database with [`SEED_RUNS`]. Synchronous rusqlite work;
/// called once at boot before the lists are loaded.
pub fn seed(runtime: &DractionRuntime) {
    let db = &runtime.db;
    let now = Utc::now();

    for (index, run) in SEED_RUNS.iter().enumerate() {
        let event_id = format!("evt_seed_{index}");
        let started = now - Duration::minutes(run.started_mins_ago);
        let started_at = started.to_rfc3339();
        let files_json = format!(
            r#"[{{"name":"{}","path":"~/Draction/Inbox/2026-12-18/{}"}}]"#,
            run.file_name, run.file_name
        );

        if let Err(error) = db.insert_event(&event_id, &started_at, "{}", &files_json) {
            tracing::warn!(%error, "snapshot seed: insert_event failed");
            continue;
        }
        if let Err(error) = db.insert_run(
            run.run_id,
            &event_id,
            run.rule_id,
            run.workflow_id,
            "running",
            &started_at,
        ) {
            tracing::warn!(%error, "snapshot seed: insert_run failed");
            continue;
        }

        let finished_at = if run.status == "running" {
            None
        } else {
            Some((started + Duration::seconds(run.duration_secs)).to_rfc3339())
        };
        let artifacts = (run.status == "completed").then_some("[]");
        if let Err(error) = db.update_run_status(
            run.run_id,
            run.status,
            finished_at.as_deref(),
            run.error,
            artifacts,
        ) {
            tracing::warn!(%error, "snapshot seed: update_run_status failed");
        }
    }
    tracing::info!("snapshot seed: wrote {} runs", SEED_RUNS.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_covers_the_required_statuses() {
        let completed = SEED_RUNS
            .iter()
            .filter(|r| r.status == "completed")
            .count();
        let failed = SEED_RUNS.iter().filter(|r| r.status == "failed").count();
        let running = SEED_RUNS.iter().filter(|r| r.status == "running").count();
        // Two completed, two failed (one ordinary, one safety-blocked), one running.
        assert_eq!((completed, failed, running), (2, 2, 1));
        assert!(SEED_RUNS.iter().any(|r| r.error.is_some()));
        assert!(SEED_RUNS.iter().any(|r| r.run_id == BLOCKED_RUN_ID));
    }
}
