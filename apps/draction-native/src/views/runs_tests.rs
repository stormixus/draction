//! Tests for the pure filter logic behind the Runs pane.

use draction_app_core::{RunDetail, RunSummary};

use super::runs::{FILTERS, RUN_LIMIT, apply_filter, count_for};
use crate::app::RunsFilter;

/// A run with a known status, used by the filter tests.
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
    fn the_pane_loads_the_react_limit() {
        assert_eq!(RUN_LIMIT, 50);
    }

    #[test]
    fn all_passes_everything_through() {
        let runs = vec![run("a", "completed"), run("b", "failed")];
        assert_eq!(apply_filter(&runs, RunsFilter::All).len(), 2);
        assert_eq!(count_for(&runs, RunsFilter::All), 2);
    }

    #[test]
    fn status_filters_keep_only_matching_runs() {
        let runs = vec![
            run("a", "completed"),
            run("b", "failed"),
            run("c", "completed"),
            run("d", "running"),
            run("e", "queued"),
        ];

        let completed = apply_filter(&runs, RunsFilter::Completed);
        assert_eq!(completed.len(), 2);
        assert!(completed.iter().all(|r| r.summary.status == "completed"));

        assert_eq!(count_for(&runs, RunsFilter::Failed), 1);
        assert_eq!(count_for(&runs, RunsFilter::Running), 1);
    }

    #[test]
    fn an_empty_list_has_zero_counts() {
        let runs: Vec<RunDetail> = Vec::new();
        for filter in FILTERS {
            assert_eq!(count_for(&runs, filter), 0);
            assert!(apply_filter(&runs, filter).is_empty());
        }
    }

    #[test]
    fn an_unknown_status_matches_no_filter() {
        let runs = vec![run("a", "cancelled")];
        assert_eq!(count_for(&runs, RunsFilter::All), 1);
        assert_eq!(count_for(&runs, RunsFilter::Completed), 0);
        assert_eq!(count_for(&runs, RunsFilter::Failed), 0);
        assert_eq!(count_for(&runs, RunsFilter::Running), 0);
    }
}
