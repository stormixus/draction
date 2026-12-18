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

pub mod dotlottie;

/// The shared test animation (used by the unit tests and the flicker check).
pub(crate) mod testdata;

#[cfg(test)]
mod tests;

pub mod widget;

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

    /// Renders the frame at `time` seconds into a `width` x `height` buffer of
    /// straight-alpha RGBA bytes (`width * height * 4` bytes, row-major, RGBA
    /// order). The buffer is reused between calls: the returned slice is valid
    /// only until the next `render`.
    fn render(&mut self, time: f32, width: u32, height: u32) -> Result<&[u8], LottieError>;
}