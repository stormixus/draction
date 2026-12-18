//! The 64 Draky sprite frames, embedded at compile time.
//!
//! The frames are the cleaned 384x384 PNGs built by
//! `scripts/build_native_sprites.py` from the desktop sprite sheet; the table
//! is row-major, so `frame(row, col)` picks row `row`, column `col` of the
//! 8x8 sheet. The overlay view (step 4-2) is the only consumer; until it
//! exists the module is compiled for tests only (see `main.rs`).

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