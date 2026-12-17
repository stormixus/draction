//! Snapshot mode — `DRACTION_SNAPSHOT_DIR` set turns the app into a
//! screenshot tool: every pane in the required theme and locale is rendered,
//! saved as `<dir>/<pane>-<theme>-<lang>.png`, and the process exits with
//! code 0.
//!
//! The theme and locale overrides live in memory only; the settings on disk
//! are never touched, so a snapshot run cannot change the user's preferences.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::window::Screenshot;

use crate::app::App;
use crate::widgets::nav_item::Pane;

/// How long the app waits after a state change before capturing, so the new
/// pane has actually been rendered. Snapshot mode is a diagnostic tool; a
/// fixed settle time is honest enough for it.
pub const RENDER_SETTLE: Duration = Duration::from_millis(500);

/// One screenshot: the pane to show and the theme/locale to force.
pub struct Shot {
    /// The pane to render.
    pub pane: Pane,
    /// The forced `settings.theme`: `"dark"` or `"light"`.
    pub theme: &'static str,
    /// The forced `settings.language`: `"ko"` or `"en"`.
    pub lang: &'static str,
}

/// The full shot list: every settings pane in dark+ko, plus runs, rules and
/// general in light+en.
pub const SHOTS: [Shot; 11] = [
    Shot { pane: Pane::General, theme: "dark", lang: "ko" },
    Shot { pane: Pane::Inbox, theme: "dark", lang: "ko" },
    Shot { pane: Pane::RulesBehavior, theme: "dark", lang: "ko" },
    Shot { pane: Pane::Draky, theme: "dark", lang: "ko" },
    Shot { pane: Pane::Connections, theme: "dark", lang: "ko" },
    Shot { pane: Pane::Safety, theme: "dark", lang: "ko" },
    Shot { pane: Pane::Advanced, theme: "dark", lang: "ko" },
    Shot { pane: Pane::About, theme: "dark", lang: "ko" },
    Shot { pane: Pane::Runs, theme: "light", lang: "en" },
    Shot { pane: Pane::Rules, theme: "light", lang: "en" },
    Shot { pane: Pane::General, theme: "light", lang: "en" },
];

/// Snapshot mode state: the output directory and the next shot to take.
pub struct Run {
    /// Where the PNGs go.
    pub dir: PathBuf,
    /// Index into [`SHOTS`] of the next shot.
    pub index: usize,
}

/// The snapshot directory from `DRACTION_SNAPSHOT_DIR`, if set and non-empty.
pub fn dir_from_env() -> Option<PathBuf> {
    std::env::var("DRACTION_SNAPSHOT_DIR")
        .ok()
        .filter(|dir| !dir.trim().is_empty())
        .map(PathBuf::from)
}

/// The file name `<pane>-<theme>-<lang>.png`.
pub fn file_name(shot: &Shot) -> String {
    format!("{}-{}-{}.png", pane_slug(shot.pane), shot.theme, shot.lang)
}

/// The pane slug used in file names.
fn pane_slug(pane: Pane) -> &'static str {
    match pane {
        Pane::Runs => "runs",
        Pane::Rules => "rules",
        Pane::General => "general",
        Pane::Inbox => "inbox",
        Pane::RulesBehavior => "rules_behavior",
        Pane::Draky => "draky",
        Pane::Connections => "connections",
        Pane::Safety => "safety",
        Pane::Advanced => "advanced",
        Pane::About => "about",
    }
}

/// Apply a shot's pane, theme and locale to the app — in memory only, so no
/// settings save is triggered and the disk keeps the user's preferences.
pub fn apply(app: &mut App, shot: &Shot) {
    app.pane = shot.pane;
    if let Some(settings) = app.settings.as_mut() {
        settings.theme = shot.theme.to_string();
        settings.language = shot.lang.to_string();
    }
    app.refresh_tokens();
}

/// Encode `screenshot` as a PNG and write it to `dir/name`.
pub fn save(dir: &Path, screenshot: &Screenshot, name: &str) -> Result<(), String> {
    let file = std::fs::File::create(dir.join(name)).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(
        file,
        screenshot.size.width,
        screenshot.size.height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&screenshot.rgba)
        .map_err(|e| e.to_string())?;
    Ok(())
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
    fn file_names_follow_the_pane_theme_lang_pattern() {
        let shot = Shot {
            pane: Pane::RulesBehavior,
            theme: "dark",
            lang: "ko",
        };
        assert_eq!(file_name(&shot), "rules_behavior-dark-ko.png");
    }

    /// A saved PNG decodes back to the exact pixels it was built from, at the
    /// right size — so a blank or truncated write cannot pass.
    #[test]
    fn save_writes_a_png_that_decodes_back_to_the_same_pixels() {
        let dir = tempfile::tempdir().expect("a temp directory");

        // A 4x3 gradient, so a uniform image cannot pass.
        let mut rgba = Vec::new();
        for y in 0..3u32 {
            for x in 0..4u32 {
                rgba.extend_from_slice(&[(x * 60) as u8, (y * 80) as u8, 128, 255]);
            }
        }
        let screenshot = Screenshot::new(rgba.clone(), iced::Size::new(4, 3), 1.0);
        let name = "test-dark-ko.png";
        save(dir.path(), &screenshot, name).expect("the save succeeds");

        let file = std::fs::File::open(dir.path().join(name)).expect("the file exists");
        let decoder = png::Decoder::new(std::io::BufReader::new(file));
        let mut reader = decoder.read_info().expect("the header decodes");
        let info = reader.info();
        assert_eq!(info.width, 4);
        assert_eq!(info.height, 3);
        assert_eq!(info.color_type, png::ColorType::Rgba);

        // RGBA8: four bytes per pixel. (`Info::raw_bytes` counts the per-row
        // filter byte too, so the pixel size is computed directly.)
        let mut decoded = vec![0u8; (info.width * info.height * 4) as usize];
        reader.next_frame(&mut decoded).expect("the frame decodes");
        assert_eq!(decoded, rgba);
    }
}