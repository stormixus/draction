//! Contact-sheet renderer for the built-in Draky Lottie (dev tool, step 9-2).
//!
//! `cargo run -p draction-native --example lottie_sheet -- [out.png] [cell] [marker]`
//! renders four frames per marker through the real runtime (dotlottie-rs /
//! ThorVG) and composites them into one PNG: the left half of every row on a
//! dark background, the right half on a light one. Rows follow the marker
//! order in the file. `cell` sets the cell size in pixels (default 128) and
//! `marker` keeps a single row (e.g. `idle`) for close-up review.
//!
//! Not part of the app: a review aid for the placeholder asset, like the
//! scripts under `scripts/`.

use std::ffi::CString;
use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;

use dotlottie_rs::{ColorSpace, Player};

const FRAMES: usize = 4;
const DARK_BG: [u8; 3] = [40, 40, 48];
const LIGHT_BG: [u8; 3] = [246, 246, 246];
const GRID: [u8; 3] = [128, 128, 128];

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/draky-sheet.png")
        });
    let cell: usize = args
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(128)
        .max(16);
    let only = args.next();

    // `DRACTION_LOTTIE_JSON` reviews a candidate file (e.g. a designer draft)
    // without touching the built-in asset.
    let json = std::env::var_os("DRACTION_LOTTIE_JSON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/draky-lottie/draky.json")
        });
    let bytes = std::fs::read(&json).expect("read the Lottie JSON");

    // The runtime needs a software target before the load (see
    // `overlay/lottie/dotlottie.rs` for the full contract).
    let mut target = vec![0u32; cell * cell];
    let mut player = Player::new();
    player
        .set_sw_target(
            &mut target,
            cell as u32,
            cell as u32,
            cell as u32,
            ColorSpace::ABGR8888S,
        )
        .expect("set_sw_target");
    let data = CString::new(bytes).expect("the Lottie JSON has no NUL byte");
    player.load_animation_data(&data).expect("load the Lottie");

    let markers: Vec<(String, f32, f32)> = player
        .markers()
        .iter()
        .map(|m| {
            (
                m.name.to_string_lossy().into_owned(),
                m.segment.start,
                m.segment.end,
            )
        })
        .filter(|(name, _, _)| only.as_deref().is_none_or(|o| o == name))
        .collect();
    assert!(!markers.is_empty(), "no marker matched the filter");

    let cols = FRAMES * 2;
    let rows = markers.len();
    let w = cell * cols;
    let h = cell * rows;
    let mut sheet = vec![0u8; w * h * 4];

    for (row, (name, start, end)) in markers.iter().enumerate() {
        for col in 0..cols {
            let i = col % FRAMES;
            let frame = start + (i as f32 + 0.5) * (end - start) / FRAMES as f32;
            player.set_frame(frame).expect("set_frame");
            player.render().expect("render");
            let bg = if col < FRAMES { DARK_BG } else { LIGHT_BG };
            for y in 0..cell {
                for x in 0..cell {
                    // A `0xAABBGGRR` word's little-endian bytes are RGBA.
                    let word = target[(y * cell + x) as usize];
                    let (r, g, b, a) = (
                        word & 0xff,
                        (word >> 8) & 0xff,
                        (word >> 16) & 0xff,
                        (word >> 24) & 0xff,
                    );
                    let af = a as f32 / 255.0;
                    let idx = ((row * cell + y) * w + col * cell + x) * 4;
                    sheet[idx] = (r as f32 * af + bg[0] as f32 * (1.0 - af)) as u8;
                    sheet[idx + 1] = (g as f32 * af + bg[1] as f32 * (1.0 - af)) as u8;
                    sheet[idx + 2] = (b as f32 * af + bg[2] as f32 * (1.0 - af)) as u8;
                    sheet[idx + 3] = 255;
                }
            }
        }
        println!("row {row}: {name}");
    }

    // Grid lines so the cells stay readable on both backgrounds.
    for col in 1..cols {
        for y in 0..h {
            put(&mut sheet, w, col * cell, y, GRID);
        }
    }
    for row in 1..rows {
        for x in 0..w {
            put(&mut sheet, w, x, row * cell, GRID);
        }
    }
    let file = File::create(&out).expect("create the output PNG");
    let mut encoder = png::Encoder::new(BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    writer.write_image_data(&sheet).expect("png data");
    println!("wrote {} ({}x{}, {rows} rows x {cols} cols, cell {cell})", out.display(), w, h);
}

fn put(sheet: &mut [u8], w: usize, x: usize, y: usize, rgb: [u8; 3]) {
    let idx = (y * w + x) * 4;
    sheet[idx] = rgb[0];
    sheet[idx + 1] = rgb[1];
    sheet[idx + 2] = rgb[2];
    sheet[idx + 3] = 255;
}