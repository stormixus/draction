//! The runs-list performance harness (step 9-8a).
//!
//! Seeds 10000 runs into a temp `DRACTION_BASE_DIR` and measures what the
//! Runs pane costs: the query that fills a page, the SQL counts, the view
//! build and the memory the loaded list takes. The numbers print with
//! `cargo test -p draction-native runs_perf -- --nocapture`; the recorded
//! before/after values live in `docs/design/iced-step45-progress.md`.

use std::time::Instant;

use draction_app_core::{DractionRuntime, RunDetail};
use tempfile::TempDir;

use crate::app::RunsFilter;
use crate::i18n::Locale;
use crate::theme::Tokens;
use crate::views::runs;

/// The seeded run count the task asks for.
const SEED_COUNT: u32 = 10_000;
/// How many times each query is repeated for a stable mean.
const QUERY_ROUNDS: u32 = 20;

/// Seed `SEED_COUNT` runs (and their events) straight into the runtime db.
///
/// Start times spread over the last ~7 days (newest first, one minute apart)
/// and statuses mixed 70/20/10 so the filter pills have honest counts.
fn seed(runtime: &DractionRuntime) {
    let base = chrono::Utc::now();
    for i in 0..SEED_COUNT {
        let started_at = (base - chrono::Duration::seconds(i as i64 * 60)).to_rfc3339();
        let event_id = format!("evt_perf_{i}");
        let files_json = serde_json::json!([{
            "path": format!("/Inbox/file_{i}.txt"),
            "name": format!("file_{i}.txt"),
        }])
        .to_string();
        runtime
            .db
            .insert_event(&event_id, &started_at, "{}", &files_json)
            .expect("seed event");
        let status = match i % 10 {
            0..=6 => "completed",
            7 | 8 => "failed",
            _ => "running",
        };
        runtime
            .db
            .insert_run(
                &format!("run_perf_{i}"),
                &event_id,
                "rule_images_to_photos",
                "wf_move_to_photos",
                status,
                &started_at,
            )
            .expect("seed run");
    }
}

/// The heap bytes the loaded list holds: every string's allocation plus the
/// struct bodies. This is the "memory for the runs list" the task asks for.
fn list_heap_bytes(runs: &[RunDetail]) -> usize {
    runs.iter()
        .map(|run| {
            let summary = &run.summary;
            std::mem::size_of::<RunDetail>()
                + summary.id.capacity()
                + summary.event_id.capacity()
                + summary.rule_id.capacity()
                + summary.workflow_id.capacity()
                + summary.status.capacity()
                + summary.started_at.capacity()
                + summary
                    .finished_at
                    .as_ref()
                    .map_or(0, |s| s.capacity())
                + summary
                    .error_json
                    .as_ref()
                    .map_or(0, |s| s.capacity())
                + summary
                    .artifacts_json
                    .as_ref()
                    .map_or(0, |s| s.capacity())
                + run.file_name.as_ref().map_or(0, |s| s.capacity())
                + run.file_path.as_ref().map_or(0, |s| s.capacity())
                + run.rule_name.as_ref().map_or(0, |s| s.capacity())
        })
        .sum()
}

#[tokio::test]
async fn runs_list_performance() {
    let tmp = TempDir::new().expect("temp dir");
    let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9680)
        .await
        .expect("bootstrap");

    let seed_start = Instant::now();
    seed(&runtime);
    let seed_ms = seed_start.elapsed().as_secs_f64() * 1000.0;

    // The page query the pane runs to fill the list (SQL filter + counts),
    // the counts alone, and the full-table query a "reload everything"
    // would run.
    let page_ms = {
        let start = Instant::now();
        for _ in 0..QUERY_ROUNDS {
            runtime
                .runs_page(None, runs::RUN_PAGE_SIZE, 0)
                .await
                .expect("page query");
        }
        start.elapsed().as_secs_f64() * 1000.0 / QUERY_ROUNDS as f64
    };
    let counts_ms = {
        let start = Instant::now();
        for _ in 0..QUERY_ROUNDS {
            runtime.runs_counts().expect("counts");
        }
        start.elapsed().as_secs_f64() * 1000.0 / QUERY_ROUNDS as f64
    };
    let full_ms = {
        let start = Instant::now();
        runtime
            .list_runs_detailed(SEED_COUNT, 0)
            .await
            .expect("full query");
        start.elapsed().as_secs_f64() * 1000.0
    };

    // The view build for the loaded page, and the memory it takes.
    let tokens = Tokens::default();
    let page = runtime
        .runs_page(None, runs::RUN_PAGE_SIZE, 0)
        .await
        .expect("load for the view");
    let view_ms = {
        let start = Instant::now();
        let _view = runs::view(
            &tokens,
            runs::RunsView {
                runs: &page.runs,
                filter: RunsFilter::All,
                counts: page.counts,
                total: page.counts.all,
                loading: false,
                loading_more: false,
                error: None,
                retrying: None,
                locale: Locale::Ko,
                now: chrono::Utc::now(),
            },
        );
        start.elapsed().as_secs_f64() * 1000.0
    };
    let heap = list_heap_bytes(&page.runs);

    println!(
        "runs_perf: seeded {SEED_COUNT} runs in {seed_ms:.0} ms | \
         page query (limit {}, SQL filter + counts) {page_ms:.2} ms mean over {QUERY_ROUNDS} | \
         counts alone {counts_ms:.2} ms | \
         full query (limit {SEED_COUNT}) {full_ms:.2} ms | \
         view build {view_ms:.2} ms | \
         loaded list heap {:.1} KiB ({} rows)",
        runs::RUN_PAGE_SIZE,
        heap as f64 / 1024.0,
        page.runs.len(),
    );

    // Sanity: the seed landed, the page is full and the counts are exact.
    assert_eq!(page.runs.len(), runs::RUN_PAGE_SIZE as usize);
    assert_eq!(page.counts.all, SEED_COUNT, "the seed must land whole");
    assert_eq!(
        page.counts.completed + page.counts.failed + page.counts.running,
        SEED_COUNT,
        "every seeded run has one of the three statuses",
    );
}
