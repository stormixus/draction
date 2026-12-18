//! The [`DrakyPlayer`] implementation over LottieFiles' dotlottie-rs (ThorVG).
//!
//! Facts about the runtime that this module is built around (all measured with
//! the v0.1.62 probe, see `docs/design/draky-lottie.md`):
//!
//! - A software target must exist **before** `load_animation_data`: the load
//!   applies the layout transform against the target dimensions, and loading
//!   without a target fails with an opaque `Error::Unknown`.
//! - `load_animation_data` ends with an internal `render`, so after a load the
//!   target buffer already holds the start frame and the renderer's "updated"
//!   flag is consumed — a second `render` without a frame change fails.
//! - `set_frame` to the frame the playhead already sits on is an error (the
//!   loader skips updates with a delta <= 0.0009).
//! - Changing the target size marks the scene updated again (`resize`), so a
//!   size change redraws the current frame at the new size.
//! - `ColorSpace::ABGR8888S` renders **straight** (non-premultiplied) alpha as
//!   `0xAABBGGRR` words; `u32::to_le_bytes` of a word is exactly `[R, G, B, A]`.

use std::ffi::CString;

use dotlottie_rs::{ColorSpace, Player};

use super::{DrakyPlayer, LottieError, LottieMarker, MAX_FILE_BYTES};

/// The target size used for the load-time render. The first `render` at the
/// real size resizes and redraws, so this only has to be a valid, tiny size
/// that never collides with a real render size.
const LOAD_TARGET: u32 = 8;

/// Frame deltas at or below this are "the same frame" for ThorVG's loader.
const FRAME_EPSILON: f32 = 0.0009;

/// [`DrakyPlayer`] over dotlottie-rs / ThorVG's CPU renderer.
pub struct DotLottiePlayer {
    player: Player,
    /// ThorVG's software target: `0xAABBGGRR` straight-alpha words. The player
    /// borrows this buffer through a raw pointer, so it is only ever replaced
    /// together with a fresh `set_sw_target` — never while the player holds a
    /// stale pointer and no target reset follows.
    target: Vec<u32>,
    /// The reused straight-alpha RGBA output (`width * height * 4` bytes).
    output: Vec<u8>,
    /// The current target size.
    size: (u32, u32),
    /// Frames per second, cached at load.
    frame_rate: f32,
    /// Total frames, cached at load.
    total_frames: f32,
    /// Duration in seconds, cached at load.
    duration_s: f32,
    markers: Vec<LottieMarker>,
    loaded: bool,
    /// Whether `output` holds a converted frame for the current size/frame.
    output_valid: bool,
}

impl DotLottiePlayer {
    /// An empty player; call [`DrakyPlayer::load`] before rendering.
    pub fn new() -> Self {
        Self {
            player: Player::new(),
            target: vec![0u32; (LOAD_TARGET * LOAD_TARGET) as usize],
            output: Vec::new(),
            size: (LOAD_TARGET, LOAD_TARGET),
            frame_rate: 0.0,
            total_frames: 0.0,
            duration_s: 0.0,
            markers: Vec::new(),
            loaded: false,
            output_valid: false,
        }
    }

    /// Maps a time in seconds to a clamped frame number.
    fn time_to_frame(&self, time: f32) -> f32 {
        if self.frame_rate <= 0.0 || !time.is_finite() {
            return 0.0;
        }
        (time * self.frame_rate).clamp(0.0, self.total_frames)
    }

    /// Converts the ThorVG words into the reused straight-alpha RGBA buffer.
    fn convert_to_rgba(&mut self) {
        self.output.clear();
        self.output.reserve(self.target.len() * 4);
        // A `0xAABBGGRR` word's little-endian bytes are `[R, G, B, A]`.
        self.output
            .extend(self.target.iter().flat_map(|word| word.to_le_bytes()));
    }

    /// Marks the scene updated without moving the playhead: steps one frame
    /// away and back. Only needed for the degenerate first render at the load
    /// size, where neither the size nor the frame changed but `output` is empty.
    fn nudge(&mut self) -> Result<(), LottieError> {
        if self.total_frames < 1.0 {
            return Ok(());
        }
        let current = self.player.current_frame();
        let away = if current + 1.0 <= self.total_frames {
            current + 1.0
        } else {
            current - 1.0
        };
        if (away - current).abs() < FRAME_EPSILON {
            return Ok(());
        }
        self.player
            .set_frame(away)
            .map_err(|e| LottieError::Runtime(format!("nudge: {e:?}")))?;
        self.player
            .set_frame(current)
            .map_err(|e| LottieError::Runtime(format!("nudge: {e:?}")))?;
        Ok(())
    }
}

impl Default for DotLottiePlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl DrakyPlayer for DotLottiePlayer {
    fn load(&mut self, bytes: &[u8]) -> Result<(), LottieError> {
        if bytes.is_empty() {
            return Err(LottieError::Empty);
        }
        if bytes.len() > MAX_FILE_BYTES {
            return Err(LottieError::TooLarge {
                size: bytes.len(),
                limit: MAX_FILE_BYTES,
            });
        }

        self.markers.clear();
        self.loaded = false;
        self.output_valid = false;
        self.frame_rate = 0.0;
        self.total_frames = 0.0;
        self.duration_s = 0.0;

        // A software target must exist before the load (see the module docs).
        self.target = vec![0u32; (LOAD_TARGET * LOAD_TARGET) as usize];
        self.size = (LOAD_TARGET, LOAD_TARGET);
        self.player = Player::new();
        self.player
            .set_sw_target(
                &mut self.target,
                LOAD_TARGET,
                LOAD_TARGET,
                LOAD_TARGET,
                ColorSpace::ABGR8888S,
            )
            .map_err(|e| LottieError::Runtime(format!("set_sw_target: {e:?}")))?;

        // A `.lottie` archive is a zip; anything else is Lottie JSON. JSON goes
        // through a `CString`, which rejects interior NUL bytes.
        let result = if bytes.starts_with(b"PK") {
            self.player.load_dotlottie_data(bytes)
        } else {
            match CString::new(bytes) {
                Ok(data) => self.player.load_animation_data(&data),
                Err(_) => return Err(LottieError::Invalid),
            }
        };
        if let Err(e) = result {
            return Err(LottieError::Runtime(format!("load: {e:?}")));
        }

        self.total_frames = self.player.total_frames();
        let duration_ms = self.player.duration();
        self.duration_s = duration_ms / 1000.0;
        if duration_ms > 0.0 && self.total_frames > 0.0 {
            self.frame_rate = self.total_frames / self.duration_s;
        }
        self.markers = self
            .player
            .markers()
            .iter()
            .map(|m| LottieMarker {
                name: m.name.to_string_lossy().into_owned(),
                start: m.segment.start,
                end: m.segment.end,
            })
            .collect();
        self.loaded = true;
        Ok(())
    }

    fn markers(&self) -> &[LottieMarker] {
        &self.markers
    }

    fn duration(&self) -> f32 {
        self.duration_s
    }

    fn frame_rate(&self) -> f32 {
        self.frame_rate
    }

    fn render(&mut self, time: f32, width: u32, height: u32) -> Result<&[u8], LottieError> {
        if !self.loaded {
            return Err(LottieError::NotLoaded);
        }
        if width == 0 || height == 0 {
            return Err(LottieError::InvalidSize { width, height });
        }

        let size_changed = (width, height) != self.size;
        if size_changed {
            self.target = vec![0u32; (width as usize) * (height as usize)];
            self.player
                .set_sw_target(
                    &mut self.target,
                    width,
                    width,
                    height,
                    ColorSpace::ABGR8888S,
                )
                .map_err(|e| LottieError::Runtime(format!("set_sw_target: {e:?}")))?;
            self.size = (width, height);
            // `resize` marked the scene updated; the render below redraws.
        }

        let frame = self.time_to_frame(time);
        let current = self.player.current_frame();
        let frame_changed = (current - frame).abs() > FRAME_EPSILON;
        if frame_changed {
            self.player
                .set_frame(frame)
                .map_err(|e| LottieError::Runtime(format!("set_frame({frame}): {e:?}")))?;
        }

        if size_changed || frame_changed || !self.output_valid {
            if !size_changed && !frame_changed {
                self.nudge()?;
            }
            self.player
                .render()
                .map_err(|e| LottieError::Runtime(format!("render: {e:?}")))?;
            self.convert_to_rgba();
            self.output_valid = true;
        }
        Ok(&self.output)
    }
}