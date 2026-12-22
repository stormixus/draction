#!/usr/bin/env python3
"""Build the monochrome tray-icon silhouette from a Draky sprite frame.

The step-5 spec asks for a template icon generated from a small monochrome
Draky silhouette. The sprite frames are RGBA art; the tray icon keeps only
the alpha channel (the character's shape) as black-on-transparent, which is
what a macOS template image expects. Output: 44x44 (22 pt at @2x).
"""

import os

import numpy as np
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "apps", "draction-native", "assets", "draky", "r0_c0.png")
OUT = os.path.join(ROOT, "apps", "draction-native", "assets", "tray_icon.png")
SIZE = 44


def main() -> None:
    img = Image.open(SRC).convert("RGBA")
    alpha = np.array(img.split()[-1], dtype=np.float64) / 255.0

    # Crop to the character's bounding box so the silhouette fills the icon.
    ys, xs = np.where(alpha > 0.5)
    if ys.size == 0:
        raise SystemExit("the source frame has no opaque pixels")
    top, bottom = ys.min(), ys.max() + 1
    left, right = xs.min(), xs.max() + 1
    cropped = alpha[top:bottom, left:right]

    # Fit the crop into SIZE x SIZE keeping the aspect ratio, centred.
    h, w = cropped.shape
    scale = min(SIZE / w, SIZE / h)
    new_w, new_h = max(1, round(w * scale)), max(1, round(h * scale))
    mask_img = Image.fromarray((cropped * 255).astype(np.uint8), "L").resize(
        (new_w, new_h), Image.LANCZOS
    )
    mask = np.zeros((SIZE, SIZE), dtype=np.float64)
    oy, ox = (SIZE - new_h) // 2, (SIZE - new_w) // 2
    mask[oy : oy + new_h, ox : ox + new_w] = np.array(mask_img, dtype=np.float64) / 255.0

    rgba = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
    rgba[..., 3] = np.clip(mask * 255.0, 0, 255).astype(np.uint8)
    Image.fromarray(rgba, "RGBA").save(OUT)

    # Verify: size, transparent corners, a solid opaque core.
    out = np.array(Image.open(OUT).convert("RGBA"))
    assert out.shape == (SIZE, SIZE, 4), out.shape
    assert out[0, 0, 3] == 0 and out[-1, -1, 3] == 0, "corners must be transparent"
    assert (out[..., 3] > 200).sum() > 100, "the silhouette must have a solid core"
    assert (out[..., :3] == 0).all(), "the silhouette must be black"
    print(f"PASS: {SIZE}x{SIZE} tray icon, opaque core {(out[..., 3] > 200).sum()} px")


if __name__ == "__main__":
    main()