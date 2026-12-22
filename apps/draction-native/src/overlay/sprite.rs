//! The 64 Draky sprite frames, embedded at compile time.
//!
//! The frames are the cleaned 512x512 PNGs built by
//! `scripts/build_native_sprites.py` from the desktop sprite sheet; the table
//! is row-major, so `frame(row, col)` picks row `row`, column `col` of the
//! 8x8 sheet.
//!
//! The PNG bytes are decoded once into straight-alpha RGBA and wrapped in
//! [`image::Handle::from_rgba`] handles ([`handles`]). An `Rgba` handle loads
//! synchronously in the renderer (no worker thread, no empty first frame),
//! which is what stops the blink: a `from_bytes` handle is decoded on a worker
//! and nothing is drawn until it is ready, so every pose change drew an empty
//! frame. The decode runs in a background task at boot ([`decode_task`]) so the
//! overlay's first frame never blocks on it.

use std::sync::LazyLock;

use iced::widget::image;

/// Number of frames per sheet edge (the sheet is 8x8).
pub const ROWS: u8 = 8;
pub const COLS: u8 = 8;

static FRAMES: [&[u8]; 64] = [
    include_bytes!("../../assets/draky/r0_c0.png"),
    include_bytes!("../../assets/draky/r0_c1.png"),
    include_bytes!("../../assets/draky/r0_c2.png"),
    include_bytes!("../../assets/draky/r0_c3.png"),
    include_bytes!("../../assets/draky/r0_c4.png"),
    include_bytes!("../../assets/draky/r0_c5.png"),
    include_bytes!("../../assets/draky/r0_c6.png"),
    include_bytes!("../../assets/draky/r0_c7.png"),
    include_bytes!("../../assets/draky/r1_c0.png"),
    include_bytes!("../../assets/draky/r1_c1.png"),
    include_bytes!("../../assets/draky/r1_c2.png"),
    include_bytes!("../../assets/draky/r1_c3.png"),
    include_bytes!("../../assets/draky/r1_c4.png"),
    include_bytes!("../../assets/draky/r1_c5.png"),
    include_bytes!("../../assets/draky/r1_c6.png"),
    include_bytes!("../../assets/draky/r1_c7.png"),
    include_bytes!("../../assets/draky/r2_c0.png"),
    include_bytes!("../../assets/draky/r2_c1.png"),
    include_bytes!("../../assets/draky/r2_c2.png"),
    include_bytes!("../../assets/draky/r2_c3.png"),
    include_bytes!("../../assets/draky/r2_c4.png"),
    include_bytes!("../../assets/draky/r2_c5.png"),
    include_bytes!("../../assets/draky/r2_c6.png"),
    include_bytes!("../../assets/draky/r2_c7.png"),
    include_bytes!("../../assets/draky/r3_c0.png"),
    include_bytes!("../../assets/draky/r3_c1.png"),
    include_bytes!("../../assets/draky/r3_c2.png"),
    include_bytes!("../../assets/draky/r3_c3.png"),
    include_bytes!("../../assets/draky/r3_c4.png"),
    include_bytes!("../../assets/draky/r3_c5.png"),
    include_bytes!("../../assets/draky/r3_c6.png"),
    include_bytes!("../../assets/draky/r3_c7.png"),
    include_bytes!("../../assets/draky/r4_c0.png"),
    include_bytes!("../../assets/draky/r4_c1.png"),
    include_bytes!("../../assets/draky/r4_c2.png"),
    include_bytes!("../../assets/draky/r4_c3.png"),
    include_bytes!("../../assets/draky/r4_c4.png"),
    include_bytes!("../../assets/draky/r4_c5.png"),
    include_bytes!("../../assets/draky/r4_c6.png"),
    include_bytes!("../../assets/draky/r4_c7.png"),
    include_bytes!("../../assets/draky/r5_c0.png"),
    include_bytes!("../../assets/draky/r5_c1.png"),
    include_bytes!("../../assets/draky/r5_c2.png"),
    include_bytes!("../../assets/draky/r5_c3.png"),
    include_bytes!("../../assets/draky/r5_c4.png"),
    include_bytes!("../../assets/draky/r5_c5.png"),
    include_bytes!("../../assets/draky/r5_c6.png"),
    include_bytes!("../../assets/draky/r5_c7.png"),
    include_bytes!("../../assets/draky/r6_c0.png"),
    include_bytes!("../../assets/draky/r6_c1.png"),
    include_bytes!("../../assets/draky/r6_c2.png"),
    include_bytes!("../../assets/draky/r6_c3.png"),
    include_bytes!("../../assets/draky/r6_c4.png"),
    include_bytes!("../../assets/draky/r6_c5.png"),
    include_bytes!("../../assets/draky/r6_c6.png"),
    include_bytes!("../../assets/draky/r6_c7.png"),
    include_bytes!("../../assets/draky/r7_c0.png"),
    include_bytes!("../../assets/draky/r7_c1.png"),
    include_bytes!("../../assets/draky/r7_c2.png"),
    include_bytes!("../../assets/draky/r7_c3.png"),
    include_bytes!("../../assets/draky/r7_c4.png"),
    include_bytes!("../../assets/draky/r7_c5.png"),
    include_bytes!("../../assets/draky/r7_c6.png"),
    include_bytes!("../../assets/draky/r7_c7.png"),
];

/// The PNG bytes of the frame at (`row`, `col`), or `None` off the sheet.
pub fn frame(row: u8, col: u8) -> Option<&'static [u8]> {
    if row < ROWS && col < COLS {
        FRAMES
            .get(usize::from(row) * usize::from(COLS) + usize::from(col))
            .copied()
    } else {
        None
    }
}

/// Decode one embedded PNG frame into straight-alpha RGBA pixels.
///
/// The frames are 8-bit RGBA PNGs; the decoder is told the exact buffer size
/// (width * height * 4) as in `snapshot.rs`.
pub fn decode_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut reader = png::Decoder::new(bytes).read_info().ok()?;
    let info = reader.info();
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let width = info.width;
    let height = info.height;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    reader.next_frame(&mut pixels).ok()?;
    Some((width, height, pixels))
}

/// The 64 `from_rgba` handles, decoded once.
///
/// `from_rgba` loads synchronously in the renderer, so a pose change draws the
/// new frame in the same frame instead of an empty one. The table is built on
/// first use; [`warm`] runs that decode on a background thread at boot so the
/// overlay's first frame does not block on it.
static HANDLES: LazyLock<Vec<image::Handle>> = LazyLock::new(|| {
    (0..64)
        .map(|index| {
            let row = (index / 8) as u8;
            let col = (index % 8) as u8;
            let bytes = frame(row, col).unwrap_or(&[]);
            match decode_rgba(bytes) {
                Some((width, height, pixels)) => image::Handle::from_rgba(width, height, pixels),
                None => image::Handle::from_rgba(1, 1, vec![0, 0, 0, 0]),
            }
        })
        .collect()
});

/// The handle for the sheet frame at (`row`, `col`), clamped to the sheet.
pub fn handle(row: u8, col: u8) -> image::Handle {
    let row = usize::from(row).min(7);
    let col = usize::from(col).min(7);
    HANDLES[row * 8 + col].clone()
}

/// All 64 handles in row-major order.
pub fn handles() -> &'static [image::Handle] {
    &HANDLES
}

/// Force the decode now. Runs the LazyLock initialisation on the calling
/// thread; the boot spawns it on a background thread so the overlay's first
/// frame does not block on the decode.
pub fn warm() {
    // Touching the LazyLock on this thread performs the decode here.
    std::hint::black_box(HANDLES.len());
}

#[cfg(test)]
mod tests {
    use super::{frame, COLS, ROWS};
    use png::Decoder;

    #[test]
    fn all_64_frames_decode() {
        for row in 0..ROWS {
            for col in 0..COLS {
                let bytes = frame(row, col).expect("index inside the sheet");
                let mut reader = Decoder::new(bytes).read_info().expect("valid png header");
                let info = reader.info();
                assert_eq!(
                    (info.width, info.height),
                    (512, 512),
                    "r{row}_c{col} is not 512x512"
                );
                // RGBA8: four bytes per pixel, as in `snapshot.rs`.
                let mut pixels = vec![0u8; (info.width * info.height * 4) as usize];
                reader.next_frame(&mut pixels).expect("png decode");
                assert!(
                    pixels.iter().any(|&byte| byte != 0),
                    "r{row}_c{col} decoded to an empty image"
                );
            }
        }
    }

    #[test]
    fn frame_lookup_rejects_off_sheet_indexes() {
        assert!(frame(ROWS, 0).is_none());
        assert!(frame(0, COLS).is_none());
        assert!(frame(u8::MAX, u8::MAX).is_none());
        assert!(frame(ROWS - 1, COLS - 1).is_some());
    }
}