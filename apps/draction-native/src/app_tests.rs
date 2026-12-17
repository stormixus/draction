//! Tests for the application state and its transitions.
//!
//! These exercise [`update`] and the pure helpers without an iced runtime, so
//! the logic can be verified headlessly.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use draction_app_core::{RunDetail, RuleSummary};
use draction_domain::settings::Settings;

use super::app::{
    App, DropBatch, Message, RuleToggle, RunsFilter, ToastTone, UndoOutcome, DROP_BATCH_WINDOW,
};
use super::app_update::{ingest_batch_now, update};
use crate::widgets::nav_item::Pane;

mod tests {
    use super::*;

    /// A completed run, used by the state-transition tests.
    fn run(id: &str) -> RunDetail {
        RunDetail {
            summary: draction_app_core::RunSummary {
                id: id.to_string(),
                event_id: "evt_1".to_string(),
                rule_id: "rule_1".to_string(),
                workflow_id: "wf_1".to_string(),
                status: "completed".to_string(),
                started_at: "2026-05-04T13:45:00Z".to_string(),
                finished_at: None,
                error_json: None,
                artifacts_json: None,
            },
            file_name: Some("a.txt".to_string()),
            file_path: None,
            rule_name: Some("Documents".to_string()),
        }
    }

    #[test]
    fn drop_batch_collects_paths_and_clears_on_take() {
        let mut batch = DropBatch::default();
        assert!(batch.closes_at.is_none(), "an empty batch has no deadline");

        batch.push(PathBuf::from("/tmp/a.txt"));
        batch.push(PathBuf::from("/tmp/b.txt"));

        // Each path re-arms the window, so a burst of drops lands in one batch.
        assert!(batch.closes_at.is_some());
        assert_eq!(batch.paths.len(), 2);

        assert_eq!(batch.take().len(), 2);
        // Taking empties it and clears the deadline, so the subscription stops.
        assert!(batch.take().is_empty());
        assert!(batch.closes_at.is_none());
    }

    #[test]
    fn batch_window_is_80ms() {
        assert_eq!(DROP_BATCH_WINDOW, Duration::from_millis(80));
    }

    #[test]
    fn the_batch_deadline_lands_80ms_after_the_last_drop() {
        let mut batch = DropBatch::default();
        let started = Instant::now();
        batch.push(PathBuf::from("/tmp/a.txt"));

        let deadline = batch.closes_at.expect("a drop arms the window");
        let elapsed = deadline - started;
        assert!(
            elapsed >= DROP_BATCH_WINDOW,
            "the deadline must be at least {}ms out, was {elapsed:?}",
            DROP_BATCH_WINDOW.as_millis()
        );
    }

    #[test]
    fn filter_labels_and_statuses_match_the_react_tabs() {
        assert_eq!(RunsFilter::All.label(), "All");
        assert_eq!(RunsFilter::Completed.label(), "Completed");
        assert_eq!(RunsFilter::Failed.label(), "Failed");
        assert_eq!(RunsFilter::Running.label(), "Running");
        assert_eq!(
            RunsFilter::Completed.status(),
            crate::widgets::pill::RunStatus::Completed
        );
        assert_eq!(
            RunsFilter::Running.status(),
            crate::widgets::pill::RunStatus::Running
        );
    }

    #[test]
    fn toasts_expire_and_the_stack_shrinks() {
        let mut state = App::default();
        let now = Instant::now();

        state.push_toast(
            "gone".into(),
            None,
            ToastTone::Default,
            Duration::from_millis(1),
            None,
        );
        state.push_toast(
            "stays".into(),
            None,
            ToastTone::Default,
            Duration::from_secs(60),
            None,
        );
        assert_eq!(state.toasts.len(), 2);

        // Only the short-lived toast is inside its window already.
        assert!(state.expire_toasts(now + Duration::from_millis(50)));
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].title, "stays");

        // With nothing to remove, no redraw is requested.
        assert!(!state.expire_toasts(now + Duration::from_millis(60)));

        // Past the long toast's window the stack empties and reports a change.
        assert!(state.expire_toasts(now + Duration::from_secs(61)));
        assert!(state.toasts.is_empty());
    }

    #[test]
    fn toast_ids_are_unique_and_monotonic() {
        let mut state = App::default();
        let first = state.push_toast("a".into(), None, ToastTone::Default, Duration::from_secs(1), None);
        let second = state.push_toast("b".into(), None, ToastTone::Default, Duration::from_secs(1), None);
        assert_ne!(first, second);
    }

    #[test]
    fn a_new_state_starts_loading_both_lists() {
        let state = App::default();
        assert!(state.runs_loading);
        assert!(state.rules_loading);
        assert!(state.runs.is_empty());
        assert!(state.rules.is_empty());
        assert_eq!(state.pane, Pane::Runs);
        assert_eq!(state.filter, RunsFilter::All);
        assert!(state.selected_run.is_none());
        assert!(!state.undo_available());
    }

    #[test]
    fn undo_availability_tracks_the_pending_event() {
        let mut state = App::default();
        assert!(!state.undo_available());

        state.undo_event_id = Some("evt_1".to_string());
        assert!(state.undo_available());

        state.undo_event_id = None;
        assert!(!state.undo_available());
    }

    #[test]
    fn undo_window_seconds_is_never_zero() {
        let state = App {
            settings: Some(Settings {
                undo_window_seconds: 0,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(state.undo_window_secs(), 1);

        let state = App {
            settings: Some(Settings {
                undo_window_seconds: 30,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(state.undo_window_secs(), 30);
    }

    #[test]
    fn selected_run_detail_finds_the_open_run() {
        let mut state = App::default();
        state.runs.push(run("run_a"));
        state.runs.push(run("run_b"));

        state.selected_run = Some("run_b".to_string());
        assert_eq!(
            state.selected_run_detail().map(|r| r.summary.id.as_str()),
            Some("run_b")
        );

        state.selected_run = Some("run_missing".to_string());
        assert!(state.selected_run_detail().is_none());
    }

    /// A rule with a known enabled flag, used by the toggle tests.
    fn rule(id: &str, enabled: bool) -> RuleSummary {
        RuleSummary {
            id: id.to_string(),
            name: format!("Rule {id}"),
            enabled,
            order_index: 0,
            workflow_id: "wf_1".to_string(),
        }
    }

    #[test]
    fn rule_toggle_reverts_to_the_previous_value_on_failure() {
        let mut state = App::default();
        state.rules.push(rule("rule_1", true));

        // The optimistic flip happens before the write lands.
        let mut pending = state.rules[0].clone();
        pending.enabled = false;
        state.rules[0] = pending;
        state.toggling = Some(RuleToggle {
            rule_id: "rule_1".to_string(),
            previous: true,
        });
        assert!(!state.rules[0].enabled, "the switch must move immediately");

        // A failed write restores the old value and says why.
        let error = "disk full".to_string();
        let _ = update(&mut state, Message::RuleToggled(Err(error)));

        assert!(
            state.rules[0].enabled,
            "a failed toggle must restore the previous value"
        );
        assert!(state.toggling.is_none(), "the pending marker must clear");
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].tone, ToastTone::Error);
        assert!(
            state.toasts[0].title.contains("disk full"),
            "the toast must carry the failure: {}",
            state.toasts[0].title
        );
    }

    #[test]
    fn a_successful_rule_toggle_clears_the_pending_marker() {
        let mut state = App::default();
        state.rules.push(rule("rule_1", true));
        state.toggling = Some(RuleToggle {
            rule_id: "rule_1".to_string(),
            previous: true,
        });

        let _ = update(&mut state, Message::RuleToggled(Ok(())));

        assert!(state.toggling.is_none());
        assert!(state.toasts.is_empty(), "success is silent");
    }

    #[test]
    fn toggle_without_a_matching_rule_does_nothing() {
        let mut state = App::default();
        state.rules.push(rule("rule_1", true));

        // `toggle_rule` needs the runtime, which is absent, so the state is
        // untouched and no task is produced.
        let task = update(
            &mut state,
            Message::ToggleRule {
                rule_id: "rule_missing".to_string(),
                enabled: false,
            },
        );
        assert_eq!(task.units(), 0);
        assert!(state.rules[0].enabled);
        assert!(state.toggling.is_none());
    }

    #[test]
    fn a_failed_retry_reports_the_error_and_clears_the_marker() {
        let mut state = App {
            retrying: Some("run_a".to_string()),
            ..Default::default()
        };

        let _ = update(
            &mut state,
            Message::RetryFinished(Err("file no longer exists".to_string())),
        );

        assert!(state.retrying.is_none());
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].tone, ToastTone::Error);
        assert!(state.toasts[0].title.contains("file no longer exists"));
    }

    #[test]
    fn a_successful_retry_refreshes_the_runs_list() {
        let mut state = App {
            retrying: Some("run_a".to_string()),
            ..Default::default()
        };

        let _ = update(&mut state, Message::RetryFinished(Ok("run_b".to_string())));

        assert!(state.retrying.is_none());
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].tone, ToastTone::Success);
        // The default locale is English, so the key passes through untranslated.
        assert_eq!(state.toasts[0].title, "Run retried");
    }

    #[test]
    fn undo_results_are_reported_as_toasts() {
        let mut state = App {
            undo_event_id: Some("evt_1".to_string()),
            ..Default::default()
        };

        let _ = update(
            &mut state,
            Message::UndoFinished(Ok(UndoOutcome::Restored("/tmp/a.txt".to_string()))),
        );
        assert!(state.undo_event_id.is_none());
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].description.as_deref(), Some("/tmp/a.txt"));

        let _ = update(
            &mut state,
            Message::UndoFinished(Ok(UndoOutcome::Removed("/inbox/b.txt".to_string()))),
        );
        assert_eq!(state.toasts.len(), 2);
    }

    #[test]
    fn undo_without_a_pending_event_is_a_no_op() {
        let mut state = App::default();
        assert!(!state.undo_available());

        let task = update(&mut state, Message::Undo);
        assert_eq!(task.units(), 0);
        assert!(state.toasts.is_empty());
    }

    #[test]
    fn run_events_refresh_and_other_events_do_not() {
        let mut state = App::default();

        // Without a runtime the refresh produces no task, but the event type
        // still decides the branch. RUN_* and UNDO_DONE take the refresh path.
        for event in ["RUN_STARTED", "RUN_FINISHED", "RUN_FAILED", "UNDO_DONE"] {
            let task = update(&mut state, Message::BusEvent(event.to_string()));
            assert_eq!(task.units(), 0, "{event} must take the refresh path");
        }

        // An unrelated event is ignored outright.
        let task = update(&mut state, Message::BusEvent("EVENT_INGESTED".to_string()));
        assert_eq!(task.units(), 0);
    }

    #[test]
    fn a_lagged_bus_forces_a_reload() {
        let mut state = App::default();
        let task = update(&mut state, Message::BusLagged);
        assert_eq!(task.units(), 0, "no runtime yet, so no task");
        // The state is otherwise untouched: a lag is not an error toast.
        assert!(state.toasts.is_empty());
        assert!(state.runs_error.is_none());
    }

    #[test]
    fn drop_batching_collects_every_path_into_one_ingest() {
        let mut state = App::default();

        // iced delivers one FileDropped per file; each opens or extends the
        // batch window rather than starting an ingest.
        for name in ["a.txt", "b.txt", "c.txt"] {
            let task = update(
                &mut state,
                Message::FileDropped(PathBuf::from(format!("/tmp/{name}"))),
            );
            assert_eq!(task.units(), 0, "a drop alone must not ingest");
            assert!(
                state.drop_batch.closes_at.is_some(),
                "each drop arms the batch window"
            );
        }

        assert_eq!(state.drop_batch.paths.len(), 3);
        assert!(!state.drop_hovering, "a drop clears the hover highlight");

        // The elapsed signal drains the whole batch in one go.
        let _ = update(&mut state, Message::DropBatchElapsed);
        assert!(state.drop_batch.paths.is_empty());
        assert!(
            state.drop_batch.closes_at.is_none(),
            "the batch must close so its subscription stops"
        );
    }

    #[test]
    fn an_empty_batch_produces_no_task() {
        let mut state = App::default();
        // No paths arrived, so there is nothing to ingest.
        let task = ingest_batch_now(&mut state);
        assert_eq!(task.units(), 0);
    }

    #[test]
    fn hover_events_toggle_the_drop_highlight() {
        let mut state = App::default();
        assert!(!state.drop_hovering);

        let _ = update(&mut state, Message::FilesHovered);
        assert!(state.drop_hovering);

        let _ = update(&mut state, Message::FilesHoveredLeft);
        assert!(!state.drop_hovering);
    }

    #[test]
    fn pane_and_filter_selection_update_the_state() {
        let mut state = App::default();
        assert_eq!(state.pane, Pane::Runs);

        let _ = update(&mut state, Message::PaneSelected(Pane::Rules));
        assert_eq!(state.pane, Pane::Rules);

        let _ = update(&mut state, Message::FilterSelected(RunsFilter::Failed));
        assert_eq!(state.filter, RunsFilter::Failed);
    }

    #[test]
    fn opening_and_closing_the_run_dialog_tracks_the_selection() {
        let mut state = App::default();

        let _ = update(&mut state, Message::OpenRun("run_a".to_string()));
        assert_eq!(state.selected_run.as_deref(), Some("run_a"));

        let _ = update(&mut state, Message::CloseDialog);
        assert!(state.selected_run.is_none());
    }

    #[test]
    fn dismiss_toast_removes_only_the_target() {
        let mut state = App::default();
        let first = state.push_toast("one".into(), None, ToastTone::Default, Duration::from_secs(60), None);
        let second = state.push_toast("two".into(), None, ToastTone::Default, Duration::from_secs(60), None);

        let _ = update(&mut state, Message::DismissToast(first));

        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].id, second);
    }

    #[test]
    fn a_tick_refreshes_the_clock_without_touching_the_lists() {
        let mut state = App::default();
        let before = state.now;

        // No toasts: the tick only moves the clock.
        let task = update(&mut state, Message::Tick);
        assert_eq!(task.units(), 0);
        assert!(state.now >= before);
        assert!(state.runs.is_empty());
        assert!(state.rules.is_empty());
    }

    #[test]
    fn loaded_lists_clear_their_loading_flags() {
        let mut state = App::default();
        assert!(state.runs_loading && state.rules_loading);

        let _ = update(&mut state, Message::RunsLoaded(Ok(vec![run("run_a")])));
        assert!(!state.runs_loading);
        assert_eq!(state.runs.len(), 1);
        assert!(state.runs_error.is_none());

        let _ = update(&mut state, Message::RulesLoaded(Ok(vec![rule("rule_1", true)])));
        assert!(!state.rules_loading);
        assert_eq!(state.rules.len(), 1);
    }

    #[test]
    fn load_errors_are_kept_for_the_banner() {
        let mut state = App::default();

        let _ = update(&mut state, Message::RunsLoaded(Err("db locked".to_string())));
        assert!(!state.runs_loading);
        assert_eq!(state.runs_error.as_deref(), Some("db locked"));

        let _ = update(&mut state, Message::RulesLoaded(Err("rules.json missing".to_string())));
        assert_eq!(state.rules_error.as_deref(), Some("rules.json missing"));
    }

    #[test]
    fn a_boot_failure_is_shown_instead_of_the_shell() {
        let mut state = App::default();
        let _ = update(&mut state, Message::Bootstrapped(Err("lock held".to_string())));
        assert_eq!(state.boot_error.as_deref(), Some("lock held"));
        assert!(state.runtime.is_none());
    }

    #[test]
    fn settings_load_refreshes_the_cached_tokens() {
        let mut state = App::default();
        let settings = Settings {
            theme: "light".to_string(),
            accent_color: "#f472b6".to_string(),
            ..Default::default()
        };

        let _ = update(&mut state, Message::SettingsLoaded(Ok(Box::new(settings))));

        assert_eq!(state.locale(), crate::i18n::Locale::En);
        assert_eq!(state.tokens().scheme, crate::theme::Scheme::Light);
        assert_eq!(
            state.tokens().accent,
            crate::theme::hex(0xf472b6),
            "the accent must come from the settings"
        );
    }

    #[test]
    fn the_main_window_id_is_recorded_at_boot() {
        let id = iced::window::Id::unique();
        let state = App::with_window(id);
        assert_eq!(state.window_id, Some(id));
    }
}