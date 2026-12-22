#!/usr/bin/env python3
"""Render Draky v2 preview images: one large PNG per marker.

Builds the candidate, then uses the lottie_sheet Rust example to render 4 frames
per marker at 400+ px per frame, writing one PNG per marker to
target/draky-v2-preview/<marker>.png.

Run: python3 scripts/render_draky_v2_preview.py
"""
import os
import subprocess
import sys

BASE_DIR = os.path.dirname(os.path.abspath(__file__))
ROOT_DIR = os.path.dirname(BASE_DIR)
OUT_DIR = os.path.join(ROOT_DIR, "target", "draky-v2-preview")
CANDIDATE = os.path.join(ROOT_DIR, "target", "draky-candidate.json")

# All markers: 8 main + 3 idle variants
MARKERS = [
    "idle", "hover", "open_mouth", "eat", "burp_success", "fail_shake",
    "sleep", "wake", "idle_blink", "idle_look", "idle_tail"
]

# Frame size: at least 400px per frame. The lottie_sheet example uses cell size.
# With 4 frames per marker and 2 columns (dark/light bg), we need cell >= 400.
CELL_SIZE = 512  # 512px per cell, plenty for review


def main():
    # Step 1: Build the candidate
    print("Building candidate...")
    result = subprocess.run(
        ["python3", os.path.join(BASE_DIR, "build_draky_v2_lottie.py")],
        cwd=ROOT_DIR,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        print(f"Build failed:\n{result.stderr}", file=sys.stderr)
        sys.exit(1)
    print(result.stdout)

    if not os.path.exists(CANDIDATE):
        print(f"Candidate not found: {CANDIDATE}", file=sys.stderr)
        sys.exit(1)

    # Step 2: Create output directory
    os.makedirs(OUT_DIR, exist_ok=True)
    print(f"Output directory: {OUT_DIR}")

    # Step 3: Render each marker
    for marker in MARKERS:
        out_png = os.path.join(OUT_DIR, f"{marker}.png")
        print(f"\nRendering {marker}...")
        result = subprocess.run(
            [
                "cargo", "run", "-p", "draction-native", "--example", "lottie_sheet",
                "--", out_png, str(CELL_SIZE), marker
            ],
            cwd=ROOT_DIR,
            capture_output=True,
            text=True,
            env={**os.environ, "DRACTION_LOTTIE_JSON": CANDIDATE},
        )
        if result.returncode != 0:
            print(f"Render failed for {marker}:\n{result.stderr}", file=sys.stderr)
            # Continue with other markers
            continue
        print(f"  {result.stdout.strip()}")

    print(f"\nDone. Previews written to {OUT_DIR}")
    print("Each PNG shows 4 frames (dark background left, light background right)")


if __name__ == "__main__":
    main()