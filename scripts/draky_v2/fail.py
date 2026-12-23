#!/usr/bin/env python3
"""Fail marker specific: face and body keyframes.

Fail expression (564-654, 90 frames): worried/upset like draky-v2-fail.png.
- Brows raised at inner ends (worry)
- Eyes open with pupils shifted down (looking down, not squeezed shut)
- Small worried mouth: frown shape (middle higher than corners), no smile
- Single sweat drop appears beside head, slides down and fades
- Small head shake (±6°, 2-3 cycles), slumped shoulders (body scale down)
- Returns cleanly to idle at frame 655

This module overrides poses arrays at import time to inject fail-specific tracks.
"""
from draky_v2 import poses
from draky_v2.common import group, sh, fill, stroke, ellipse, COLORS, single_cubic_path


def _override_fail_window(base_track, fail_start, fail_end, fail_values):
    """Override a poses track for the fail window [fail_start, fail_end).
    
    base_track: list of (frame, value) tuples from poses
    fail_start, fail_end: fail marker boundaries
    fail_values: list of (frame, value) for the fail window
    
    Returns new track with fail window replaced.
    """
    result = []
    for frame, value in base_track:
        if frame < fail_start:
            result.append((frame, value))
        elif frame >= fail_end:
            result.append((frame, value))
        # Skip frames in fail window; will be replaced by fail_values
    
    # Insert fail values
    result.extend(fail_values)
    
    # Sort by frame
    result.sort(key=lambda x: x[0])
    return result


# Fail window: 564-654 (90 frames)
FAIL_START = 564
FAIL_END = 654

# Override poses tracks for fail marker
# Eyes: stay open during fail (already 100 in poses.EYE_OPEN_O for this range)
# Lash sleep: hidden during fail (already 0 in poses.LASH_SLEEP_O)
# These don't need override; poses arrays are already correct for fail window.

# Body: slumped posture — base poses.BODY_S already has (584, 98), (614, 98)
# in the fail window: 2% Y-scale around pivot (256, 485) drops the torso top
# (y~248) by ~4.7 px and the arm attach points by ~4 px — inside the
# required 3-6 px. No override needed.

# Head: small worried shake (±5 degrees, 3 cycles, 20-frame spacing)
# 3 cycles: 574, 598, 622 (peak), with valleys at 586, 610, 634
FAIL_HEAD_R_VALUES = [
    (564, 0), (574, 5), (586, -5), (598, 5), (610, -5),
    (622, 5), (634, -5), (644, 0), (653, 0)
]
poses.HEAD_R = _override_fail_window(poses.HEAD_R, FAIL_START, FAIL_END, FAIL_HEAD_R_VALUES)

# Head position: slight downward lean during fail
# Current poses.HEAD_P has (564, [0, 0]), (653, [0, 0]) - no movement
# Add slight downward lean (2px down) during fail
FAIL_HEAD_P_VALUES = [
    (564, [0, 0]), (574, [0, 2]), (584, [0, 2]), (594, [0, 2]),
    (604, [0, 2]), (614, [0, 2]), (624, [0, 2]), (634, [0, 2]),
    (644, [0, 1]), (653, [0, 0])
]
poses.HEAD_P = _override_fail_window(poses.HEAD_P, FAIL_START, FAIL_END, FAIL_HEAD_P_VALUES)

# Brows: raised at inner ends (worry expression)
# Left brow (pivot at 2084, 1000): inner end is to the RIGHT of pivot.
# Right brow (pivot at 2866, 1000): inner end is to the LEFT of pivot.
# Need inner ends raised >= 6px compared to idle.
# Rotation alone is not enough; we need position offset as well.
# Strategy: rotate -22° for left (raises inner more), then add position track.
FAIL_BROW_L_R_VALUES = [
    (564, 0), (574, -22), (586, -22), (598, -22), (610, -22),
    (622, -22), (634, -22), (644, -10), (653, 0)
]
poses.BROW_L_R = _override_fail_window(poses.BROW_L_R, FAIL_START, FAIL_END, FAIL_BROW_L_R_VALUES)
# Brow position: move up 8px during fail to raise inner ends
# Left brow moves up 8px, right brow also up 8px (symmetric)
FAIL_BROW_L_P = [(0, [0, 0]), (564, [0, 0]), (574, [0, -8]), (634, [0, -8]), (644, [0, -4]), (653, [0, 0]), (1207, [0, 0])]
FAIL_BROW_R_P = [(0, [0, 0]), (564, [0, 0]), (574, [0, -8]), (634, [0, -8]), (644, [0, -4]), (653, [0, 0]), (1207, [0, 0])]

# Eyes: shift down 5 px during fail to look down (pupils should move, not whole eye)
# Actually, in this rig the whole eye layer moves; we need 3-6px down.
# Using 5px to be in the middle of the range.
FAIL_EYES_L_P = [(0, [0, 0]), (564, [0, 0]), (574, [0, 5]), (634, [0, 5]), (644, [0, 2]), (653, [0, 0]), (1207, [0, 0])]
FAIL_EYES_R_P = [(0, [0, 0]), (564, [0, 0]), (574, [0, 5]), (634, [0, 5]), (644, [0, 2]), (653, [0, 0]), (1207, [0, 0])]

# Mouth: open mouth hidden during fail
# Current poses.MOUTH_OPEN_O has (548, 0) - already hidden during fail
# No override needed.

# Smile: hidden during the fail expression, visible at the marker edges so
# the one-shot starts and ends exactly at the idle pose (check_draky_lottie
# requires start == end == idle for one-shots).
FAIL_SMILE_O_VALUES = [
    (564, 100), (572, 0), (644, 0), (653, 100)
]
poses.SMILE_O = _override_fail_window(poses.SMILE_O, FAIL_START, FAIL_END, FAIL_SMILE_O_VALUES)

# Arms: slight movement during shake, return to idle at frame 653
# Override poses.ARM_L_R and ARM_R_R for the fail window
FAIL_ARM_L_R_VALUES = [
    (564, 0), (574, 5), (586, -5), (598, 5), (610, -5),
    (622, 5), (634, -5), (644, 0), (653, 0)
]
FAIL_ARM_R_R_VALUES = [
    (564, 0), (574, -5), (586, 5), (598, -5), (610, 5),
    (622, -5), (634, 5), (644, 0), (653, 0)
]
poses.ARM_L_R = _override_fail_window(poses.ARM_L_R, FAIL_START, FAIL_END, FAIL_ARM_L_R_VALUES)
poses.ARM_R_R = _override_fail_window(poses.ARM_R_R, FAIL_START, FAIL_END, FAIL_ARM_R_R_VALUES)

# Sweat drop: appears beside head at frame 574, slides down 15px, fades out
# Position track values are offsets; build script will use set_p to add pivot.
# Positioned at (400, 128): head outline right edge is ~371 at y=128 and ~377
# at y=136, so the drop (15 px wide, left edge 392.5) stays outside the face
# outline even at the worst head-shake frame (-5 deg + 15 px slide puts its
# left edge at ~380). Upper right, beside the head, clear of the horns (max
# x 373). Slide from [0,0] to [0,15] over the fail window.
SWEAT_P = [
    (0, [0, 0]), (564, [0, 0]), (574, [0, 0]), (586, [0, 7]),
    (614, [0, 15]), (634, [0, 15]), (644, [0, 15]), (653, [0, 0]), (1207, [0, 0])
]
SWEAT_O = [
    (0, 0), (564, 0), (574, 100), (614, 100), (634, 60), (644, 0),
    (653, 0), (1207, 0)
]

def get_sweat_drop():
    """Light blue sweat drop with white highlight and dark outline."""
    # Drop shape: teardrop, ~15x20 px, positioned beside the head (upper right, outside face outline)
    # Head right edge at y~130 is around x=375, so place sweat at x=395 to be clearly beside the head
    # Light blue: rgb(140, 200, 240) as required
    light_blue = (140, 200, 240)
    return group("sweat_drop", [
        # Body: light blue fill with dark outline
        group("sweat_body", [
            ellipse(400, 128, 15, 20, "sweat_body"),
            fill(light_blue),
            stroke(COLORS["ink"], 1.5)
        ]),
        # White highlight on upper left (smaller, inside the body)
        group("sweat_highlight", [
            ellipse(396, 124, 5, 7, "sweat_highlight"),
            fill(COLORS["white"])
        ])
    ])

def get_fail_face():
    """Worried face overlay for the eyes_right layer (drawn above both eyes).

    The idle smile wedge is baked into an eyes_right outline path, so the
    mouth layer (below the eyes) cannot hide it. This group covers it with a
    teal patch and draws the frown and dark worried brows on top. It rides on
    the eyes_right layer, so it moves with the eye shift during fail. Brows
    slant with the inner ends (toward the face center, x ~ 320) higher.
    """
    def line(nm, pts, width):
        return group(nm, [sh(single_cubic_path(pts, True), nm + "_path"),
                          stroke(COLORS["ink"], width)])
    return group("fail_face", [
        line("worry_brow_l", [(245, 154), (259, 149), (275, 141), (288, 131)], 4.5),
        line("worry_brow_r", [(350, 131), (363, 141), (373, 148), (385, 153)], 4.5),
        line("frown_line", [(307, 247), (318, 236), (334, 236), (345, 247)], 4.0),
        group("smile_patch", [ellipse(326, 240, 68, 22, "smile_patch"),
                              fill(COLORS["teal"])]),
    ])


# Add these to poses for the build script to use
FAIL_FACE = get_fail_face()
FAIL_SWEAT_DROP = get_sweat_drop()
FAIL_EYES_L_P_TRACK = FAIL_EYES_L_P
FAIL_EYES_R_P_TRACK = FAIL_EYES_R_P
FAIL_SWEAT_P_TRACK = SWEAT_P
FAIL_SWEAT_O_TRACK = SWEAT_O

# Frown mouth opacity: visible only during the fail expression (572-644);
# 0 at the marker edges (564, 653) so the one-shot matches idle at start/end.
FAIL_FROWN_O = [
    (0, 0), (564, 0), (572, 100), (644, 100), (653, 0), (1207, 0)
]
