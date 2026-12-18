//! The Draky Lottie runtime (step 8-2).
//!
//! [`DrakyPlayer`] is the small trait the overlay draws through: load an
//! animation from bytes, read its markers and duration, and render a frame at
//! a physical pixel size into a straight-alpha RGBA buffer. The trait keeps the
//! rendering runtime exchangeable — [`dotlottie::DotLottiePlayer`] (LottieFiles'
//! dotlottie-rs over ThorVG) is the implementation chosen in
//! `docs/design/draky-lottie.md`; a different runtime only has to implement the
//! same four methods.
//!
//! Alpha contract: iced draws straight (non-premultiplied) alpha RGBA, so
//! `render` returns straight-alpha bytes. The dotlottie implementation asks
//! ThorVG for its `ABGR8888S` colorspace, which is straight alpha, and converts
//! the renderer's `0xAABBGGRR` words to RGBA bytes (see `dotlottie.rs`).

pub mod anim;
pub mod dotlottie;

/// The shared test animation (used by the unit tests and the flicker check).
pub(crate) mod testdata;

#[cfg(test)]
mod tests;

pub mod widget;

use std::path::Path;

use serde::{Deserialize, Serialize};

/// The built-in placeholder Draky Lottie (step 8-3), embedded so the app works
/// without the asset file on disk.
pub const BUILTIN_LOTTIE: &[u8] = include_bytes!("../../../assets/draky-lottie/draky.json");

/// The override file names in the base dir. A designer can drop either in to
/// test a new animation without compiling; it replaces the built-in one.
pub const OVERRIDE_JSON: &str = "draky.json";
pub const OVERRIDE_LOTTIE: &str = "draky.lottie";

/// The markers a Draky Lottie must carry, or the app falls back to sprites.
pub const REQUIRED_MARKERS: [&str; 8] = [
    "idle",
    "hover",
    "open_mouth",
    "eat",
    "burp_success",
    "fail_shake",
    "sleep",
    "wake",
];

/// Where the Lottie bytes came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LottieSource {
    /// The embedded [`BUILTIN_LOTTIE`].
    Builtin,
    /// `<base_dir>/draky.json`.
    OverrideJson,
    /// `<base_dir>/draky.lottie`.
    OverrideLottie,
}

/// The Draky "Animation style" setting (step 8-3). Stored in the native app's
/// own `ui_state.json`, never in the shared `settings.json`, so old settings
/// files and the Tauri app keep working.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimationStyle {
    /// Smooth: the Lottie player (falls back to sprites when it cannot load).
    #[default]
    Smooth,
    /// Classic: the PNG sprite frames.
    Classic,
}

/// Why a Lottie load was rejected and the app fell back to sprites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LottieRejection {
    /// The bytes did not load (empty, too large, invalid, runtime error).
    Invalid(LottieError),
    /// A required marker is missing.
    MissingMarker(String),
}

impl std::fmt::Display for LottieRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LottieRejection::Invalid(e) => write!(f, "{e}"),
            LottieRejection::MissingMarker(name) => {
                write!(f, "the Lottie is missing the required marker '{name}'")
            }
        }
    }
}

/// Resolve the Lottie bytes: an override file in `base_dir` wins over the
/// built-in one. `draky.json` is checked before `draky.lottie`.
pub fn resolve_lottie_bytes(base_dir: &Path) -> (Vec<u8>, LottieSource) {
    let json = base_dir.join(OVERRIDE_JSON);
    if json.is_file() && let Ok(bytes) = std::fs::read(&json) {
        return (bytes, LottieSource::OverrideJson);
    }
    let lottie = base_dir.join(OVERRIDE_LOTTIE);
    if lottie.is_file() && let Ok(bytes) = std::fs::read(&lottie) {
        return (bytes, LottieSource::OverrideLottie);
    }
    (BUILTIN_LOTTIE.to_vec(), LottieSource::Builtin)
}

/// Load `bytes` into `player` and check the required markers. Returns the
/// rejection reason when the Lottie cannot be used.
pub fn load_and_validate(
    player: &mut dotlottie::DotLottiePlayer,
    bytes: &[u8],
) -> Result<(), LottieRejection> {
    player.load(bytes).map_err(LottieRejection::Invalid)?;
    let present: Vec<&str> = player.markers().iter().map(|m| m.name.as_str()).collect();
    for required in REQUIRED_MARKERS {
        if !present.contains(&required) {
            return Err(LottieRejection::MissingMarker(required.to_string()));
        }
    }
    Ok(())
}

/// The largest Lottie file the player accepts, in bytes.
///
/// A Lottie animation is a small JSON (or zip) document; anything past this is
/// not an animation and is rejected before ThorVG parses it, so a huge file
/// fails fast instead of stalling the UI thread.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Why a Lottie load or render failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LottieError {
    /// The bytes are empty.
    Empty,
    /// The bytes are larger than [`MAX_FILE_BYTES`].
    TooLarge { size: usize, limit: usize },
    /// The bytes are not a valid Lottie animation (or contain a NUL byte).
    Invalid,
    /// `render` was called before a successful `load`.
    NotLoaded,
    /// `render` was asked for a zero width or height.
    InvalidSize { width: u32, height: u32 },
    /// The runtime failed to load or render (message from the runtime).
    Runtime(String),
}

impl std::fmt::Display for LottieError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LottieError::Empty => write!(f, "the Lottie file is empty"),
            LottieError::TooLarge { size, limit } => {
                write!(f, "the Lottie file is {size} bytes, over the {limit} byte limit")
            }
            LottieError::Invalid => write!(f, "the file is not a valid Lottie animation"),
            LottieError::NotLoaded => write!(f, "no Lottie animation is loaded"),
            LottieError::InvalidSize { width, height } => {
                write!(f, "invalid render size {width}x{height}")
            }
            LottieError::Runtime(message) => write!(f, "Lottie runtime error: {message}"),
        }
    }
}

impl std::error::Error for LottieError {}

/// A named marker of a Lottie animation. `start` and `end` are frame numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct LottieMarker {
    /// The marker's name (the Lottie `cm` field).
    pub name: String,
    /// The first frame of the marker's segment.
    pub start: f32,
    /// The last frame of the marker's segment.
    pub end: f32,
}

/// A Lottie animation player that renders frames to an RGBA buffer.
///
/// Implementations must never panic or hang on broken input: `load` returns
/// [`LottieError::Invalid`] / [`LottieError::Empty`] / [`LottieError::TooLarge`]
/// instead, and `render` returns [`LottieError::Runtime`] on a runtime failure.
pub trait DrakyPlayer {
    /// Loads the animation from `bytes` (Lottie JSON or a `.lottie` archive),
    /// replacing whatever was loaded before.
    fn load(&mut self, bytes: &[u8]) -> Result<(), LottieError>;

    /// The animation's markers, in file order. Empty until a load succeeds.
    // Part of the player API the overlay's marker-driven animation (step 8-3)
    // will call; the unit tests exercise it. Not wired into the binary yet, so
    // it reads as dead until then (the 4-2 engine-state precedent).
    #[allow(dead_code)]
    fn markers(&self) -> &[LottieMarker];

    /// The animation's duration in seconds; `0.0` when nothing is loaded.
    fn duration(&self) -> f32;

    /// The animation's frame rate (frames per second); `0.0` when nothing is
    /// loaded. Marker frames are converted to seconds with this rate.
    fn frame_rate(&self) -> f32;

    /// Renders the frame at `time` seconds into a `width` x `height` buffer of
    /// straight-alpha RGBA bytes (`width * height * 4` bytes, row-major, RGBA
    /// order). The buffer is reused between calls: the returned slice is valid
    /// only until the next `render`.
    fn render(&mut self, time: f32, width: u32, height: u32) -> Result<&[u8], LottieError>;
}