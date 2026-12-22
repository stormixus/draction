#!/usr/bin/env python3
"""Fail marker specific: face and body keyframes.

Fail expression (564-654, 90 frames): worried/upset like draky-v2-fail.png.
- Brows raised at inner ends (worry)
- Eyes squeezed shut with worry shape
- Small downturned mouth (no smile)
- Single sweat drop appears and fades (left side)
- Small head shake, slumped shoulders
- Returns cleanly to idle at frame 655
"""

# Eyes: squeezed shut during fail (worry)
FAIL_EYE_O = [(0, 100), (563, 100), (564, 0), (654, 0), (655, 100), (1207, 100)]

# Sleep lashes visible during fail (worry shape)
FAIL_LASH_SLEEP_O = [(0, 0), (563, 0), (564, 100), (654, 100), (655, 0), (1207, 0)]

# Body: subtle shake with slumped posture (slight downward lean)
FAIL_BODY_S = [(0, 100), (563, 100), (564, 98), (574, 99), (584, 97),
               (594, 98), (604, 97), (614, 98), (624, 97), (634, 98),
               (644, 99), (654, 100), (655, 100), (1207, 100)]

# Head: small worried shake (±3 degrees)
FAIL_HEAD_R = [(0, 0), (563, 0), (564, 0), (574, 3), (584, -3),
               (594, 3), (604, -3), (614, 3), (624, -3), (634, 3),
               (644, 0), (654, 0), (655, 0), (1207, 0)]

# Brows: raised at inner ends (worry expression, -12 = up)
FAIL_BROW_L_R = [(0, 0), (563, 0), (564, 0), (574, -8), (584, -12), (594, -12),
                 (604, -12), (614, -12), (624, -12), (634, -8), (644, 0),
                 (654, 0), (655, 0), (1207, 0)]

# Sweat drop: appears at 584, peaks at 614, fades by 634
FAIL_SWEAT_O = [(0, 0), (563, 0), (564, 0), (584, 100), (614, 100), (634, 0),
                (654, 0), (655, 0), (1207, 0)]

# Sweat drop position: falls slightly (left side of head)
FAIL_SWEAT_P = [(0, [0, 0]), (563, [0, 0]), (564, [0, 0]), (584, [-2, 5]),
                (614, [-2, 8]), (634, [-2, 12]), (654, [-2, 12]), (655, [0, 0]),
                (1207, [0, 0])]

# Mouth: open (downturned, no smile) during fail
FAIL_MOUTH_OPEN_O = [(0, 0), (563, 0), (564, 100), (654, 100), (655, 0), (1207, 0)]

# Smile: hidden during fail (no smiling)
FAIL_SMILE_O = [(0, 100), (563, 100), (564, 0), (654, 0), (655, 100), (1207, 100)]

# Arms: slight movement during shake, return to idle
FAIL_ARM_L_R = [(0, 0), (563, 0), (564, 0), (574, 5), (584, -5),
                (594, 5), (604, -5), (614, 5), (624, -5), (634, 5),
                (644, 0), (654, 0), (655, 0), (1207, 0)]

FAIL_ARM_R_R = [(0, 0), (563, 0), (564, 0), (574, -5), (584, 5),
                (594, -5), (604, 5), (614, -5), (624, 5), (634, -5),
                (644, 0), (654, 0), (655, 0), (1207, 0)]