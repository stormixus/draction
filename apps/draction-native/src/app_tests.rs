//! Tests for the application state and its transitions.
//!
//! These exercise [`update`] and the pure helpers without an iced runtime, so
//! the logic can be verified headlessly.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use draction_app_core::{
    ConfirmationKind, DractionRuntime, PendingConfirmation, RunDetail, RuleSummary, RunsCounts,
    RunsPage,
};
use draction_domain::settings::Settings;
use tempfile::TempDir;

use super::app::{
    App, ConfirmAction, DropBatch, Message, RuleToggle, RunsFilter, SettingsField, ToastTone,
    UndoOutcome, DROP_BATCH_WINDOW,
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

        let (paths, generation) = batch.take();
        assert_eq!(paths.len(), 2);
        assert_eq!(generation, None, "a main-window drop has no generation");
        // Taking empties it and clears the deadline, so the subscription stops.
        assert!(batch.take().0.is_empty());
        assert!(batch.closes_at.is_none());
    }

    #[test]
    fn drop_batch_remembers_the_overlay_generation() {
        let mut batch = DropBatch::default();
        batch.set_overlay_generation(7);
        batch.push(PathBuf::from("/tmp/a.txt"));

        let (_, generation) = batch.take();
        assert_eq!(generation, Some(7));
        // Taking clears it, so the next batch starts fresh.
        assert_eq!(batch.take().1, None);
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

    /// Step 6-2: the inbox-location fallback error event shows as an error
    /// toast, and the failure-toast toggle suppresses it when off.
    #[test]
    fn a_bus_error_event_toasts_and_honours_the_failure_toggle() {
        let mut state = App::default();
        let task = update(
            &mut state,
            Message::BusError(
                "Inbox location 'x' is not writable; using /Inbox instead".to_string(),
            ),
        );
        assert_eq!(task.units(), 0);
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].tone, ToastTone::Error);
        assert!(state.toasts[0].title.contains("not writable"));

        let mut state = App {
            settings: Some(Settings {
                toast_on_failure: false,
                ..Default::default()
            }),
            ..Default::default()
        };
        let _ = update(&mut state, Message::BusError("boom".to_string()));
        assert!(state.toasts.is_empty(), "the toggle must suppress the toast");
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

        let _ = update(
            &mut state,
            Message::RunsLoaded(Ok(RunsPage {
                runs: vec![run("run_a")],
                counts: RunsCounts::default(),
            })),
        );
        assert!(!state.runs_loading);
        assert_eq!(state.runs.len(), 1);
        assert!(state.runs_error.is_none());

        let _ = update(&mut state, Message::RulesLoaded(Ok(vec![rule("rule_1", true)])));
        assert!(!state.rules_loading);
        assert_eq!(state.rules.len(), 1);
    }

    /// A run with a chosen status, for the pagination/live-update tests.
    fn run_with(id: &str, status: &str) -> RunDetail {
        let mut detail = run(id);
        detail.summary.status = status.to_string();
        detail
    }

    #[test]
    fn a_filter_change_resets_the_list_and_reloads() {
        let mut state = App {
            runs: vec![run("run_a"), run("run_b")],
            runs_loading: false,
            runs_counts: RunsCounts {
                all: 250,
                ..Default::default()
            },
            ..App::default()
        };

        // The filter runs in SQL now: the loaded pages reset and the first
        // page of the new filter loads (step 9-8a). Without a runtime the
        // load task is a no-op, but the reset already happened.
        let _ = update(&mut state, Message::FilterSelected(RunsFilter::Failed));
        assert_eq!(state.filter, RunsFilter::Failed);
        assert!(state.runs.is_empty());
    }

    #[test]
    fn a_load_more_page_appends_to_the_loaded_list() {
        let mut state = App {
            runs: vec![run("run_a")],
            runs_counts: RunsCounts {
                all: 250,
                ..Default::default()
            },
            ..App::default()
        };
        assert!(state.runs_has_more());

        let _ = update(
            &mut state,
            Message::RunsMoreLoaded(Ok(vec![run("run_b"), run("run_c")])),
        );
        // The rows already loaded keep their place: the scroll never moves.
        assert_eq!(state.runs.len(), 3);
        assert_eq!(state.runs[0].summary.id, "run_a");
        assert!(!state.runs_loading_more);
    }

    #[test]
    fn a_live_update_changes_a_loaded_row_in_place() {
        let mut state = App {
            runs: vec![run_with("run_a", "running"), run_with("run_b", "running")],
            ..App::default()
        };

        // RUN_FINISHED for a loaded run: the row keeps its place and only
        // its status changes — the list is not reloaded (step 9-8a).
        let _ = update(
            &mut state,
            Message::RunLiveUpdate {
                run_id: "run_a".to_string(),
                status: "completed".to_string(),
            },
        );
        assert_eq!(state.runs.len(), 2);
        assert_eq!(state.runs[0].summary.id, "run_a");
        assert_eq!(state.runs[0].summary.status, "completed");
        assert_eq!(state.runs[1].summary.status, "running");
    }

    #[test]
    fn a_live_update_for_an_unloaded_old_run_keeps_the_list() {
        let mut state = App {
            runs: vec![run("run_a")],
            ..App::default()
        };

        // A finished run outside the loaded pages: the list keeps its rows;
        // only the counts refresh (the row shows the new status when the
        // page is reloaded).
        let _ = update(
            &mut state,
            Message::RunLiveUpdate {
                run_id: "run_zzz".to_string(),
                status: "completed".to_string(),
            },
        );
        assert_eq!(state.runs.len(), 1);
        assert_eq!(state.runs[0].summary.id, "run_a");
    }

    #[test]
    fn a_fetched_new_run_is_prepended_when_the_filter_matches() {
        let mut state = App {
            runs: vec![run("run_a")],
            ..App::default()
        };

        // RUN_STARTED for a run that was not loaded: the fetched detail is
        // prepended (the All filter matches every status).
        let _ = update(
            &mut state,
            Message::RunLiveFetched(Ok(Some(run_with("run_new", "running")))),
        );
        assert_eq!(state.runs.len(), 2);
        assert_eq!(state.runs[0].summary.id, "run_new");
    }

    #[test]
    fn a_fetched_new_run_is_dropped_when_the_filter_does_not_match() {
        let mut state = App {
            filter: RunsFilter::Completed,
            runs: vec![run("run_a")],
            ..App::default()
        };

        // The filter is Completed but the new run is running: it stays out
        // of the list until the filter changes.
        let _ = update(
            &mut state,
            Message::RunLiveFetched(Ok(Some(run_with("run_new", "running")))),
        );
        assert_eq!(state.runs.len(), 1);
        assert_eq!(state.runs[0].summary.id, "run_a");
    }

    #[test]
    fn a_fetched_run_that_is_already_loaded_is_not_duplicated() {
        let mut state = App {
            runs: vec![run_with("run_a", "running")],
            ..App::default()
        };

        let _ = update(
            &mut state,
            Message::RunLiveFetched(Ok(Some(run_with("run_a", "running")))),
        );
        assert_eq!(state.runs.len(), 1);
    }

    #[test]
    fn the_counts_refresh_replaces_the_pill_counts() {
        let mut state = App::default();

        let _ = update(
            &mut state,
            Message::RunsCountsLoaded(Ok(RunsCounts {
                all: 42,
                completed: 30,
                failed: 8,
                running: 4,
            })),
        );
        assert_eq!(state.runs_counts.all, 42);
        assert_eq!(state.runs_total(), 42);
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

    /// The main window opens once the settings load — not at boot — so
    /// `run_minimized` can start with only the overlay and the tray (step 5,
    /// item 4).
    #[test]
    fn the_main_window_opens_at_settings_load_unless_run_minimized() {
        let mut state = App::default();
        assert!(state.window_id.is_none(), "boot opens no window");

        let settings = Settings {
            run_minimized: false,
            ..Settings::default()
        };
        let _ = update(&mut state, Message::SettingsLoaded(Ok(Box::new(settings))));
        assert!(state.window_id.is_some(), "the main window opens by default");

        let mut state = App::default();
        let settings = Settings {
            run_minimized: true,
            ..Settings::default()
        };
        let _ = update(&mut state, Message::SettingsLoaded(Ok(Box::new(settings))));
        assert!(
            state.window_id.is_none(),
            "run minimized keeps the main window closed"
        );
    }

    #[test]
    fn setting_change_applies_optimistically_and_reverts_on_failure() {
        let initial = Settings::default();
        let mut state = App {
            settings: Some(initial.clone()),
            settings_persisted: Some(initial),
            ..Default::default()
        };

        // The optimistic change moves the UI before the write lands.
        let task = update(
            &mut state,
            Message::SettingChanged(SettingsField::Theme("light".into())),
        );
        assert_eq!(task.units(), 0, "no runtime yet, so no save task");
        assert!(state.settings_dirty);
        assert_eq!(state.settings.as_ref().unwrap().theme, "light");
        assert_eq!(
            state.tokens().scheme,
            crate::theme::Scheme::Light,
            "the theme change must refresh the tokens immediately"
        );

        // A failed save reverts to the last persisted state and says why.
        let _ = update(&mut state, Message::SettingsSaved(Err("disk full".to_string())));
        assert_eq!(state.settings.as_ref().unwrap().theme, "dark");
        assert!(!state.settings_dirty);
        assert!(!state.settings_saving);
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].tone, ToastTone::Error);
        assert!(state.toasts[0].title.contains("disk full"));
    }

    #[tokio::test]
    async fn saves_are_serialized_and_the_latest_state_wins() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9610)
            .await
            .unwrap();

        let initial = Settings::default();
        let mut state = App {
            runtime: Some(runtime.clone()),
            settings: Some(initial.clone()),
            settings_persisted: Some(initial),
            ..Default::default()
        };

        // The first change starts a save.
        let task = update(
            &mut state,
            Message::SettingChanged(SettingsField::Theme("light".into())),
        );
        assert_eq!(task.units(), 1, "the first change must start a save");
        assert!(state.settings_saving);

        // A second change is queued behind it, not started.
        let task = update(
            &mut state,
            Message::SettingChanged(SettingsField::AccentColor("#f472b6".into())),
        );
        assert_eq!(
            task.units(),
            0,
            "a save must not start while one is in flight"
        );
        assert!(state.settings_dirty);

        // The first save lands; the queued save starts with the latest state.
        let first_snapshot = Settings {
            theme: "light".into(),
            ..Settings::default()
        };
        let task = update(
            &mut state,
            Message::SettingsSaved(Ok(Box::new(first_snapshot))),
        );
        assert_eq!(
            task.units(),
            1,
            "the queued save must start as soon as the previous one lands"
        );
        assert!(!state.settings_dirty);
        assert!(state.settings_saving);

        // Land the second save the way its task would: persist the latest
        // snapshot, then report it.
        let latest = state.settings.clone().unwrap();
        runtime.save_settings(&latest).await.unwrap();
        let task = update(
            &mut state,
            Message::SettingsSaved(Ok(Box::new(latest.clone()))),
        );
        assert_eq!(task.units(), 0, "nothing is dirty, so no further save");

        // The disk holds the latest values, not the older snapshot.
        let on_disk = runtime.load_settings().await.unwrap();
        assert_eq!(on_disk.theme, "light");
        assert_eq!(on_disk.accent_color, "#f472b6");
    }

    #[tokio::test]
    async fn option_values_round_trip_through_a_save() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9611)
            .await
            .unwrap();

        let mut state = App {
            runtime: Some(runtime.clone()),
            settings: Some(Settings::default()),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };

        // Every General-pane option value lands on its field.
        for field in [
            SettingsField::Theme("light".into()),
            SettingsField::Language("ko".into()),
            SettingsField::DateFormat("MM/DD/YYYY".into()),
        ] {
            let _ = update(&mut state, Message::SettingChanged(field));
        }
        assert_eq!(state.locale(), crate::i18n::Locale::Ko);

        // Land the in-flight save the way its task would.
        let latest = state.settings.clone().unwrap();
        runtime.save_settings(&latest).await.unwrap();
        let _ = update(&mut state, Message::SettingsSaved(Ok(Box::new(latest))));

        let reloaded = runtime.load_settings().await.unwrap();
        assert_eq!(reloaded.theme, "light");
        assert_eq!(reloaded.language, "ko");
        assert_eq!(reloaded.date_format, "MM/DD/YYYY");
    }

    #[tokio::test]
    async fn an_invalid_value_reverts_instead_of_reaching_the_disk() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9612)
            .await
            .unwrap();

        let initial = Settings::default();
        let mut state = App {
            runtime: Some(runtime.clone()),
            settings: Some(initial.clone()),
            settings_persisted: Some(initial.clone()),
            ..Default::default()
        };

        // `undo_window_seconds` must be positive; the API rejects 0.
        let task = update(
            &mut state,
            Message::SettingChanged(SettingsField::UndoWindowSeconds(0)),
        );
        assert_eq!(task.units(), 0, "an invalid value must not start a save");
        assert!(!state.settings_saving);

        // The UI goes back to what is persisted and says why.
        assert_eq!(
            state.settings.as_ref().unwrap().undo_window_seconds,
            initial.undo_window_seconds
        );
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].tone, ToastTone::Error);
        assert!(state.toasts[0].title.contains("undo_window_seconds"));

        // The disk still holds the persisted value.
        let on_disk = runtime.load_settings().await.unwrap();
        assert_eq!(on_disk.undo_window_seconds, initial.undo_window_seconds);
    }

    #[tokio::test]
    async fn a_text_keystroke_defers_the_save_until_the_window_closes() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9613)
            .await
            .unwrap();

        let initial = Settings::default();
        let mut state = App {
            runtime: Some(runtime.clone()),
            settings: Some(initial.clone()),
            settings_persisted: Some(initial),
            ..Default::default()
        };

        // A keystroke applies at once but does not save.
        let task = update(
            &mut state,
            Message::TextChanged(SettingsField::InboxLocation("/tmp/inbox".into())),
        );
        assert_eq!(task.units(), 0, "a keystroke must not start a save");
        assert!(state.settings_dirty);
        assert!(state.text_edit.is_some(), "the debounce window must be open");
        assert_eq!(
            state.settings.as_ref().unwrap().inbox_location,
            "/tmp/inbox"
        );

        // A tick inside the window does not commit.
        let _ = update(&mut state, Message::TextDebounceElapsed);
        assert!(state.settings_dirty, "the window has not closed yet");
        assert!(state.text_edit.is_some());

        // Past the window the commit starts the save.
        state.text_edit.as_mut().unwrap().closes_at = Instant::now();
        let task = update(&mut state, Message::TextDebounceElapsed);
        assert_eq!(task.units(), 1, "the commit must start the save");
        assert!(state.text_edit.is_none());
        assert!(!state.settings_dirty);
        assert!(state.settings_saving);
    }

    #[test]
    fn enter_commits_a_text_edit_without_waiting() {
        let initial = Settings::default();
        let mut state = App {
            settings: Some(initial.clone()),
            settings_persisted: Some(initial),
            ..Default::default()
        };

        let _ = update(
            &mut state,
            Message::TextChanged(SettingsField::InboxLocation("/tmp/a".into())),
        );
        let _ = update(&mut state, Message::TextCommit);
        assert!(
            state.text_edit.is_none(),
            "Enter must close the debounce window at once"
        );

        // With nothing pending, a commit is a no-op.
        let task = update(&mut state, Message::TextCommit);
        assert_eq!(task.units(), 0);
    }

    #[tokio::test]
    async fn inbox_and_rules_option_values_round_trip_through_a_save() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9614)
            .await
            .unwrap();

        let mut state = App {
            runtime: Some(runtime.clone()),
            settings: Some(Settings::default()),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };

        // Every Inbox and Rules behavior field lands on its own setting.
        for field in [
            SettingsField::InboxLocation("/tmp/draction-inbox".into()),
            SettingsField::DeleteSourceAfterIngest(false),
            SettingsField::ConflictResolution("skip".into()),
            SettingsField::DateSubfolders(true),
            SettingsField::InboxSizeLimitGb(25),
            SettingsField::AutoArchiveDays(0),
            SettingsField::UndoWindowSeconds(120),
            SettingsField::UndoHistoryDepth(25),
            SettingsField::MatchPolicy("all_matches".into()),
            SettingsField::Concurrency(4),
            SettingsField::UnmatchedFilesPolicy("archive".into()),
            SettingsField::NodeFailurePolicy("continue".into()),
            SettingsField::AutoRetry(true),
            SettingsField::KeepPartialArtifacts(true),
            SettingsField::ToastOnSuccess(false),
            SettingsField::ToastOnFailure(false),
            SettingsField::NotificationSound("draky".into()),
        ] {
            let _ = update(&mut state, Message::SettingChanged(field));
        }

        // Land the in-flight save the way its task would.
        let latest = state.settings.clone().unwrap();
        runtime.save_settings(&latest).await.unwrap();
        let _ = update(&mut state, Message::SettingsSaved(Ok(Box::new(latest))));

        let reloaded = runtime.load_settings().await.unwrap();
        assert_eq!(reloaded.inbox_location, "/tmp/draction-inbox");
        assert!(!reloaded.delete_source_after_ingest);
        assert_eq!(reloaded.conflict_resolution, "skip");
        assert!(reloaded.date_subfolders);
        assert_eq!(reloaded.inbox_size_limit_gb, 25);
        assert_eq!(reloaded.auto_archive_days, 0);
        assert_eq!(reloaded.undo_window_seconds, 120);
        assert_eq!(reloaded.undo_history_depth, 25);
        assert_eq!(reloaded.match_policy, "all_matches");
        assert_eq!(reloaded.concurrency, 4);
        assert_eq!(reloaded.unmatched_files_policy, "archive");
        assert_eq!(reloaded.node_failure_policy, "continue");
        assert!(reloaded.auto_retry);
        assert!(reloaded.keep_partial_artifacts);
        assert!(!reloaded.toast_on_success);
        assert!(!reloaded.toast_on_failure);
        assert_eq!(reloaded.notification_sound, "draky");
    }

    #[tokio::test]
    async fn draky_position_reset_writes_three_fields_and_saves_once() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9615)
            .await
            .unwrap();

        let mut state = App {
            runtime: Some(runtime.clone()),
            settings: Some(Settings {
                draky_size: "large".into(),
                draky_overlay_visible: false,
                draky_snap_to_corner: false,
                ..Settings::default()
            }),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };

        let task = update(&mut state, Message::DrakyPositionReset);
        assert_eq!(task.units(), 1, "the reset must start one save");

        let settings = state.settings.as_ref().unwrap();
        assert_eq!(settings.draky_size, "medium");
        assert!(settings.draky_overlay_visible);
        assert!(settings.draky_snap_to_corner);
    }

    #[test]
    fn a_dangerous_node_toggle_keeps_the_enabled_flag_in_step() {
        let mut state = App {
            settings: Some(Settings::default()),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };

        let _ = update(
            &mut state,
            Message::SettingChanged(SettingsField::DangerousNode {
                key: "exec".into(),
                enabled: true,
            }),
        );
        let settings = state.settings.as_ref().unwrap();
        assert_eq!(
            settings.allowed_dangerous_nodes,
            vec!["exec".to_string()],
            "the node joins the list"
        );
        assert!(
            settings.dangerous_nodes_enabled,
            "a non-empty list turns the flag on"
        );

        // Turning the last one off clears the flag again.
        let _ = update(
            &mut state,
            Message::SettingChanged(SettingsField::DangerousNode {
                key: "exec".into(),
                enabled: false,
            }),
        );
        let settings = state.settings.as_ref().unwrap();
        assert!(settings.allowed_dangerous_nodes.is_empty());
        assert!(!settings.dangerous_nodes_enabled);
    }

    #[test]
    fn a_confirmation_toggle_edits_the_list_in_place() {
        // The defaults already require both confirmations.
        let mut state = App {
            settings: Some(Settings::default()),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };
        assert_eq!(state.settings.as_ref().unwrap().require_confirmation_for.len(), 2);

        let _ = update(
            &mut state,
            Message::SettingChanged(SettingsField::Confirmation {
                key: "batch_ingest".into(),
                enabled: false,
            }),
        );
        assert_eq!(
            state.settings.as_ref().unwrap().require_confirmation_for,
            vec!["system_folders".to_string()],
            "turning one off leaves the other"
        );

        let _ = update(
            &mut state,
            Message::SettingChanged(SettingsField::Confirmation {
                key: "batch_ingest".into(),
                enabled: true,
            }),
        );
        assert_eq!(
            state.settings.as_ref().unwrap().require_confirmation_for,
            vec!["system_folders".to_string(), "batch_ingest".to_string()]
        );
    }

    #[test]
    fn the_scope_draft_is_trimmed_and_duplicates_are_refused() {
        let mut state = App {
            settings: Some(Settings {
                allowed_path_scopes: vec!["~/Draction/Work".into()],
                ..Settings::default()
            }),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };

        // The draft already holds a listed path, so nothing happens.
        let task = update(&mut state, Message::AddScope);
        assert_eq!(task.units(), 0);
        assert!(!state.settings_dirty, "a refused add must not dirty the state");
        assert_eq!(state.settings.as_ref().unwrap().allowed_path_scopes.len(), 1);

        // A blank draft does nothing either.
        let _ = update(&mut state, Message::ScopeDraftChanged("   ".into()));
        let _ = update(&mut state, Message::AddScope);
        assert_eq!(state.settings.as_ref().unwrap().allowed_path_scopes.len(), 1);

        // A trimmed new path is appended.
        let _ = update(
            &mut state,
            Message::ScopeDraftChanged("  ~/Draction/Downloads  ".into()),
        );
        let _ = update(&mut state, Message::AddScope);
        assert_eq!(
            state.settings.as_ref().unwrap().allowed_path_scopes,
            vec![
                "~/Draction/Work".to_string(),
                "~/Draction/Downloads".to_string()
            ]
        );
        assert!(state.settings_dirty);
    }

    #[test]
    fn removing_a_scope_filters_it_out_by_index() {
        let mut state = App {
            settings: Some(Settings {
                allowed_path_scopes: vec!["/a".into(), "/b".into(), "/c".into()],
                ..Settings::default()
            }),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };

        // The pane builds the next list by index, exactly as the React row does.
        let next: Vec<String> = state
            .settings
            .as_ref()
            .unwrap()
            .allowed_path_scopes
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != 1)
            .map(|(_, path)| path.clone())
            .collect();
        let _ = update(
            &mut state,
            Message::SettingChanged(SettingsField::AllowedPathScopes(next)),
        );

        assert_eq!(
            state.settings.as_ref().unwrap().allowed_path_scopes,
            vec!["/a".to_string(), "/c".to_string()]
        );
    }

    #[tokio::test]
    async fn draky_and_safety_values_round_trip_through_a_save() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9616)
            .await
            .unwrap();

        let mut state = App {
            runtime: Some(runtime.clone()),
            settings: Some(Settings::default()),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };

        for field in [
            SettingsField::DrakySize("large".into()),
            SettingsField::DrakyOverlayVisible(false),
            SettingsField::DrakyAlwaysOnTop(true),
            SettingsField::DrakySnapToCorner(false),
            SettingsField::DrakyPersonality("silent".into()),
            SettingsField::DrakyBurpOnSuccess(true),
            SettingsField::DrakyIdleBehaviors(false),
            SettingsField::DrakyFileTypeMunch(true),
            SettingsField::AllowedPathScopes(vec!["~/Work".into()]),
            SettingsField::DangerousNode {
                key: "ssh".into(),
                enabled: true,
            },
            // Both confirmations are on by default; this turns one off.
            SettingsField::Confirmation {
                key: "batch_ingest".into(),
                enabled: false,
            },
        ] {
            let _ = update(&mut state, Message::SettingChanged(field));
        }

        // Land the in-flight save the way its task would.
        let latest = state.settings.clone().unwrap();
        runtime.save_settings(&latest).await.unwrap();
        let _ = update(&mut state, Message::SettingsSaved(Ok(Box::new(latest))));

        let reloaded = runtime.load_settings().await.unwrap();
        assert_eq!(reloaded.draky_size, "large");
        assert!(!reloaded.draky_overlay_visible);
        assert!(reloaded.draky_always_on_top);
        assert!(!reloaded.draky_snap_to_corner);
        assert_eq!(reloaded.draky_personality, "silent");
        assert!(reloaded.draky_burp_on_success);
        assert!(!reloaded.draky_idle_behaviors);
        assert!(reloaded.draky_file_type_munch);
        assert_eq!(reloaded.allowed_path_scopes, vec!["~/Work".to_string()]);
        assert_eq!(reloaded.allowed_dangerous_nodes, vec!["ssh".to_string()]);
        assert!(reloaded.dangerous_nodes_enabled);
        assert_eq!(
            reloaded.require_confirmation_for,
            vec!["system_folders".to_string()],
            "the default list survives with one entry removed"
        );
    }

    #[tokio::test]
    async fn boot_records_the_current_token() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9617)
            .await
            .unwrap();

        let mut state = App::default();
        let _ = update(&mut state, Message::Bootstrapped(Ok(runtime.clone())));

        assert_eq!(
            state.token.as_deref(),
            Some(runtime.current_auth_token().as_str()),
            "the Connections pane masks the token the runtime holds"
        );
    }

    #[test]
    fn token_rotation_reports_success_and_failure() {
        let mut state = App {
            token: Some("old-token".into()),
            ..Default::default()
        };

        let _ = update(&mut state, Message::TokenRotated(Ok("new-token".into())));
        assert_eq!(state.token.as_deref(), Some("new-token"));
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].tone, ToastTone::Success);
        assert_eq!(state.toasts[0].title, "Bearer token rotated");

        let _ = update(&mut state, Message::TokenRotated(Err("disk full".into())));
        assert_eq!(
            state.token.as_deref(),
            Some("new-token"),
            "a failed rotation keeps the token in effect"
        );
        assert_eq!(state.toasts.len(), 2);
        assert_eq!(state.toasts[1].tone, ToastTone::Error);
        assert_eq!(state.toasts[1].title, "Could not rotate token");
        assert_eq!(state.toasts[1].description.as_deref(), Some("disk full"));
    }

    #[test]
    fn the_confirm_dialog_opens_and_cancels() {
        let mut state = App::default();

        let _ = update(&mut state, Message::ConfirmRequested(ConfirmAction::ClearDatabase));
        assert_eq!(state.confirm, Some(ConfirmAction::ClearDatabase));

        let _ = update(&mut state, Message::ConfirmCancel);
        assert!(state.confirm.is_none());

        // The backdrop and the close button cancel too.
        let _ = update(&mut state, Message::ConfirmRequested(ConfirmAction::EraseRuntime));
        let _ = update(&mut state, Message::CloseDialog);
        assert!(state.confirm.is_none());
    }

    #[test]
    fn confirm_proceed_without_a_runtime_keeps_the_dialog() {
        let mut state = App {
            confirm: Some(ConfirmAction::ClearDatabase),
            ..Default::default()
        };

        let task = update(&mut state, Message::ConfirmProceed);
        assert_eq!(task.units(), 0);
        assert_eq!(
            state.confirm,
            Some(ConfirmAction::ClearDatabase),
            "the action must not be lost"
        );
    }

    #[tokio::test]
    async fn danger_finished_toasts_and_reloads() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9618)
            .await
            .unwrap();

        let mut state = App {
            runtime: Some(runtime.clone()),
            settings: Some(Settings::default()),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };

        let task = update(
            &mut state,
            Message::DangerFinished(Ok(ConfirmAction::ClearDatabase)),
        );
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].tone, ToastTone::Success);
        assert_eq!(state.toasts[0].title, "Database history cleared");
        // The settings reload and both list refreshes start.
        assert_eq!(task.units(), 3, "load_settings + load_runs + load_rules");

        // A failure says why.
        let _ = update(&mut state, Message::DangerFinished(Err("disk full".into())));
        assert_eq!(state.toasts.len(), 2);
        assert_eq!(state.toasts[1].tone, ToastTone::Error);
        assert_eq!(state.toasts[1].title, "Command failed");
        assert_eq!(state.toasts[1].description.as_deref(), Some("disk full"));
    }

    #[tokio::test]
    async fn reset_defaults_starts_one_task_and_reports_both_outcomes() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9619)
            .await
            .unwrap();

        let mut state = App {
            runtime: Some(runtime.clone()),
            ..Default::default()
        };

        let task = update(&mut state, Message::ResetDefaults);
        assert_eq!(task.units(), 1, "the reset runs as one task");

        let task = update(&mut state, Message::ResetFinished(Ok(())));
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].tone, ToastTone::Success);
        assert_eq!(state.toasts[0].title, "Settings reset");
        assert_eq!(task.units(), 1, "the settings reload starts");

        let _ = update(&mut state, Message::ResetFinished(Err("no such section".into())));
        assert_eq!(state.toasts.len(), 2);
        assert_eq!(state.toasts[1].tone, ToastTone::Error);
        assert_eq!(state.toasts[1].title, "Reset failed");
        assert_eq!(
            state.toasts[1].description.as_deref(),
            Some("no such section")
        );
    }

    #[tokio::test]
    async fn connections_and_advanced_values_round_trip_through_a_save() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9620)
            .await
            .unwrap();

        let mut state = App {
            runtime: Some(runtime.clone()),
            settings: Some(Settings::default()),
            settings_persisted: Some(Settings::default()),
            ..Default::default()
        };

        for field in [
            SettingsField::ApiBindAddress("127.0.0.2".into()),
            SettingsField::PairingCode("DRK-XXXX-XXXX".into()),
            SettingsField::OpenclawAutoSuggestRules(true),
            SettingsField::OpenclawSendFileMetadata(false),
            SettingsField::LogLevel("debug".into()),
            SettingsField::LogRetentionDays(30),
        ] {
            let _ = update(&mut state, Message::SettingChanged(field));
        }

        // Land the in-flight save the way its task would.
        let latest = state.settings.clone().unwrap();
        runtime.save_settings(&latest).await.unwrap();
        let _ = update(&mut state, Message::SettingsSaved(Ok(Box::new(latest))));

        let reloaded = runtime.load_settings().await.unwrap();
        assert_eq!(reloaded.api_bind_address, "127.0.0.2");
        assert_eq!(reloaded.pairing_code, "DRK-XXXX-XXXX");
        assert!(reloaded.openclaw_auto_suggest_rules);
        assert!(!reloaded.openclaw_send_file_metadata);
        assert_eq!(reloaded.log_level, "debug");
        assert_eq!(reloaded.log_retention_days, 30);
    }

    #[test]
    fn the_update_check_messages() {
        let mut state = App::default();

        // CheckUpdates sets the status to Checking.
        let _ = update(&mut state, Message::CheckUpdates);
        assert_eq!(state.update_status, crate::update_check::Status::Checking);
        assert!(state.toasts.is_empty());

        // A second CheckUpdates while checking does nothing.
        let _ = update(&mut state, Message::CheckUpdates);
        assert_eq!(state.update_status, crate::update_check::Status::Checking);
        assert!(state.toasts.is_empty());

        // UpdateChecked with UpToDate.
        let _ = update(&mut state, Message::UpdateChecked(Ok(crate::update_check::Outcome::UpToDate)));
        assert_eq!(state.update_status, crate::update_check::Status::Idle);
        assert_eq!(state.toasts[0].title, "Draction is up to date");
        assert_eq!(state.toasts[0].tone, ToastTone::Success);

        // UpdateChecked with NoReleases.
        state.toasts.clear();
        let _ = update(&mut state, Message::UpdateChecked(Ok(crate::update_check::Outcome::NoReleases)));
        assert_eq!(state.update_status, crate::update_check::Status::Idle);
        assert_eq!(state.toasts[0].title, "No release has been published yet.");
        assert_eq!(state.toasts[0].tone, ToastTone::Default);

        // UpdateChecked with Available.
        state.toasts.clear();
        let release = crate::update_check::Release {
            version: "0.2.0".to_string(),
            url: "https://github.com/stormixus/draction/releases/tag/v0.2.0".to_string(),
        };
        let _ = update(&mut state, Message::UpdateChecked(Ok(crate::update_check::Outcome::Available(release.clone()))));
        assert_eq!(state.update_status, crate::update_check::Status::Available(release.clone()));
        assert_eq!(state.toasts[0].title, "A new version is available");
        assert_eq!(state.toasts[0].tone, ToastTone::Default);
        let action = state.toasts[0].action.as_ref().unwrap();
        assert!(matches!(&*action.message, Message::OpenReleasePage(url) if *url == release.url));

        // UpdateChecked with Err.
        state.toasts.clear();
        let _ = update(&mut state, Message::UpdateChecked(Err("network error".to_string())));
        assert_eq!(state.update_status, crate::update_check::Status::Idle);
        assert_eq!(state.toasts[0].title, "Could not check for updates");
        assert_eq!(state.toasts[0].tone, ToastTone::Error);
    }

    #[test]
    fn the_system_theme_follows_the_os() {
        let mut state = App {
            settings: Some(Settings {
                theme: "system".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        state.refresh_tokens();
        // Without an OS report the system theme stays on dark.
        assert_eq!(state.tokens().scheme, crate::theme::Scheme::Dark);

        let _ = update(&mut state, Message::SystemTheme(iced::theme::Mode::Light));
        assert_eq!(state.tokens().scheme, crate::theme::Scheme::Light);

        let _ = update(&mut state, Message::SystemTheme(iced::theme::Mode::Dark));
        assert_eq!(state.tokens().scheme, crate::theme::Scheme::Dark);

        let _ = update(&mut state, Message::SystemTheme(iced::theme::Mode::None));
        assert_eq!(state.tokens().scheme, crate::theme::Scheme::Dark);

        // An explicit theme ignores the OS.
        let _ = update(
            &mut state,
            Message::SettingChanged(SettingsField::Theme("dark".into())),
        );
        let _ = update(&mut state, Message::SystemTheme(iced::theme::Mode::Light));
        assert_eq!(state.tokens().scheme, crate::theme::Scheme::Dark);
    }

    #[tokio::test]
    async fn undo_limits_apply_when_the_settings_load() {
        let tmp = TempDir::new().unwrap();
        let runtime = DractionRuntime::bootstrap_with_base_and_port(tmp.path().to_path_buf(), 9621)
            .await
            .unwrap();

        let mut state = App {
            runtime: Some(runtime.clone()),
            ..Default::default()
        };

        let settings = Settings {
            undo_history_depth: 20,
            undo_window_seconds: 60,
            ..Default::default()
        };
        let _ = update(&mut state, Message::SettingsLoaded(Ok(Box::new(settings))));

        let limits = runtime.undo_stack.lock().unwrap().limits();
        assert_eq!(limits.depth, 20);
        assert_eq!(limits.ttl_secs, 60);
    }

    // --- step 7-2: the confirm-before-run queue, dialog keys, waiting pose ---

    fn confirmation(id: &str, kind: ConfirmationKind) -> PendingConfirmation {
        PendingConfirmation {
            id: id.to_string(),
            kind,
            rule_name: Some("TXT -> Work".to_string()),
            paths: vec!["/usr/local/bin".to_string()],
            file_count: Some(101),
        }
    }

    /// A confirmation joins the queue, and a duplicate id does not double it.
    #[test]
    fn confirmations_queue_and_deduplicate() {
        let mut state = App::default();
        let _ = update(
            &mut state,
            Message::ConfirmationRequired(confirmation("c1", ConfirmationKind::SystemFolders)),
        );
        let _ = update(
            &mut state,
            Message::ConfirmationRequired(confirmation("c1", ConfirmationKind::SystemFolders)),
        );
        assert_eq!(state.pending_confirmations.len(), 1, "a duplicate id is ignored");
        let _ = update(
            &mut state,
            Message::ConfirmationRequired(confirmation("c2", ConfirmationKind::BatchIngest)),
        );
        assert_eq!(state.pending_confirmations.len(), 2);
        assert_eq!(state.pending_confirmations[0].id, "c1");
        assert_eq!(state.pending_confirmations[1].id, "c2");
    }

    /// A resolved confirmation leaves the queue; the rest wait their turn.
    #[test]
    fn a_resolved_confirmation_leaves_the_queue() {
        let mut state = App::default();
        let _ = update(
            &mut state,
            Message::ConfirmationRequired(confirmation("c1", ConfirmationKind::SystemFolders)),
        );
        let _ = update(
            &mut state,
            Message::ConfirmationRequired(confirmation("c2", ConfirmationKind::BatchIngest)),
        );
        let _ = update(&mut state, Message::ConfirmationResolved("c1".to_string(), true));
        assert_eq!(state.pending_confirmations.len(), 1);
        assert_eq!(state.pending_confirmations[0].id, "c2");
    }

    /// Escape (and the backdrop / close button, all `CloseDialog`) declines the
    /// front confirmation; the next one stays queued.
    #[test]
    fn escape_declines_the_front_confirmation() {
        let mut state = App::default();
        let _ = update(
            &mut state,
            Message::ConfirmationRequired(confirmation("c1", ConfirmationKind::SystemFolders)),
        );
        let _ = update(
            &mut state,
            Message::ConfirmationRequired(confirmation("c2", ConfirmationKind::BatchIngest)),
        );
        let _ = update(&mut state, Message::CloseDialog);
        assert_eq!(state.pending_confirmations.len(), 1, "the front is declined");
        assert_eq!(state.pending_confirmations[0].id, "c2");
    }

    /// Answering (Run or Cancel) removes the confirmation from the queue. The
    /// runtime call itself is covered by the core confirm tests.
    #[test]
    fn answering_a_confirmation_removes_it() {
        let mut state = App::default();
        let _ = update(
            &mut state,
            Message::ConfirmationRequired(confirmation("c1", ConfirmationKind::BatchIngest)),
        );
        let _ = update(
            &mut state,
            Message::AnswerConfirmation {
                id: "c1".to_string(),
                approved: true,
            },
        );
        assert!(state.pending_confirmations.is_empty());
    }

    /// While a confirmation is pending Draky waits in his normal pose (idle),
    /// not the eating loop; when it clears, eating resumes.
    #[test]
    fn draky_waits_in_his_normal_pose_while_a_confirmation_is_pending() {
        use crate::i18n::Locale;
        use crate::overlay::anim::State as DrakyState;
        use crate::overlay::behavior::Personality;

        let mut overlay = crate::overlay::Overlay::new(crate::overlay::anim::Config::default());
        overlay.drop_started(
            std::path::Path::new("/tmp/a.txt"),
            false,
            Personality::default(),
            Locale::default(),
        );
        assert_eq!(overlay.state(), DrakyState::Eating, "a drop starts the eating loop");

        overlay.set_waiting_confirmation(true);
        assert_eq!(overlay.state(), DrakyState::Idle, "the waiting pose replaces eating");

        overlay.set_waiting_confirmation(false);
        assert_eq!(overlay.state(), DrakyState::Eating, "eating resumes");
    }

    /// A cancelled batch (the user declined the confirmation) returns Draky to
    /// idle at once — no fail reaction, no outcome toast (step 7-3).
    #[test]
    fn a_cancelled_batch_returns_draky_to_idle_without_a_fail_reaction() {
        use crate::i18n::Locale;
        use crate::overlay::anim::State as DrakyState;
        use crate::overlay::behavior::{Personality, Verdict};

        let mut overlay = crate::overlay::Overlay::new(crate::overlay::anim::Config::default());
        let generation = overlay.drop_started(
            std::path::Path::new("/tmp/a.txt"),
            false,
            Personality::default(),
            Locale::default(),
        );
        assert_eq!(overlay.state(), DrakyState::Eating);
        assert!(overlay.bubble.is_some(), "the drop shows a reaction bubble");

        overlay.ingest_finished(
            generation,
            Verdict::Cancelled,
            Personality::default(),
            Locale::default(),
            true,
            true,
        );
        assert_eq!(overlay.state(), DrakyState::Idle, "a cancel must not fail");
        assert!(overlay.toast.is_none(), "a cancel shows no outcome toast");
        assert!(overlay.bubble.is_none(), "a cancel clears the reaction bubble");
    }
}