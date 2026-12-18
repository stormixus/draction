//! The snapshot shot list and the scene staging: which pane/theme/locale
//! combinations a run captures, and the in-memory state each shot stages.

use std::sync::Arc;
use std::time::Duration;

use draction_app_core::{ConfirmationKind, PendingConfirmation};

use crate::app::{App, ConfirmAction, Message, ToastAction, ToastTone};
use crate::widgets::nav_item::Pane;

/// What a shot stages beyond the pane/theme/locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    /// Just the pane.
    Plain,
    /// Open the run detail modal for this run id.
    RunDetail(&'static str),
    /// Show the undo toast.
    UndoToast,
    /// Show the erase confirmation dialog.
    ConfirmErase,
    /// Show the confirm-before-run modal for a batch ingest (step 7-2).
    ConfirmBatch,
    /// Show the confirm-before-run modal for a system-folder run (step 7-2).
    ConfirmSystem,
}

/// One screenshot: the pane to show, the theme/locale to force, the file-name
/// slug and the scene to stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shot {
    /// The pane to render.
    pub pane: Pane,
    /// The forced `settings.theme`: `"dark"` or `"light"`.
    pub theme: &'static str,
    /// The forced `settings.language`: `"ko"` or `"en"`.
    pub lang: &'static str,
    /// The file-name slug: `<slug>-<theme>-<lang>.png`.
    pub slug: &'static str,
    /// The extra state the shot stages.
    pub scene: Scene,
}

/// The full shot list: every settings pane in dark+ko, plus runs, rules and
/// general in light+en.
pub const SHOTS: [Shot; 11] = [
    Shot { pane: Pane::General, theme: "dark", lang: "ko", slug: "general", scene: Scene::Plain },
    Shot { pane: Pane::Inbox, theme: "dark", lang: "ko", slug: "inbox", scene: Scene::Plain },
    Shot { pane: Pane::RulesBehavior, theme: "dark", lang: "ko", slug: "rules_behavior", scene: Scene::Plain },
    Shot { pane: Pane::Draky, theme: "dark", lang: "ko", slug: "draky", scene: Scene::Plain },
    Shot { pane: Pane::Connections, theme: "dark", lang: "ko", slug: "connections", scene: Scene::Plain },
    Shot { pane: Pane::Safety, theme: "dark", lang: "ko", slug: "safety", scene: Scene::Plain },
    Shot { pane: Pane::Advanced, theme: "dark", lang: "ko", slug: "advanced", scene: Scene::Plain },
    Shot { pane: Pane::About, theme: "dark", lang: "ko", slug: "about", scene: Scene::Plain },
    Shot { pane: Pane::Runs, theme: "light", lang: "en", slug: "runs", scene: Scene::Plain },
    Shot { pane: Pane::Rules, theme: "light", lang: "en", slug: "rules", scene: Scene::Plain },
    Shot { pane: Pane::General, theme: "light", lang: "en", slug: "general", scene: Scene::Plain },
];

/// The extra shots, run only when the database was seeded (both
/// `DRACTION_SNAPSHOT_DIR` and `DRACTION_BASE_DIR` set): the runs list with the
/// seeded data, the failed run's detail, the undo toast, the erase dialog, the
/// two confirm-before-run modals and the safety-blocked run's detail.
pub const EXTRA_SHOTS: [Shot; 7] = [
    Shot { pane: Pane::Runs, theme: "dark", lang: "ko", slug: "runs", scene: Scene::Plain },
    Shot { pane: Pane::Runs, theme: "dark", lang: "ko", slug: "run-detail", scene: Scene::RunDetail(crate::snapshot_seed::FAILED_RUN_ID) },
    Shot { pane: Pane::Runs, theme: "dark", lang: "ko", slug: "toast-undo", scene: Scene::UndoToast },
    Shot { pane: Pane::Advanced, theme: "dark", lang: "ko", slug: "confirm-erase", scene: Scene::ConfirmErase },
    Shot { pane: Pane::Runs, theme: "dark", lang: "ko", slug: "confirm-batch", scene: Scene::ConfirmBatch },
    Shot { pane: Pane::Runs, theme: "dark", lang: "ko", slug: "confirm-system", scene: Scene::ConfirmSystem },
    Shot { pane: Pane::Runs, theme: "dark", lang: "ko", slug: "run-blocked", scene: Scene::RunDetail(crate::snapshot_seed::BLOCKED_RUN_ID) },
];

/// The file name `<slug>-<theme>-<lang>.png`.
pub fn file_name(shot: &Shot) -> String {
    format!("{}-{}-{}.png", shot.slug, shot.theme, shot.lang)
}

/// Apply a shot's pane, theme and locale to the app — in memory only, so no
/// settings save is triggered and the disk keeps the user's preferences — then
/// stage the shot's scene. The staged state (open run, confirm dialog, toasts)
/// is reset first so one shot's modal never leaks into the next.
pub fn apply(app: &mut App, shot: &Shot) {
    app.pane = shot.pane;
    if let Some(settings) = app.settings.as_mut() {
        settings.theme = shot.theme.to_string();
        settings.language = shot.lang.to_string();
    }
    app.refresh_tokens();

    app.selected_run = None;
    app.confirm = None;
    app.toasts.clear();
    app.pending_confirmations.clear();
    match shot.scene {
        Scene::Plain => {}
        Scene::RunDetail(id) => app.selected_run = Some(id.to_string()),
        Scene::UndoToast => {
            // The undo toast the ingest success shows: a count plus the Undo
            // action. The event id is only needed for the action to work.
            app.undo_event_id = Some("evt_seed_0".to_string());
            let action = ToastAction {
                label: crate::i18n::tr(app.locale(), "Undo"),
                message: Arc::new(Message::Undo),
            };
            app.push_toast(
                crate::i18n::files_added_to_inbox(app.locale(), 1),
                None,
                ToastTone::Success,
                Duration::from_secs(30),
                Some(action),
            );
        }
        Scene::ConfirmErase => app.confirm = Some(ConfirmAction::EraseRuntime),
        Scene::ConfirmBatch => app.pending_confirmations.push(PendingConfirmation {
            id: "confirm_seed_batch".to_string(),
            kind: ConfirmationKind::BatchIngest,
            rule_name: None,
            paths: Vec::new(),
            file_count: Some(101),
        }),
        Scene::ConfirmSystem => app.pending_confirmations.push(PendingConfirmation {
            id: "confirm_seed_system".to_string(),
            kind: ConfirmationKind::SystemFolders,
            rule_name: Some("TXT -> Work".to_string()),
            paths: vec!["/usr/local/bin".to_string()],
            file_count: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list covers exactly the required combinations: the eight settings
    /// panes in dark+ko, plus runs, rules and general in light+en.
    #[test]
    fn the_shot_list_covers_the_required_combinations() {
        let dark_ko: Vec<&Shot> = SHOTS
            .iter()
            .filter(|shot| shot.theme == "dark" && shot.lang == "ko")
            .collect();
        assert_eq!(dark_ko.len(), 8);
        for pane in Pane::SETTINGS {
            assert!(
                dark_ko.iter().any(|shot| shot.pane == pane),
                "{pane:?} is missing in dark+ko"
            );
        }

        let light_en: Vec<&Shot> = SHOTS
            .iter()
            .filter(|shot| shot.theme == "light" && shot.lang == "en")
            .collect();
        assert_eq!(light_en.len(), 3);
        for pane in [Pane::Runs, Pane::Rules, Pane::General] {
            assert!(
                light_en.iter().any(|shot| shot.pane == pane),
                "{pane:?} is missing in light+en"
            );
        }
    }

    #[test]
    fn file_names_follow_the_slug_theme_lang_pattern() {
        let shot = Shot {
            pane: Pane::RulesBehavior,
            theme: "dark",
            lang: "ko",
            slug: "rules_behavior",
            scene: Scene::Plain,
        };
        assert_eq!(file_name(&shot), "rules_behavior-dark-ko.png");
    }

    /// The seeded extras cover the views the task names, each with a distinct
    /// file name.
    #[test]
    fn the_extra_shots_have_distinct_file_names() {
        let names: Vec<String> = EXTRA_SHOTS.iter().map(file_name).collect();
        assert_eq!(
            names,
            vec![
                "runs-dark-ko.png",
                "run-detail-dark-ko.png",
                "toast-undo-dark-ko.png",
                "confirm-erase-dark-ko.png",
                "confirm-batch-dark-ko.png",
                "confirm-system-dark-ko.png",
                "run-blocked-dark-ko.png",
            ]
        );
    }
}