#!/usr/bin/env python3
"""Build the 64 native Draky sprites from the desktop sprite sheet.

Reads `apps/draction-desktop/public/sprites/draky-sheet.png` (4096x4096, an
8x8 grid of 512px cells) and writes `apps/draction-native/assets/draky/rR_cC.png`
(512x512 each, the full cell size: the overlay draws the sprite at up to 480
physical pixels on a 2x display, so a downscaled frame would be upscaled and
blur). The original sheet is never modified.

Per cell, in the order the step 4 spec lists them:
  1. drop alpha components smaller than 60 px that are not part of the largest
     component (the speckle noise; larger props such as the crumbs, files,
     whale, burp bubble and smoke survive),
  1b. drop small (<3% of the cell) fragments of a neighbouring cell's prop that
     bleed across the left/right cell border and are not the character,
  2. erode magenta fringe pixels (high R and B, low G) within 6 px of a
     transparent pixel, repeating until stable so blob cores erode away too,
  3. remove the white fringe: in a 4 px band along the outer edge of the
     character, drop near-white pixels (all channels > 200) and any connected
     piece of them that is attached to the character; separate white props that
     do not touch the character (burp bubble, smoke) survive,
  4. align the feet baseline (lowest opaque row of the largest component) to
     the deepest cell so the character does not jitter between frames,
  5. decontaminate the edge: recolour (never delete) the semi-transparent and
     near-white/grey outline pixels with the nearest clean interior colour,
     zero alpha <= 8, and bleed the nearest visible colour into the
     transparent ring so bilinear filtering does not read the white
     background and draw a light line.

It also writes a contact sheet of all 64 results on a mid-grey background to
`target/draky-contact.png` and verifies the outputs with a script (size,
transparent corners, no remaining magenta edge pixels, no near-white edge
pixels on a dark background outside the burp/smoke cells, baseline spread
<= 1 px).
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
OUT = 512
GRID = 8
MIN_COMPONENT = 60
FRINGE_RADIUS = 6
WHITE_BAND = 4
WHITE_PROP_MAX = 3000
# A fragment of a neighbouring cell's prop that bleeds across the left/right
# cell border is dropped when it is smaller than this (3% of the cell). Props
# that really reach the border (the burp bubble and the smoke) are larger.
BORDER_FRAGMENT_MAX = int(0.03 * CELL * CELL)
GREY = 128
DARK = (17, 24, 39)
EDGE_LIMIT = 8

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


def component_mask(mask: np.ndarray, components: list[list[int]]) -> np.ndarray:
    """Bool mask of the given padded-index components."""
    out = np.zeros_like(mask)
    for pixels in components:
        for point in pixels:
            y, x = unflatten(point, mask.shape[1] + 2)
            out[y, x] = True
    return out


def erode(mask: np.ndarray, radius: int) -> np.ndarray:
    """Chebyshev erosion: the complement of dilating the complement."""
    return ~dilate(~mask, radius)


def near_white_mask(cell: np.ndarray) -> np.ndarray:
    """Near-white pixels: all channels > 200 and visible."""
    return (
        (cell[..., 0] > 200)
        & (cell[..., 1] > 200)
        & (cell[..., 2] > 200)
        & (cell[..., 3] > 0)
    )


def touches_border(piece: np.ndarray) -> bool:
    """Whether a mask reaches any edge of the cell."""
    return bool(
        piece[0, :].any()
        or piece[-1, :].any()
        or piece[:, 0].any()
        or piece[:, -1].any()
    )


def touches_left_right(piece: np.ndarray) -> bool:
    """Whether a mask reaches the left or right edge of the cell."""
    return bool(piece[:, 0].any() or piece[:, -1].any())


def drop_border_fragments(cell: np.ndarray) -> np.ndarray:
    """Rule 4: drop small fragments of a neighbouring cell's prop.

    The source sheet's props (the burp smoke, the bubble) bleed across the cell
    border, leaving a sliver in the next cell (e.g. the smoke leftover at the
    left edge of the success cell). A component is dropped when it touches the
    left or right border, is not the character (the largest component), and is
    smaller than 3% of the cell. Props that really reach the border are larger
    than the threshold, so they survive; no cell needs an exemption.
    """
    mask = cell[..., 3] > 0
    components = label_components(mask)
    if not components:
        return cell
    components.sort(key=len, reverse=True)
    for pixels in components[1:]:
        if len(pixels) >= BORDER_FRAGMENT_MAX:
            continue
        piece = component_mask(mask, [pixels])
        if not touches_left_right(piece):
            continue
        for point in pixels:
            cell[unflatten(point, CELL + 2)] = 0
    return cell


def remove_white_fringe(cell: np.ndarray) -> np.ndarray:
    """Rule 3: the white speckle that clings to the character's outer edge.

    A 4 px band follows the silhouette of the largest alpha component (the
    character). A near-white connected piece is removed when it is attached to
    the character and touches that band (the crescents and slivers beside the
    wing), or when it is separate and touches the band, the cell border, or is
    translucent (the prop fragments bleeding across the cell edge in the source
    sheet leave translucent tails). Opaque separate pieces are props and stay:
    the burp bubble and the smoke, and the character's own white parts (teeth,
    sclera, deep highlights) never reach the band.
    """
    alpha = cell[..., 3]
    char_components = label_components(alpha > 0)
    char = component_mask(alpha > 0, [max(char_components, key=len)])
    band = dilate(char, WHITE_BAND) & ~erode(char, WHITE_BAND)
    near_white = near_white_mask(cell)
    remove = np.zeros_like(near_white)
    for pixels in label_components(near_white):
        piece = component_mask(near_white, [pixels])
        if len(pixels) >= WHITE_PROP_MAX:
            continue  # a prop large enough to keep (smoke, bubble, file icon)
        if (piece & char).any():
            if (piece & band).any():
                remove |= piece
        elif (piece & band).any() or touches_border(piece) or alpha[piece].mean() < 200:
            # Separate fringe: in the character band, bleeding across the cell
            # edge, or a translucent tail of a prop that crossed the border.
            # Opaque separate pieces are props and stay.
            remove |= piece
    cell[remove] = 0
    return cell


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
    inside the body: those speckles are noise as well, and the character
    palette contains no vivid magenta, so sweeping is safe."""
    for _ in range(60):
        alpha = cell[..., 3]
        fringe = magenta_mask(cell) & dilate(alpha == 0, FRINGE_RADIUS)
        if not fringe.any():
            break
        cell[fringe] = 0
    cell[magenta_mask(cell)] = 0
    return cell


def clean_cell(cell: np.ndarray) -> tuple[np.ndarray, int, int]:
    """Clean one cell; returns (cell, near-white edge count before, after)."""
    cell = drop_small_components(cell.copy())
    cell = drop_border_fragments(cell)
    cell = remove_magenta_fringe(cell)
    cell = remove_white_fringe(cell)
    before = near_white_edge_count(cell)
    cell = decontaminate(cell)
    after = near_white_edge_count(cell)
    return cell, before, after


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


def frame_path(row: int, col: int) -> Path:
    return OUT_DIR / f"r{row}_c{col}.png"


# The sidebar brand mark is the Draky head cropped from cell [0,0] (the idle
# frame). The box is a fixed square around the face (eye, snout, horns) of the
# built, baseline-aligned frame.
HEAD_OUT = ROOT / "apps/draction-native/assets/draky_head.png"
HEAD_BOX = (150, 47, 411, 308)


def build_head() -> None:
    """Crop the Draky head from the idle frame for the sidebar brand mark."""
    frame = np.asarray(Image.open(frame_path(0, 0)).convert("RGBA"))
    x0, y0, x1, y1 = HEAD_BOX
    Image.fromarray(frame[y0:y1, x0:x1]).save(HEAD_OUT, optimize=True)
    print(f"wrote head crop to {HEAD_OUT}")


def build() -> None:
    sheet = Image.open(SHEET).convert("RGBA")
    cells = []
    for row in range(GRID):
        for col in range(GRID):
            box = (col * CELL, row * CELL, (col + 1) * CELL, (row + 1) * CELL)
            cells.append(np.asarray(sheet.crop(box)))
    cleaned = []
    edge_before = edge_after = 0
    for cell in cells:
        cell, before, after = clean_cell(cell)
        cleaned.append(cell)
        edge_before += before
        edge_after += after
    print(
        f"near-white edge pixels (dark band, props excluded): "
        f"before decontamination {edge_before}, after {edge_after}"
    )
    baselines = [baseline_of(cell) for cell in cleaned]
    target = max(baselines)
    print(f"feet baseline range before alignment: {min(baselines)}..{target}, target {target}")
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    for index, cell in enumerate(cleaned):
        row, col = divmod(index, GRID)
        # Full cell size: the overlay draws the sprite at up to 480 physical
        # pixels on a 2x display, so a downscaled frame would be upscaled.
        frame = align_baseline(cell, target - baselines[index])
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


def near_white_on_dark(pixels: np.ndarray) -> np.ndarray:
    """Pixels that read as near-white once composited over the dark desktop."""
    alpha = pixels[..., 3].astype(np.float32) / 255.0
    composite = (
        pixels[..., :3].astype(np.float32) * alpha[..., None]
        + np.array(DARK, dtype=np.float32) * (1.0 - alpha[..., None])
    )
    return (composite > 200).all(axis=2) & (pixels[..., 3] > 0)


def prop_mask(pixels: np.ndarray) -> np.ndarray:
    """Near-white components large enough to be props (icons, smoke, bubble)."""
    near_white = near_white_mask(pixels)
    out = np.zeros_like(near_white)
    for comp in label_components(near_white):
        if len(comp) >= WHITE_PROP_MAX:
            out |= component_mask(near_white, [comp])
    return out


def near_white_edge_count(pixels: np.ndarray) -> int:
    """Near-white pixels on a dark background in the character's edge band.

    The same metric `verify` checks per cell; the build reports it before and
    after the decontamination so the edge cleanup is measurable.
    """
    alpha = pixels[..., 3]
    char = component_mask(alpha > 0, [max(label_components(alpha > 0), key=len)])
    band = dilate(char, WHITE_BAND) & ~erode(char, WHITE_BAND)
    return int((near_white_on_dark(pixels) & band & ~prop_mask(pixels)).sum())


# The eight neighbour offsets used by the ring dilation below.
NEIGHBOURS = ((-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1))


def shift(arr: np.ndarray, dy: int, dx: int) -> np.ndarray:
    """`arr` shifted by (dy, dx); the vacated border rows/columns are zero."""
    out = np.zeros_like(arr)
    height, width = arr.shape[:2]
    src_y = slice(max(0, -dy), height - max(0, dy))
    dst_y = slice(max(0, dy), height - max(0, -dy))
    src_x = slice(max(0, -dx), width - max(0, dx))
    dst_x = slice(max(0, dx), width - max(0, -dx))
    out[dst_y, dst_x] = arr[src_y, src_x]
    return out


def nearest_colour(target: np.ndarray, source: np.ndarray, rgb: np.ndarray) -> np.ndarray:
    """The RGB of the nearest `source` pixel for every `target` pixel.

    A ring dilation: each round grows the source frontier by one pixel, so the
    first round that reaches a target pixel is its nearest source, and the
    colour carried along is the source's. Rounds are capped; a target still
    uncoloured after the cap keeps its own RGB.
    """
    colour = rgb.astype(np.float32).copy()
    assigned = source.copy()
    pending = target & ~source
    for _ in range(12):
        if not pending.any():
            break
        settled = np.zeros_like(pending)
        for dy, dx in NEIGHBOURS:
            take = pending & shift(assigned, dy, dx) & ~settled
            if not take.any():
                continue
            colour[take] = shift(colour, dy, dx)[take]
            settled |= take
        pending &= ~settled
        assigned |= settled
    return colour


def decontaminate(cell: np.ndarray) -> np.ndarray:
    """Recolour the contaminated edge; delete no further pixels.

    The sheet's transparent pixels carry a white RGB and the silhouette's
    semi-transparent pixels carry a blended background colour; bilinear
    filtering samples both and draws a light line around the sprite. Every
    pixel with alpha < 250, and every near-white or grey opaque pixel within
    3 px of the transparent area that hugs the outline (props and the
    character's own white parts are not in that band), takes the RGB of the
    nearest clean interior pixel (alpha >= 250, not itself an edge) and keeps
    its alpha — this also smooths the one-pixel leftovers such as the light
    arc between neck and wing and the specks along the tail ridge. Alpha
    <= 8 is faint noise and becomes 0; the RGB of fully transparent pixels
    within 4 px of a visible pixel is then filled with the nearest visible
    colour so filtering never reads the white background.
    """
    cell = cell.copy()
    alpha = cell[..., 3].astype(np.int32)
    visible = alpha > 0
    transparent = alpha == 0
    red, green, blue = (cell[..., i].astype(np.int32) for i in range(3))
    near_white = (red > 200) & (green > 200) & (blue > 200) & visible
    grey = (
        (abs(red - green) < 25)
        & (abs(green - blue) < 25)
        & (abs(red - blue) < 25)
        & visible
        & (red > 100)
    )
    edge_band = dilate(transparent, 3) & ~transparent
    props = prop_mask(cell)
    opaque_edge = (near_white | grey) & edge_band & (alpha >= 250) & ~props
    # Props (smoke, bubble, file paper, whale) are never targets: recolouring
    # their translucent fringe would shrink the near-white component below the
    # prop threshold and expose it to the edge check.
    target = ((visible & (alpha < 250)) | opaque_edge) & ~props
    # The colour source is the character's coloured body: the white parts
    # (sclera, teeth, file paper) and the props must not bleed their colour
    # into the edge, which is what turned the fringe near-white.
    interior = (alpha >= 250) & ~target & ~props & ~near_white & ~grey
    colour = nearest_colour(target, interior, cell[..., :3])
    cell[..., :3] = np.where(target[..., None], colour.astype(np.uint8), cell[..., :3])

    cell[cell[..., 3].astype(np.int32) <= 8, 3] = 0

    visible = cell[..., 3] > 0
    ring = dilate(visible, 4) & ~visible
    colour = nearest_colour(ring, visible, cell[..., :3])
    cell[..., :3] = np.where(ring[..., None], colour.astype(np.uint8), cell[..., :3])
    return cell


def verify() -> int:
    """Script check of the built frames; returns the number of failures."""
    failures = []
    baselines = []
    worst_edge = 0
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
            # The white-fringe check: near-white pixels on a dark background in
            # the 4 px band along the character's silhouette, props excluded.
            # The burp/smoke cells (row 7, cols 3-6) are exempt: their white
            # props legitimately reach the band.
            if not (row == 7 and 3 <= col <= 6):
                char = component_mask(alpha > 0, [max(label_components(alpha > 0), key=len)])
                band = dilate(char, WHITE_BAND) & ~erode(char, WHITE_BAND)
                white_edge = int(
                    (near_white_on_dark(pixels) & band & ~prop_mask(pixels)).sum()
                )
                worst_edge = max(worst_edge, white_edge)
                if white_edge > EDGE_LIMIT:
                    failures.append(f"{label}: {white_edge} near-white edge pixels on dark")
            # Rule 4 check: no small (<3%) disconnected left/right-border
            # fragment may remain (the neighbouring-prop bleed).
            comps = label_components(alpha > 0)
            comps.sort(key=len, reverse=True)
            for comp in comps[1:]:
                if len(comp) >= BORDER_FRAGMENT_MAX:
                    continue
                if touches_left_right(component_mask(alpha > 0, [comp])):
                    failures.append(
                        f"{label}: {len(comp)} px border fragment remains"
                    )
            baselines.append(baseline_of(pixels))
    spread = max(baselines) - min(baselines)
    print(f"baseline spread across 64 frames: {spread} px (limit 1)")
    print(f"worst near-white edge count outside the burp/smoke cells: {worst_edge} (limit {EDGE_LIMIT})")
    if spread > 1:
        failures.append(f"baseline spread {spread} px > 1")
    for failure in failures:
        print(f"FAIL {failure}")
    if not failures:
        print("PASS: 64 frames, 512x512, transparent corners, no magenta edge, no white edge, baseline aligned")
    return len(failures)


if __name__ == "__main__":
    build()
    build_head()
    contact_sheet()
    raise SystemExit(1 if verify() else 0)