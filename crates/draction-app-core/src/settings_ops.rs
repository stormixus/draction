use anyhow::Result;
use draction_domain::settings::Settings;

use crate::store::{atomic_write, settings_path, undo_limits_for};
use crate::DractionRuntime;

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

    pub(crate) fn apply_undo_limits(&self, settings: &Settings) {
        let (depth, ttl) = undo_limits_for(settings);
        if let Ok(mut stack) = self.undo_stack.lock() {
            stack.set_limits(depth, ttl);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}