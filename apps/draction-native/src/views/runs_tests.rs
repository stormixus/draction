//! Tests for the Runs pane's pure helpers and its view states (step 9-8a:
//! SQL paging, SQL counts, "load more").

use draction_app_core::{RunDetail, RunSummary, RunsCounts};

use super::runs::{FILTERS, RUN_PAGE_SIZE, count_for};
use crate::app::RunsFilter;
use crate::i18n::Locale;
use crate::theme::Tokens;

/// A run with a known status, used by the view tests.
fn run(id: &str, status: &str) -> RunDetail {
    RunDetail {
        summary: RunSummary {
            id: id.to_string(),
            event_id: "evt_1".to_string(),
            rule_id: "rule_1".to_string(),
            workflow_id: "wf_1".to_string(),
            status: status.to_string(),
            started_at: "2026-05-04T13:45:00Z".to_string(),
            finished_at: None,
            error_json: None,
            artifacts_json: None,
        },
        file_name: Some("a.txt".to_string()),
        file_path: Some("/inbox/a.txt".to_string()),
        rule_name: Some("Documents".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_are_declared_in_sidebar_order() {
        assert_eq!(
            FILTERS,
            [
                RunsFilter::All,
                RunsFilter::Completed,
                RunsFilter::Failed,
                RunsFilter::Running
            ]
        );
    }

    #[test]
    fn the_pane_pages_by_100() {
        assert_eq!(RUN_PAGE_SIZE, 100);
    }

    #[test]
    fn the_filter_maps_to_its_sql_status() {
        assert_eq!(RunsFilter::All.sql_status(), None);
        assert_eq!(RunsFilter::Completed.sql_status(), Some("completed"));
        assert_eq!(RunsFilter::Failed.sql_status(), Some("failed"));
        assert_eq!(RunsFilter::Running.sql_status(), Some("running"));
    }

    #[test]
    fn the_pill_counts_come_from_the_sql_counts() {
        let counts = RunsCounts {
            all: 10,
            completed: 6,
            failed: 3,
            running: 1,
        };
        assert_eq!(count_for(counts, RunsFilter::All), 10);
        assert_eq!(count_for(counts, RunsFilter::Completed), 6);
        assert_eq!(count_for(counts, RunsFilter::Failed), 3);
        assert_eq!(count_for(counts, RunsFilter::Running), 1);
    }

    #[test]
    fn zero_counts_give_zero_badges() {
        let counts = RunsCounts::default();
        for filter in FILTERS {
            assert_eq!(count_for(counts, filter), 0);
        }
    }

    /// The view states the pane can be in, as a `RunsView`.
    fn view_state<'a>(
        runs: &'a [RunDetail],
        counts: RunsCounts,
        total: u32,
        loading: bool,
        loading_more: bool,
    ) -> crate::views::runs::RunsView<'a> {
        crate::views::runs::RunsView {
            runs,
            filter: RunsFilter::All,
            counts,
            total,
            loading,
            loading_more,
            error: None,
            retrying: None,
            locale: Locale::Ko,
            now: chrono::Utc::now(),
        }
    }

    #[test]
    fn the_view_builds_for_a_loaded_page_with_a_load_more_button() {
        let tokens = Tokens::default();
        let runs = vec![run("a", "completed"), run("b", "failed")];
        // 2 loaded of 250 total: the "load more" button shows.
        let state = view_state(&runs, RunsCounts { all: 250, ..Default::default() }, 250, false, false);
        let _view = crate::views::runs::view(&tokens, state);
    }

    #[test]
    fn the_view_builds_for_the_last_page_without_a_load_more_button() {
        let tokens = Tokens::default();
        let runs = vec![run("a", "completed")];
        // 1 loaded of 1 total: no "load more".
        let state = view_state(&runs, RunsCounts { all: 1, ..Default::default() }, 1, false, false);
        let _view = crate::views::runs::view(&tokens, state);
    }

    #[test]
    fn the_view_builds_for_the_empty_and_loading_states() {
        let tokens = Tokens::default();
        let runs: Vec<RunDetail> = Vec::new();
        // Empty: no runs at all.
        let _view = crate::views::runs::view(&tokens, view_state(&runs, RunsCounts::default(), 0, false, false));
        // Loading: the first page is in flight.
        let _view = crate::views::runs::view(&tokens, view_state(&runs, RunsCounts::default(), 0, true, false));
    }
}
