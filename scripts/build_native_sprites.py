#!/usr/bin/env python3
"""Build the 64 native Draky sprites from the desktop sprite sheet.

Reads `apps/draction-desktop/public/sprites/draky-sheet.png` (4096x4096, an
8x8 grid of 512px cells) and writes `apps/draction-native/assets/draky/rR_cC.png`
(384x384 each). The original sheet is never modified.

Per cell, in the order the step 4 spec lists them:
  1. drop alpha components smaller than 60 px that are not part of the largest
     component (the speckle noise; larger props such as the crumbs, files,
     whale, burp bubble and smoke survive),
  2. erode magenta fringe pixels (high R and B, low G) within 6 px of a
     transparent pixel, repeating until stable so blob cores erode away too;
     the rule runs again on the 384 output because downscale ringing can
     regrow magenta dots,
  3. align the feet baseline (lowest opaque row of the largest component) to
     the deepest cell so the character does not jitter between frames,
  4. downscale 512 -> 384 with Lanczos in premultiplied alpha space.

It also writes a contact sheet of all 64 results on a mid-grey background to
`target/draky-contact.png` and verifies the outputs with a script (size,
transparent corners, no remaining magenta edge pixels, baseline spread <= 1 px).
"""

from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SHEET = ROOT / "apps/draction-desktop/public/sprites/draky-sheet.png"
OUT_DIR = ROOT / "apps/draction-native/assets/draky"
CONTACT = ROOT / "target/draky-contact.png"

CELL = 512
OUT = 384
GRID = 8
MIN_COMPONENT = 60
FRINGE_RADIUS = 6
GREY = 128

def unflatten(point: int, stride: int) -> tuple[int, int]:
    """Padded flat index back to (row, col) in the unpadded mask."""
    row, col = divmod(point, stride)
    return row - 1, col - 1


def label_components(mask: np.ndarray) -> list[list[int]]:
    """8-connectivity components of a bool mask, as lists of padded flat indices."""
    height, width = mask.shape
    stride = width + 2
    neighbours = (-stride - 1, -stride, -stride + 1, -1, 1, stride - 1, stride, stride + 1)
    pad = bytearray((height + 2) * stride)
    for y in range(height):
        start = (y + 1) * stride + 1
        pad[start:start + width] = mask[y].tobytes()
    seen = bytearray(len(pad))
    components = []
    for start in range(len(pad)):
        if not pad[start] or seen[start]:
            continue
        stack = deque([start])
        seen[start] = 1
        pixels = []
        while stack:
            point = stack.pop()
            pixels.append(point)
            for offset in neighbours:
                neighbour = point + offset
                if pad[neighbour] and not seen[neighbour]:
                    seen[neighbour] = 1
                    stack.append(neighbour)
        components.append(pixels)
    return components


def largest_component(mask: np.ndarray) -> list[int]:
    components = label_components(mask)
    return max(components, key=len) if components else []


def drop_small_components(cell: np.ndarray) -> np.ndarray:
    """Rule 1: remove alpha components < 60 px that are not the largest."""
    mask = cell[..., 3] > 0
    components = label_components(mask)
    components.sort(key=len, reverse=True)
    for pixels in components[1:]:
        if len(pixels) >= MIN_COMPONENT:
            continue
        for point in pixels:
            cell[unflatten(point, CELL + 2)] = 0
    return cell


def dilate(mask: np.ndarray, radius: int) -> np.ndarray:
    """Chebyshev dilation: every pixel within `radius` of a set pixel."""
    grown = mask.copy()
    for _ in range(radius):
        expanded = grown.copy()
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                shifted = np.zeros_like(grown)
                src_y = slice(max(0, -dy), grown.shape[0] - max(0, dy))
                dst_y = slice(max(0, dy), grown.shape[0] - max(0, -dy))
                src_x = slice(max(0, -dx), grown.shape[1] - max(0, dx))
                dst_x = slice(max(0, dx), grown.shape[1] - max(0, -dx))
                shifted[dst_y, dst_x] = grown[src_y, src_x]
                expanded |= shifted
        grown = expanded
    return grown


def magenta_mask(cell: np.ndarray) -> np.ndarray:
    """Vivid magenta: high R and B, low G. The character palette contains no
    vivid magenta (sheet-wide only 7 opaque pixels match, all fringe dots), so
    every match is speckle noise. Grey-pink shading (r ~150-194, b ~150-160)
    and mouth pinks stay below the R/B thresholds."""
    red = cell[..., 0].astype(np.int32)
    green = cell[..., 1].astype(np.int32)
    blue = cell[..., 2].astype(np.int32)
    return (red > 200) & (blue > 200) & (green < 180) & (cell[..., 3] > 0)


def remove_magenta_fringe(cell: np.ndarray) -> np.ndarray:
    """Rule 2: magenta within 6 px of a transparent pixel, eroded until stable.

    The erosion repeats because removing a ring exposes the next one, so blob
    cores erode away too. A final sweep then drops any magenta left embedded
    inside the body: those speckles are noise as well, and after the Lanczos
    downscale their amplified alpha would show as magenta dots."""
    for _ in range(60):
        alpha = cell[..., 3]
        fringe = magenta_mask(cell) & dilate(alpha == 0, FRINGE_RADIUS)
        if not fringe.any():
            break
        cell[fringe] = 0
    cell[magenta_mask(cell)] = 0
    return cell


def clean_cell(cell: np.ndarray) -> np.ndarray:
    cell = drop_small_components(cell.copy())
    return remove_magenta_fringe(cell)


def baseline_of(cell: np.ndarray) -> int:
    """Lowest opaque row of the largest component (the feet)."""
    stride = cell.shape[1] + 2
    pixels = largest_component(cell[..., 3] > 0)
    return max(unflatten(point, stride)[0] for point in pixels)


def align_baseline(cell: np.ndarray, shift: int) -> np.ndarray:
    """Move the cell down by `shift` rows so its feet meet the shared baseline."""
    aligned = np.zeros_like(cell)
    aligned[shift:] = cell[: CELL - shift]
    return aligned


def downscale(cell: np.ndarray) -> np.ndarray:
    """Rule 4: Lanczos 512 -> 384 in premultiplied alpha space."""
    alpha = cell[..., 3].astype(np.float32) / 255.0
    premultiplied = np.empty_like(cell, dtype=np.float32)
    premultiplied[..., 0] = cell[..., 0] * alpha
    premultiplied[..., 1] = cell[..., 1] * alpha
    premultiplied[..., 2] = cell[..., 2] * alpha
    premultiplied[..., 3] = cell[..., 3]
    resized = Image.fromarray(np.round(premultiplied).astype(np.uint8), "RGBA")
    resized = resized.resize((OUT, OUT), Image.LANCZOS)
    pixels = np.asarray(resized).astype(np.float32)
    alpha = pixels[..., 3]
    rgb = np.clip(pixels[..., :3], 0.0, alpha[..., None])
    rgb = np.where(alpha[..., None] > 0, rgb * 255.0 / np.maximum(alpha, 1.0)[..., None], 0.0)
    return np.dstack([np.round(rgb), alpha]).astype(np.uint8)


def frame_path(row: int, col: int) -> Path:
    return OUT_DIR / f"r{row}_c{col}.png"


def build() -> None:
    sheet = Image.open(SHEET).convert("RGBA")
    cells = []
    for row in range(GRID):
        for col in range(GRID):
            box = (col * CELL, row * CELL, (col + 1) * CELL, (row + 1) * CELL)
            cells.append(np.asarray(sheet.crop(box)))
    cleaned = [clean_cell(cell) for cell in cells]
    baselines = [baseline_of(cell) for cell in cleaned]
    target = max(baselines)
    print(f"feet baseline range before alignment: {min(baselines)}..{target}, target {target}")
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    for index, cell in enumerate(cleaned):
        row, col = divmod(index, GRID)
        aligned = align_baseline(cell, target - baselines[index])
        # The Lanczos downscale rings the silhouette, and unpremultiplying the
        # 1-2 alpha ringing can amplify into vivid magenta dots, so the fringe
        # rule runs a second time on the 384 output.
        frame = remove_magenta_fringe(downscale(aligned))
        Image.fromarray(frame).save(frame_path(row, col), optimize=True)
    print(f"wrote {GRID * GRID} frames to {OUT_DIR}")


def contact_sheet() -> None:
    sheet = Image.new("RGB", (OUT * GRID, OUT * GRID), (GREY, GREY, GREY))
    for row in range(GRID):
        for col in range(GRID):
            frame = Image.open(frame_path(row, col)).convert("RGBA")
            sheet.paste(frame, (col * OUT, row * OUT), frame)
    CONTACT.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(CONTACT)
    print(f"wrote contact sheet to {CONTACT}")


def verify() -> int:
    """Script check of the built frames; returns the number of failures."""
    failures = []
    baselines = []
    for row in range(GRID):
        for col in range(GRID):
            path = frame_path(row, col)
            label = f"r{row}_c{col}"
            if not path.exists():
                failures.append(f"{label}: missing")
                continue
            pixels = np.asarray(Image.open(path).convert("RGBA"))
            if pixels.shape[:2] != (OUT, OUT):
                failures.append(f"{label}: size {pixels.shape[:2]} != {(OUT, OUT)}")
            alpha = pixels[..., 3]
            for corner in (alpha[0, 0], alpha[0, OUT - 1], alpha[OUT - 1, 0], alpha[OUT - 1, OUT - 1]):
                if corner != 0:
                    failures.append(f"{label}: corner alpha {corner} != 0")
            edge = magenta_mask(pixels) & dilate(alpha == 0, FRINGE_RADIUS)
            if edge.any():
                failures.append(f"{label}: {int(edge.sum())} magenta edge pixels remain")
            baselines.append(baseline_of(pixels))
    spread = max(baselines) - min(baselines)
    print(f"baseline spread across 64 frames: {spread} px (limit 1)")
    if spread > 1:
        failures.append(f"baseline spread {spread} px > 1")
    for failure in failures:
        print(f"FAIL {failure}")
    if not failures:
        print("PASS: 64 frames, 384x384, transparent corners, no magenta edge, baseline aligned")
    return len(failures)


if __name__ == "__main__":
    build()
    contact_sheet()
    raise SystemExit(1 if verify() else 0)