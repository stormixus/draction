//! Snapshot mode — `DRACTION_SNAPSHOT_DIR` set turns the app into a
//! screenshot tool: every pane in the required theme and locale is rendered,
//! saved as `<dir>/<pane>-<theme>-<lang>.png`, then the Draky contact sheet
//! (`overlay-poses.png`) and one real screenshot of the overlay window
//! (`overlay-window.png`) are saved, and the process exits with code 0.
//!
//! The theme and locale overrides live in memory only; the settings on disk
//! are never touched, so a snapshot run cannot change the user's preferences.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::window::Screenshot;

use crate::app::{App, Message};
use crate::overlay::poses;
use crate::overlay::view;
use crate::widgets::nav_item::Pane;

/// How long the app waits after a state change before capturing, so the new
/// pane has actually been rendered. Snapshot mode is a diagnostic tool; a
/// fixed settle time is honest enough for it.
pub const RENDER_SETTLE: Duration = Duration::from_millis(500);

/// How long the contact-sheet window gets before its capture: the sheet draws
/// ~30 sprite frames, and iced loads image handles asynchronously (a worker
/// thread decodes and uploads them), so the window needs the extra time — and
/// the redraw tick — for every frame to land before the screenshot.
pub const POSES_SETTLE: Duration = Duration::from_millis(2500);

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

/// The contact sheet's file name.
pub const POSES_FILE: &str = "overlay-poses.png";
/// The overlay window screenshot's file name.
pub const WINDOW_FILE: &str = "overlay-window.png";

/// The GIF stage: frames per second and seconds per state, per the task
/// (2.5 s per state at 30 fps).
pub const ANIM_FPS: u32 = 30;
pub const ANIM_SECONDS: f32 = 2.5;
/// The GIF window's size in logical pixels.
pub const ANIM_SIZE: f32 = 300.0;
/// How long the GIF window gets after a pose is set before its capture: the
/// snapshot tick redraws at 30 fps, so one tick plus a margin.
pub const ANIM_SETTLE: Duration = Duration::from_millis(60);
/// The mid-grey background the GIF frames are reviewed on.
pub const ANIM_BACKGROUND: iced::Color = iced::Color::from_rgb(0.5, 0.5, 0.5);

/// The frames per GIF state: [`ANIM_SECONDS`] at [`ANIM_FPS`].
pub const ANIM_FRAMES: usize = (ANIM_SECONDS * ANIM_FPS as f32) as usize;

/// Which snapshot stage is running.
#[derive(Debug, Clone)]
pub enum Stage {
    /// The pane shots; the index into [`SHOTS`] of the next shot.
    Panes { index: usize },
    /// The contact-sheet window is open; capture it next.
    Sheet,
    /// The overlay window is open; capture it next.
    Overlay,
    /// The GIF window is open; capture the next animation frame next.
    Anim,
}

/// Snapshot mode state: the output directory, the stage and the sheet window.
pub struct Run {
    /// Where the PNGs go.
    pub dir: PathBuf,
    /// The current stage.
    pub stage: Stage,
    /// The contact-sheet window, once opened.
    pub sheet_window: Option<iced::window::Id>,
    /// The GIF window, once opened.
    pub anim_window: Option<iced::window::Id>,
    /// The pose the GIF window currently draws.
    pub anim_pose: Option<crate::overlay::anim::Pose>,
    /// The GIF state being recorded, and the frame within it.
    pub anim_state: usize,
    pub anim_frame: usize,
    /// The RGBA frames collected for the current GIF state.
    pub anim_frames: Vec<u8>,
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

/// Which stage a capture belongs to, copied out of the run so the borrow of
/// `state.snapshot` ends before the state is mutated.
enum Captured {
    /// A pane shot; the index into [`SHOTS`].
    Pane(usize),
    /// The contact sheet.
    Sheet,
    /// The overlay window.
    Overlay,
    /// One GIF frame.
    Anim,
}

/// Snapshot mode: start the capture sequence with the first shot.
pub fn start(state: &mut App, dir: PathBuf) -> iced::Task<Message> {
    state.snapshot = Some(Run {
        dir,
        stage: Stage::Panes { index: 0 },
        sheet_window: None,
        anim_window: None,
        anim_pose: None,
        anim_state: 0,
        anim_frame: 0,
        anim_frames: Vec::new(),
    });
    apply(state, &SHOTS[0]);
    settle()
}

/// Snapshot mode: capture the window the current stage targets.
pub fn capture(state: &App) -> iced::Task<Message> {
    let Some(window_id) = target(state) else {
        tracing::error!("snapshot capture without a window id");
        return iced::Task::none();
    };
    tracing::debug!(?window_id, "snapshot capture requested");
    iced::window::screenshot(window_id).map(Message::SnapshotShot)
}

/// Snapshot mode: a screenshot arrived; save it and continue to the next
/// stage.
pub fn shot(state: &mut App, screenshot: &Screenshot) -> iced::Task<Message> {
    let Some(run) = state.snapshot.as_ref() else {
        return iced::Task::none();
    };
    let dir = run.dir.clone();
    let captured = match &run.stage {
        Stage::Panes { index } => Captured::Pane(*index),
        Stage::Sheet => Captured::Sheet,
        Stage::Overlay => Captured::Overlay,
        Stage::Anim => Captured::Anim,
    };

    match captured {
        Captured::Pane(index) => {
            let name = file_name(&SHOTS[index]);
            save_shot(&dir, screenshot, &name);

            let next = index + 1;
            if next < SHOTS.len() {
                if let Some(run) = state.snapshot.as_mut() {
                    run.stage = Stage::Panes { index: next };
                }
                apply(state, &SHOTS[next]);
                return settle();
            }
            // Every pane is saved: render the contact sheet next.
            if let Some(run) = state.snapshot.as_mut() {
                run.stage = Stage::Sheet;
            }
            open_sheet(state)
        }
        Captured::Sheet => {
            save_shot(&dir, screenshot, POSES_FILE);
            if let Some(run) = state.snapshot.as_mut() {
                run.stage = Stage::Overlay;
            }
            // The overlay greets with a wave when it opens; the capture
            // follows once it has rendered.
            crate::app_update::open_overlay(state)
        }
        Captured::Overlay => {
            save_shot(&dir, screenshot, WINDOW_FILE);
            // The GIF stage records every state on a dedicated window.
            if let Some(run) = state.snapshot.as_mut() {
                run.stage = Stage::Anim;
                run.anim_pose = Some(poses::pose_at(poses::STATES[0], 0.0));
            }
            open_anim(state)
        }
        Captured::Anim => {
            let Some(run) = state.snapshot.as_mut() else {
                return iced::Task::none();
            };
            tracing::debug!(
                state = run.anim_state,
                frame = run.anim_frame,
                "anim frame captured"
            );
            run.anim_frames.extend_from_slice(&resize_frame(screenshot));
            run.anim_frame += 1;
            if run.anim_frame < ANIM_FRAMES {
                let t = run.anim_frame as f32 / ANIM_FPS as f32;
                run.anim_pose = Some(poses::pose_at(poses::STATES[run.anim_state], t));
                return settle_with(ANIM_SETTLE);
            }
            // The state's frames are complete: encode its GIF.
            let name = format!("overlay-anim-{}.gif", poses::label(poses::STATES[run.anim_state]));
            let frames = std::mem::take(&mut run.anim_frames);
            if let Err(error) = encode_gif(&run.dir, &name, &frames) {
                tracing::error!(%error, %name, "snapshot gif encode failed");
                std::process::exit(1);
            }
            tracing::info!(%name, "snapshot saved");
            run.anim_state += 1;
            run.anim_frame = 0;
            if run.anim_state >= poses::STATES.len() {
                tracing::info!("snapshot mode complete");
                std::process::exit(0);
            }
            run.anim_pose = Some(poses::pose_at(poses::STATES[run.anim_state], 0.0));
            settle_with(ANIM_SETTLE)
        }
    }
}

/// Snapshot mode: the contact-sheet window finished opening.
pub fn sheet_opened() -> iced::Task<Message> {
    settle_with(POSES_SETTLE)
}

/// Snapshot mode: the GIF window finished opening; capture its first frame.
pub fn anim_opened() -> iced::Task<Message> {
    settle_with(ANIM_SETTLE)
}

/// Snapshot mode: wait for the window to render, then capture.
pub fn settle() -> iced::Task<Message> {
    settle_with(RENDER_SETTLE)
}

/// Snapshot mode: wait `duration` for the window to render, then capture.
fn settle_with(duration: Duration) -> iced::Task<Message> {
    iced::Task::perform(
        async move {
            tokio::time::sleep(duration).await;
        },
        |_| Message::SnapshotCapture,
    )
}

/// Save `screenshot` as `name`, exiting on a write failure.
fn save_shot(dir: &Path, screenshot: &Screenshot, name: &str) {
    if let Err(error) = save(dir, screenshot, name) {
        tracing::error!(%error, %name, "snapshot save failed");
        std::process::exit(1);
    }
    tracing::info!(%name, "snapshot saved");
}

/// The window the current snapshot stage captures.
fn target(state: &App) -> Option<iced::window::Id> {
    let run = state.snapshot.as_ref()?;
    match run.stage {
        Stage::Panes { .. } => state.window_id,
        Stage::Sheet => run.sheet_window,
        Stage::Overlay => state.overlay.window_id,
        Stage::Anim => run.anim_window,
    }
}

/// Open the contact-sheet window, sized to the sheet layout.
fn open_sheet(state: &mut App) -> iced::Task<Message> {
    let (id, opened) = iced::window::open(iced::window::Settings {
        size: crate::snapshot_sheet::window_size(),
        ..iced::window::Settings::default()
    });
    if let Some(run) = state.snapshot.as_mut() {
        run.sheet_window = Some(id);
    }
    opened.map(|_| Message::SnapshotSheetOpened)
}

/// Open the GIF window, sized to one animation frame.
fn open_anim(state: &mut App) -> iced::Task<Message> {
    let (id, opened) = iced::window::open(iced::window::Settings {
        size: iced::Size::new(ANIM_SIZE, ANIM_SIZE),
        ..iced::window::Settings::default()
    });
    if let Some(run) = state.snapshot.as_mut() {
        run.anim_window = Some(id);
    }
    opened.map(|_| Message::SnapshotAnimOpened)
}

/// The GIF window's content: the overlay's own layers for the current pose on
/// a mid-grey background, so the motion can be reviewed frame by frame.
pub fn anim_view(state: &App) -> iced::Element<'static, Message> {
    let Some(run) = state.snapshot.as_ref() else {
        return iced::widget::Space::new()
            .width(ANIM_SIZE)
            .height(ANIM_SIZE)
            .into();
    };
    let Some(pose) = run.anim_pose.as_ref() else {
        return iced::widget::Space::new()
            .width(ANIM_SIZE)
            .height(ANIM_SIZE)
            .into();
    };
    let anim_state = poses::STATES[run.anim_state.min(poses::STATES.len() - 1)];
    let tokens = state.tokens();
    let glow = (pose.glow >= 0.01).then_some(match anim_state {
        poses::State::Fail | poses::State::TooBig => tokens.palette.danger,
        _ => tokens.accent,
    });
    let t = run.anim_frame as f32 / ANIM_FPS as f32;
    let sleep_phase =
        (anim_state == poses::State::Sleep).then_some((t % 2.4) / 2.4);

    iced::widget::container(view::anim_cell(pose, glow, sleep_phase, ANIM_SIZE))
        .width(ANIM_SIZE)
        .height(ANIM_SIZE)
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Background::Color(ANIM_BACKGROUND)),
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// The GIF window's capture at the display scale, resized to the GIF's
/// [`ANIM_SIZE`] box so the frames are 300x300 regardless of the scale factor.
fn resize_frame(screenshot: &Screenshot) -> Vec<u8> {
    use image::imageops::FilterType;
    let image = match image::RgbaImage::from_raw(
        screenshot.size.width,
        screenshot.size.height,
        screenshot.rgba.to_vec(),
    ) {
        Some(image) => image,
        None => return screenshot.rgba.to_vec(),
    };
    let resized = image::imageops::resize(
        &image,
        ANIM_SIZE as u32,
        ANIM_SIZE as u32,
        FilterType::Triangle,
    );
    resized.into_raw()
}

/// Encode the collected RGBA frames as a looping GIF at [`ANIM_FPS`].
fn encode_gif(dir: &Path, name: &str, frames: &[u8]) -> Result<(), String> {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame};

    let file = std::fs::File::create(dir.join(name)).map_err(|e| e.to_string())?;
    let mut encoder = GifEncoder::new(file);
    encoder
        .set_repeat(Repeat::Infinite)
        .map_err(|e| e.to_string())?;
    let delay = Delay::from_numer_denom_ms(1000 / ANIM_FPS, 1);
    let stride = (ANIM_SIZE as u32 * ANIM_SIZE as u32 * 4) as usize;
    for chunk in frames.chunks(stride) {
        let image = image::RgbaImage::from_raw(ANIM_SIZE as u32, ANIM_SIZE as u32, chunk.to_vec())
            .ok_or_else(|| "a GIF frame has the wrong size".to_string())?;
        encoder
            .encode_frame(Frame::from_parts(image, 0, 0, delay))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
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