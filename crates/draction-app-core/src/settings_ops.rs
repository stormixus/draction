use anyhow::{Context, Result};
use draction_domain::settings::Settings;
use std::path::Path;

use crate::store;
use crate::store::{atomic_write, settings_path, undo_limits_for};
use crate::DractionRuntime;

/// Entries removed by [`DractionRuntime::erase_runtime_data`]; mirrors the
/// list in the Tauri `erase_runtime_data` command.
const ERASED_ENTRIES: [&str; 8] = [
    "settings.json",
    "rules.json",
    "workflows.json",
    "config.json",
    "Inbox",
    "Archive",
    "Work",
    "logs",
];

impl DractionRuntime {
    /// Load persisted settings, falling back to defaults on a corrupt file.
    pub async fn load_settings(&self) -> Result<Settings> {
        match Settings::load(&self.base_dir).await {
            Ok(settings) => Ok(settings),
            Err(e) => {
                tracing::warn!("Settings load failed, using defaults: {e}");
                Ok(Settings::default())
            }
        }
    }

    /// Persist settings atomically and re-apply the undo stack limits.
    pub async fn save_settings(&self, settings: &Settings) -> Result<()> {
        let body = serde_json::to_string_pretty(settings)?;
        atomic_write(&settings_path(&self.base_dir), &body).await?;
        self.apply_undo_limits(settings);
        Ok(())
    }

    /// Reset one settings section back to its defaults and persist the result.
    ///
    /// Sections mirror the Tauri `reset_settings_section` command:
    /// `"general"`, `"inbox"`, `"draky"`. Anything else is an error.
    pub async fn reset_settings_section(&self, section: &str) -> Result<Settings> {
        let mut settings = Settings::load(&self.base_dir).await?;
        let defaults = Settings::default();

        match section {
            "general" => {
                settings.launch_at_login = defaults.launch_at_login;
                settings.show_draky_on_launch = defaults.show_draky_on_launch;
                settings.run_minimized = defaults.run_minimized;
                settings.theme = defaults.theme;
                settings.accent_color = defaults.accent_color;
                settings.reduce_motion = defaults.reduce_motion;
                settings.language = defaults.language;
                settings.date_format = defaults.date_format;
            }
            "inbox" => {
                settings.inbox_location = defaults.inbox_location;
                settings.conflict_resolution = defaults.conflict_resolution;
                settings.delete_source_after_ingest = defaults.delete_source_after_ingest;
                settings.date_subfolders = defaults.date_subfolders;
                settings.inbox_size_limit_gb = defaults.inbox_size_limit_gb;
                settings.auto_archive_days = defaults.auto_archive_days;
                settings.undo_window_seconds = defaults.undo_window_seconds;
                settings.undo_history_depth = defaults.undo_history_depth;
            }
            "draky" => {
                settings.draky_size = defaults.draky_size;
                settings.draky_personality = defaults.draky_personality;
                settings.draky_always_on_top = defaults.draky_always_on_top;
                settings.draky_overlay_visible = defaults.draky_overlay_visible;
                settings.draky_snap_to_corner = defaults.draky_snap_to_corner;
                settings.draky_burp_on_success = defaults.draky_burp_on_success;
                settings.draky_idle_behaviors = defaults.draky_idle_behaviors;
                settings.draky_file_type_munch = defaults.draky_file_type_munch;
            }
            other => anyhow::bail!("Unknown settings section: {other}"),
        }

        self.save_settings(&settings).await?;
        Ok(settings)
    }

    /// Rotate the API bearer token: generate, persist, and swap the in-memory cell.
    ///
    /// The API server and WebSocket gate read `auth_token_cell`, so the new
    /// token takes effect immediately. `DractionRuntime::auth_token` is a
    /// snapshot taken at bootstrap; use `current_auth_token()` to read the
    /// live value.
    pub async fn rotate_auth_token(&self) -> Result<String> {
        let token = draction_api::auth::generate_token();
        draction_api::auth::save_token(&self.base_dir, &token).await?;

        {
            let mut cell = self
                .auth_token_cell
                .write()
                .map_err(|e| anyhow::anyhow!("auth token lock: {e}"))?;
            *cell = token.clone();
        }

        Ok(token)
    }

    /// The token currently in effect (rotations update this, not the struct field).
    pub fn current_auth_token(&self) -> String {
        self.auth_token_cell
            .read()
            .map(|t| t.clone())
            .unwrap_or_else(|_| self.auth_token.clone())
    }

    /// Delete every recorded event and run.
    pub fn clear_history(&self) -> Result<()> {
        self.db.clear_history()
    }

    /// Erase every Draction artifact under `base_dir`, then reseed defaults.
    ///
    /// Port of the Tauri `erase_runtime_data` command with two additions:
    /// safety checks (see `ensure_erase_safe`) and reseeding of the default
    /// rules, workflows, settings and auth token, so the running app keeps
    /// working without a restart.
    pub async fn erase_runtime_data(&self) -> Result<()> {
        ensure_erase_safe(&self.base_dir)?;

        self.db.clear_history()?;

        for name in ERASED_ENTRIES {
            let path = self.base_dir.join(name);
            if path.is_dir() {
                tokio::fs::remove_dir_all(&path)
                    .await
                    .with_context(|| format!("Remove {}", path.display()))?;
            } else if path.exists() {
                tokio::fs::remove_file(&path)
                    .await
                    .with_context(|| format!("Remove {}", path.display()))?;
            }
        }

        // Reseed what a fresh bootstrap would write.
        store::ensure_rules(&self.base_dir).await?;
        store::ensure_workflows(&self.base_dir).await?;
        Settings::default().save(&self.base_dir).await?;
        draction_api::auth::save_token(&self.base_dir, &self.current_auth_token()).await?;

        tracing::info!(
            base = %self.base_dir.display(),
            "Erased runtime data and reseeded defaults"
        );
        Ok(())
    }

    /// Re-apply the undo stack limits from a settings snapshot.
    ///
    /// `save_settings` calls this on every write; the native app also calls
    /// it when the settings load, so the limits take effect at boot.
    pub fn apply_undo_limits(&self, settings: &Settings) {
        let (depth, ttl) = undo_limits_for(settings);
        if let Ok(mut stack) = self.undo_stack.lock() {
            stack.set_limits(depth, ttl);
        }
    }
}

/// Refuse to erase anything that is not clearly a Draction base dir.
///
/// Guards against a misconfigured `base_dir` pointing at the home directory,
/// the filesystem root, or a directory that never held Draction data.
fn ensure_erase_safe(base_dir: &Path) -> Result<()> {
    let canonical = base_dir
        .canonicalize()
        .with_context(|| format!("Resolve {}", base_dir.display()))?;

    if canonical == Path::new("/") {
        anyhow::bail!("Refusing to erase the filesystem root");
    }
    if let Some(home) = dirs::home_dir()
        && let Ok(home) = home.canonicalize()
        && canonical == home
    {
        anyhow::bail!("Refusing to erase the home directory");
    }
    if !base_dir.join("draction.db").exists() {
        anyhow::bail!(
            "No draction.db under {}; refusing to erase a directory that is not a Draction base",
            base_dir.display()
        );
    }

    Ok(())
}

/// Validate settings against the same limits the HTTP API enforces
/// (`draction-api` `update_settings`). Returns the first violation.
pub fn validate_settings(settings: &Settings) -> Result<()> {
    if settings.undo_window_seconds == 0 {
        anyhow::bail!("undo_window_seconds must be positive");
    }
    if settings.undo_history_depth == 0 || settings.undo_history_depth > 50 {
        anyhow::bail!("undo_history_depth must be between 1 and 50");
    }
    if settings.concurrency == 0 || settings.concurrency > 8 {
        anyhow::bail!("concurrency must be between 1 and 8");
    }
    if settings.inbox_size_limit_gb == 0 || settings.inbox_size_limit_gb > 1024 {
        anyhow::bail!("inbox_size_limit_gb must be between 1 and 1024");
    }
    if settings.max_file_size_mb == 0 {
        anyhow::bail!("max_file_size_mb must be positive");
    }
    if !["system", "light", "dark"].contains(&settings.theme.as_str()) {
        anyhow::bail!("theme must be one of: system, light, dark");
    }
    if !["append_timestamp", "rename", "overwrite", "skip"].contains(&settings.conflict_resolution.as_str()) {
        anyhow::bail!("conflict_resolution is invalid");
    }
    if !["first_match", "first_wins", "all_matches", "all_matching"].contains(&settings.match_policy.as_str()) {
        anyhow::bail!("match_policy is invalid");
    }
    if !["trace", "debug", "info", "warn", "error"].contains(&settings.log_level.as_str()) {
        anyhow::bail!("log_level is invalid");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use draction_db::DractionDb;
    use draction_events::EventBus;
    use draction_inbox::undo::UndoStack;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, RwLock};

    fn settings_with(overrides: impl FnOnce(&mut Settings)) -> Settings {
        let mut settings = Settings::default();
        overrides(&mut settings);
        settings
    }

    #[tokio::test]
    async fn load_settings_returns_defaults_on_a_fresh_base() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();

        let settings = Settings::load(base).await.unwrap();
        assert_eq!(settings.undo_history_depth, 5);
        assert_eq!(settings.undo_window_seconds, 10);
    }

    #[tokio::test]
    async fn save_settings_round_trips_through_atomic_write() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_path_buf();

        let settings = settings_with(|s| {
            s.theme = "light".into();
            s.undo_history_depth = 9;
        });

        atomic_write(&settings_path(&base), &serde_json::to_string_pretty(&settings).unwrap())
            .await
            .unwrap();

        let reloaded = Settings::load(&base).await.unwrap();
        assert_eq!(reloaded.theme, "light");
        assert_eq!(reloaded.undo_history_depth, 9);
    }

    #[test]
    fn undo_window_seconds_is_never_zero() {
        let settings = settings_with(|s| s.undo_window_seconds = 0);
        let (depth, ttl) = undo_limits_for(&settings);
        assert_eq!(depth, 5);
        assert_eq!(ttl, 1, "a zero window would expire every entry instantly");
    }

    /// A runtime without bootstrap: no API server, just the pieces
    /// `erase_runtime_data` touches. The lock file mirrors bootstrap's.
    fn runtime_at(base: PathBuf) -> DractionRuntime {
        let db = Arc::new(DractionDb::open(&base.join("draction.db")).expect("open test db"));
        let lock_file = Arc::new(
            draction_lifecycle::lock::acquire_lock(&base.join(".lock"))
                .expect("acquire the test lock"),
        );
        DractionRuntime {
            base_dir: base,
            api_port: 0,
            db,
            event_bus: Arc::new(EventBus::new(8)),
            undo_stack: Arc::new(Mutex::new(UndoStack::new())),
            auth_token: "test-token".to_string(),
            auth_token_cell: Arc::new(RwLock::new("test-token".to_string())),
            lock_file,
            confirmations: Arc::new(Mutex::new(crate::confirm::ConfirmState::default())),
            // The erase tests never touch the system-folder check.
            home_dir: PathBuf::new(),
        }
    }

    #[test]
    fn erase_safety_refuses_the_home_directory() {
        // Only the check runs here; nothing is deleted, so a broken check
        // fails the test instead of damaging the real home directory.
        let Some(home) = dirs::home_dir() else {
            return;
        };
        let err = ensure_erase_safe(&home).unwrap_err();
        assert!(err.to_string().contains("home directory"), "{err}");
    }

    #[test]
    fn erase_safety_refuses_the_filesystem_root() {
        let err = ensure_erase_safe(Path::new("/")).unwrap_err();
        assert!(err.to_string().contains("filesystem root"), "{err}");
    }

    #[test]
    fn erase_safety_refuses_a_dir_without_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let err = ensure_erase_safe(dir.path()).unwrap_err();
        assert!(err.to_string().contains("draction.db"), "{err}");
    }

    #[tokio::test]
    async fn erase_removes_named_entries_and_reseeds_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_path_buf();

        let runtime = runtime_at(base.clone());
        runtime
            .db
            .insert_event("evt_erase_test", "2026-01-01T00:00:00Z", "{}", "[]")
            .unwrap();

        // Populate every erased entry plus items that must survive. The JSON
        // contents are deliberately non-default so reseeding is observable.
        for name in ERASED_ENTRIES {
            let path = base.join(name);
            match name {
                "settings.json" => std::fs::write(&path, "{\"theme\": \"light\"}").unwrap(),
                "rules.json" | "workflows.json" => std::fs::write(&path, "[]").unwrap(),
                "config.json" => std::fs::write(&path, "{\"token\": \"old-token\"}").unwrap(),
                _ => {
                    std::fs::create_dir(&path).unwrap();
                    std::fs::write(path.join("inner.txt"), "x").unwrap();
                }
            }
        }
        std::fs::write(base.join("keep.txt"), "keep me").unwrap();
        std::fs::create_dir(base.join("Photos")).unwrap();

        runtime.erase_runtime_data().await.unwrap();

        // The erased directories are gone; the JSON files are reseeded below,
        // so the old non-default content being replaced proves they were erased.
        for name in ["Inbox", "Archive", "Work", "logs"] {
            assert!(!base.join(name).exists(), "{name} should have been erased");
        }
        assert!(base.join("keep.txt").exists(), "unlisted files must survive");
        assert!(base.join("Photos").exists(), "unlisted dirs must survive");
        assert!(
            runtime.db.get_event("evt_erase_test").unwrap().is_none(),
            "history must be cleared"
        );

        // Defaults are reseeded so the app keeps working.
        let rules = store::ensure_rules(&base).await.unwrap();
        assert_eq!(rules.len(), 3);
        let workflows = store::ensure_workflows(&base).await.unwrap();
        assert_eq!(workflows.len(), 3);
        let settings = Settings::load(&base).await.unwrap();
        assert_eq!(
            serde_json::to_value(&settings).unwrap(),
            serde_json::to_value(Settings::default()).unwrap()
        );
        let config: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(base.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(config["token"], "test-token");
    }

    #[test]
    fn validation_accepts_defaults_and_boundaries() {
        validate_settings(&Settings::default()).unwrap();

        let settings = settings_with(|s| {
            s.undo_history_depth = 50;
            s.concurrency = 8;
            s.inbox_size_limit_gb = 1024;
            s.undo_window_seconds = 1;
        });
        validate_settings(&settings).unwrap();
    }

    #[test]
    fn validation_rejects_each_limit() {
        type Case = (&'static str, fn(&mut Settings));
        let cases: Vec<Case> = vec![
            ("undo_window_seconds", |s| s.undo_window_seconds = 0),
            ("undo_history_depth", |s| s.undo_history_depth = 0),
            ("undo_history_depth", |s| s.undo_history_depth = 51),
            ("concurrency", |s| s.concurrency = 0),
            ("concurrency", |s| s.concurrency = 9),
            ("inbox_size_limit_gb", |s| s.inbox_size_limit_gb = 0),
            ("inbox_size_limit_gb", |s| s.inbox_size_limit_gb = 1025),
            ("max_file_size_mb", |s| s.max_file_size_mb = 0),
            ("theme", |s| s.theme = "blue".into()),
            ("conflict_resolution", |s| s.conflict_resolution = "explode".into()),
            ("match_policy", |s| s.match_policy = "random".into()),
            ("log_level", |s| s.log_level = "verbose".into()),
        ];
        for (field, mutate) in cases {
            let settings = settings_with(mutate);
            let err = validate_settings(&settings).unwrap_err();
            assert!(err.to_string().contains(field), "{field}: {err}");
        }
    }
}