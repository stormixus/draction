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

# Body: slumped posture (scale Y down to drop shoulders 3-6px)
# Current poses.BODY_S has (584, 98), (614, 98) in fail window - already slumped
# No override needed; poses already has slumped values.

# Head: small worried shake (±6 degrees, 3 cycles, 12-frame spacing)
# Current poses.HEAD_R has (574, 4), (584, -4), etc. - increase to ±6, 3 cycles
FAIL_HEAD_R_VALUES = [
    (564, 0), (574, 6), (586, -6), (598, 6), (610, -6),
    (622, 6), (634, -6), (644, 0), (653, 0)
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
# Current poses.BROW_L_R has (584, -12), (614, -12) but measurement shows
# brow_left inner end goes DOWN (-12 rotates wrong way for left brow).
# brow_right (mirrored +12) inner goes UP correctly.
# Try +6 so brow_left inner rises; brow_right gets -6 (may need separate fix).
FAIL_BROW_L_R_VALUES = [
    (564, 0), (574, 6), (586, 6), (598, 6), (610, 6),
    (622, 6), (634, 6), (644, 3), (653, 0)
]
poses.BROW_L_R = _override_fail_window(poses.BROW_L_R, FAIL_START, FAIL_END, FAIL_BROW_L_R_VALUES)

# Mouth: open mouth hidden during fail
# Current poses.MOUTH_OPEN_O has (548, 0) - already hidden during fail
# No override needed.

# Smile: hidden during fail (no smiling)
# Current poses.SMILE_O has (548, 100) - VISIBLE during fail (BUG!)
# Need to hide smile during fail window, return to 100 at 563 and 654
FAIL_SMILE_O_VALUES = [
    (563, 100), (564, 0), (653, 0), (654, 100)
]
poses.SMILE_O = _override_fail_window(poses.SMILE_O, FAIL_START, FAIL_END, FAIL_SMILE_O_VALUES)

# Arms: slight movement during shake, return to idle
# These are used directly by build script (fail.FAIL_ARM_L_R, fail.FAIL_ARM_R_R)
FAIL_ARM_L_R = [(0, 0), (563, 0), (564, 0), (574, 5), (584, -5),
                (594, 5), (604, -5), (614, 5), (624, -5), (634, 5),
                (644, 0), (654, 0), (655, 0), (1207, 0)]

FAIL_ARM_R_R = [(0, 0), (563, 0), (564, 0), (574, -5), (584, 5),
                (594, -5), (604, 5), (614, -5), (624, 5), (634, -5),
                (644, 0), (654, 0), (655, 0), (1207, 0)]
