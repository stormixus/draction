#!/usr/bin/env python3
"""Fail marker specific: face and body keyframes."""

# Fail marker: 564 to 654 (90 frames)
# Eyes closed during shake
FAIL_EYE_O = [(0, 100), (563, 100), (564, 0), (654, 0), (655, 100), (1207, 100)]

# Sleep lashes during fail
FAIL_LASH_SLEEP_O = [(0, 0), (563, 0), (564, 100), (654, 100), (655, 0), (1207, 0)]

# Body shakes rapidly during fail
FAIL_BODY_S = [(0, 100), (563, 100), (564, 100), (574, 103), (584, 97),
               (594, 103), (604, 97), (614, 103), (624, 97), (634, 103),
               (644, 100), (654, 100), (655, 100), (1207, 100)]

# Head shakes during fail
FAIL_HEAD_R = [(0, 0), (563, 0), (564, 0), (574, 4), (584, -4),
               (594, 4), (604, -4), (614, 4), (624, -4), (634, 4),
               (644, 0), (654, 0), (655, 0), (1207, 0)]

# Brows raise during fail
FAIL_BROW_L_R = [(0, 0), (563, 0), (564, 0), (584, -12), (614, -12),
                 (634, 0), (654, 0), (655, 0), (1207, 0)]