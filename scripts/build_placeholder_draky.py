#!/usr/bin/env python3
"""Build the placeholder Draky Lottie animation (step 8-3).

Generates ``apps/draction-native/assets/draky-lottie/draky.json``: a simple
friendly vector dragon that resembles the current teal sprite character.

Standard library only. The output is a Lottie (Bodymovin) JSON document:
512x512, 60 fps, transparent background, shape layers with parenting, easing
and the eight required named markers (idle, hover, open_mouth, eat,
burp_success, fail_shake, sleep, wake) plus three optional idle-variation
markers (idle_blink, idle_look, idle_tail) the player fires from random-gap
timers. Only features the dotlottie/ThorVG runtime supports are used: shapes,
transforms, easing and parenting -- no expressions, no images, no text.

Design notes
------------
* Palette: teal body, peach belly and horns, orange wings, big eyes.
* Layers (parented): tail, back wing, body, belly, arm, front wing, head,
  jaw, eyes, eyelids, horns. ``body`` is the root; ``head`` parents the face
  parts; the rest parent to ``body``. A twelfth unparented ``shadow`` layer
  holds the soft contact shadow under the feet (step 9-2).
* Step 9-2 detail pass (closer to the TEAL sprite character): shaded body
  (a darker teal rim inside the body ellipse), belly segment grooves, curved
  horns with rings, a back ridge of spikes, wing fingers over the membrane,
  eyes with iris + pupil + highlight, nostrils, a mouth with tongue and
  teeth, claws on the arms and toe bumps on the feet, and the contact
  shadow. Shading is flat fills only: the runtime draws no gradients.
* Loops (idle, hover, eat, sleep) close: their first and last pose match.
  One-shots (open_mouth, burp_success, fail_shake, wake) start from and
  return to the idle pose.
* Easing carries anticipation, overshoot and follow-through: the tail and the
  wings lag behind the body, idle blinks, and idle/sleep breathe.

The motion of every clip is a set of small easing curves (control points over
local time 0..1). Each curve is sampled every ``SAMPLE`` frames into Lottie
keyframes; near-identical consecutive samples collapse, so static stretches
stay tiny. Sampling a curve whose first and last control values match makes a
loop close exactly.
"""

import json
import math
import os

# -- Canvas ----------------------------------------------------------------
FPS = 60
W = 512
H = 512
SAMPLE = 2  # frames between motion samples

# -- Palette (0..1 RGBA) ----------------------------------------------------
TEAL = [0.20, 0.72, 0.67, 1.0]  # body / head / tail / arms / eyelids
TEAL_DARK = [0.13, 0.55, 0.52, 1.0]  # shading accents
TEAL_SHADE = [0.15, 0.60, 0.56, 1.0]  # body shade rim (step 9-2)
PEACH = [1.00, 0.80, 0.66, 1.0]  # belly / horns / chin / claws
PEACH_DARK = [0.91, 0.69, 0.51, 1.0]  # belly segments / horn rings
ORANGE = [0.98, 0.60, 0.24, 1.0]  # wings
ORANGE_DARK = [0.90, 0.47, 0.15, 1.0]  # wing ribs / fingers
WHITE = [1.00, 1.00, 1.00, 1.0]  # eye sclera / teeth / glint
DARK = [0.16, 0.20, 0.24, 1.0]  # pupils / mouth interior
AMBER = [0.93, 0.60, 0.22, 1.0]  # eye iris
MOUTH = [0.55, 0.20, 0.24, 1.0]  # mouth interior (warm dark)
TONGUE = [0.87, 0.42, 0.44, 1.0]  # mouth tongue
NOSTRIL = [0.10, 0.38, 0.36, 1.0]  # nostril dots
SHADOW = [0.07, 0.11, 0.12, 1.0]  # contact shadow (opacity per ellipse)

# -- Clips: name -> (start_frame, duration_frames, is_loop) -----------------
# Order in the file and the marker order. Durations chosen so one-shots read
# clearly and loops are long enough to breathe. The first eight are the
# required markers; the last three are the optional idle variations the player
# fires from random-gap timers (step 9-1): a blink, a look around, a tail sway.
# Each variation is a one-shot that starts and ends at the idle pose.
CLIPS = [
    ("idle", 192, True),
    ("hover", 96, True),
    ("open_mouth", 48, False),
    ("eat", 120, True),
    ("burp_success", 108, False),
    ("fail_shake", 90, False),
    ("sleep", 330, True),
    ("wake", 96, False),
    ("idle_blink", 24, False),
    ("idle_look", 48, False),
    ("idle_tail", 54, False),
]
MARKER_NAMES = [c[0] for c in CLIPS]
REQUIRED_MARKER_NAMES = MARKER_NAMES[:8]

# Clip start frames, computed once.
CLIP_START = {}
_acc = 0
for _name, _dur, _loop in CLIPS:
    CLIP_START[_name] = _acc
    _acc += _dur
TOTAL_FRAMES = _acc
del _acc

# The idle pose: every one-shot starts and ends here, and the idle loop
# breathes around it. Neutral values.
IDLE_POSE = {
    "body_sy": 1.0,
    "body_sx": 1.0,
    "body_dx": 0.0,
    "body_dy": 0.0,
    "body_rot": 0.0,
    "head_dy": 0.0,
    "head_rot": 0.0,
    "jaw": 0.0,
    "eyelid": 0.0,
    "tail_rot": 0.0,
    "wing_back": 0.0,
    "wing_front": 0.0,
    "arm_rot": 0.0,
    "pupil_dx": 0.0,
}


def smoothstep(x):
    x = 0.0 if x < 0.0 else (1.0 if x > 1.0 else x)
    return x * x * (3.0 - 2.0 * x)


def curve(points):
    """An easing curve over local time 0..1 from (t, value) control points.

    Interpolates with smoothstep between consecutive points and clamps outside
    the first/last. ``points`` must be sorted by ``t``.
    """
    pts = sorted(points)

    def f(t):
        if t <= pts[0][0]:
            return pts[0][1]
        if t >= pts[-1][0]:
            return pts[-1][1]
        for (t0, v0), (t1, v1) in zip(pts, pts[1:]):
            if t0 <= t <= t1:
                u = smoothstep((t - t0) / (t1 - t0)) if t1 > t0 else 0.0
                return v0 + (v1 - v0) * u
        return pts[-1][1]

    return f


def pose_from(curves, t):
    """Evaluate a dict of curves at local time ``t`` -> a pose dict."""
    return {name: fn(t) for name, fn in curves.items()}

# -- Per-clip motion curves --------------------------------------------------
# Each clip returns a dict of curves keyed by the pose parameter names. Local
# time t runs 0..1 across the clip. Loops make first == last; one-shots start
# and end at IDLE_POSE. Anticipation (a small counter-move first), overshoot
# (past the target then settle) and follow-through (tail/wings lag) are baked
# into the control points.

def _idle():
    # One breath cycle (3.2 s). The tail and wings sway a beat behind the body
    # (follow-through) and the pupils drift. Everything closes. Blinks are NOT
    # baked in here: the player fires the idle_blink variation from a random
    # 2.5-6 s timer (step 9-1), so the idle loop stays eyes-open.
    return {
        "body_sy": curve([(0, 1.0), (0.5, 1.018), (1.0, 1.0)]),
        "body_sx": curve([(0, 1.0), (0.5, 0.991), (1.0, 1.0)]),
        "head_dy": curve([(0, 0.0), (0.5, 1.6), (1.0, 0.0)]),
        "tail_rot": curve([(0, 0.0), (0.28, 4.0), (0.62, -4.0), (0.85, 1.5), (1.0, 0.0)]),
        "wing_back": curve([(0, 0.0), (0.30, 3.0), (0.64, -3.0), (1.0, 0.0)]),
        "wing_front": curve([(0, 0.0), (0.34, 2.0), (0.68, -2.0), (1.0, 0.0)]),
        "pupil_dx": curve([(0, 0.0), (0.4, 1.5), (0.7, -1.5), (1.0, 0.0)]),
    }


def _hover():
    # Sustained anticipation: mouth open with a quick pulse, a forward lean and
    # an excited bob. The wings flap a beat behind the body. Closes on the
    # mouth-open hover pose.
    return {
        "jaw": curve([(0, 0.65), (0.25, 0.85), (0.5, 0.6), (0.75, 0.85), (1.0, 0.65)]),
        "body_sy": curve([(0, 1.0), (0.25, 1.05), (0.5, 0.98), (0.75, 1.05), (1.0, 1.0)]),
        "body_sx": curve([(0, 1.0), (0.25, 0.976), (0.5, 1.02), (0.75, 0.976), (1.0, 1.0)]),
        "body_rot": curve([(0, 2.0), (0.5, 3.5), (1.0, 2.0)]),
        "head_dy": curve([(0, 0.0), (0.25, 2.0), (0.5, -1.0), (0.75, 2.0), (1.0, 0.0)]),
        "tail_rot": curve([(0, 3.0), (0.3, 8.0), (0.6, -6.0), (1.0, 3.0)]),
        "wing_back": curve([(0, 4.0), (0.28, 14.0), (0.58, -8.0), (0.82, 10.0), (1.0, 4.0)]),
        "wing_front": curve([(0, 2.0), (0.32, 10.0), (0.62, -6.0), (1.0, 2.0)]),
        "arm_rot": curve([(0, 0.0), (0.5, -6.0), (1.0, 0.0)]),
    }


def _open_mouth():
    # One-shot from idle: the mouth pops open with a touch of overshoot, then
    # everything settles back to idle. The body anticipation (a crouch before
    # the mouth opens) is NOT baked in here: the player drives it as a
    # whole-frame transform on hover entry (step 9-1), so the body stays at
    # scale 1.0 and the two never double up.
    return {
        "head_dy": curve([(0, 0.0), (0.18, -2.0), (0.45, 3.0), (0.7, 0.0), (1.0, 0.0)]),
        "jaw": curve([(0, 0.0), (0.2, 0.05), (0.45, 1.0), (0.58, 0.82), (0.72, 0.9), (1.0, 0.0)]),
        "tail_rot": curve([(0, 0.0), (0.3, -5.0), (0.6, 3.0), (1.0, 0.0)]),
        "wing_back": curve([(0, 0.0), (0.35, -8.0), (0.65, 5.0), (1.0, 0.0)]),
        "wing_front": curve([(0, 0.0), (0.4, -6.0), (0.7, 4.0), (1.0, 0.0)]),
        "eyelid": curve([(0, 0.0), (0.45, 0.0), (0.5, 0.4), (0.56, 0.0), (1.0, 0.0)]),
    }


def _eat():
    # Continuous chew: the jaw works through several bites, the body pulses
    # with each chew and the head bobs. A periodic wave with an integer number
    # of half-cycles, so the first and last control values match and the loop
    # closes.
    cycles = 4
    n = 2 * cycles  # half-cycles: open/close per chew
    jaw_pts, sy_pts, head_pts = [], [], []
    for k in range(n + 1):
        t = k / n
        odd = k % 2 == 1  # odd: jaw open, body puffed, head up
        jaw_pts.append((t, 0.8 if odd else 0.3))
        sy_pts.append((t, 1.03 if odd else 1.0))
        head_pts.append((t, 1.5 if odd else 0.0))
    return {
        "jaw": curve(jaw_pts),
        "body_sy": curve(sy_pts),
        "body_sx": curve([(t, 2.0 - v) for (t, v) in sy_pts]),
        "head_dy": curve(head_pts),
        "tail_rot": curve([(0, 0.0), (0.25, 5.0), (0.5, -5.0), (0.75, 5.0), (1.0, 0.0)]),
        "wing_back": curve([(0, 2.0), (0.25, 7.0), (0.5, -7.0), (0.75, 7.0), (1.0, 2.0)]),
        "wing_front": curve([(0, 1.0), (0.25, 5.0), (0.5, -5.0), (0.75, 5.0), (1.0, 1.0)]),
        "eyelid": curve([(0, 0.15), (0.5, 0.0), (1.0, 0.15)]),  # eyes mostly shut while eating
    }


def _burp_success():
    # One-shot from idle: crouch (anticipation), a big satisfied burp (body
    # expands past the target then settles, mouth wide, a little hop), then a
    # happy landing squash back to idle.
    return {
        "body_sy": curve([
            (0, 1.0), (0.14, 0.94),  # anticipation crouch
            (0.34, 1.12), (0.46, 1.06),  # burp expand + overshoot settle
            (0.58, 1.0), (0.66, 1.0),  # hop apex (dy carries it)
            (0.78, 0.93), (0.88, 1.02), (1.0, 1.0),  # landing squash + rebound
        ]),
        "body_sx": curve([
            (0, 1.0), (0.14, 1.032), (0.34, 0.948), (0.46, 0.973),
            (0.78, 1.038), (0.88, 0.99), (1.0, 1.0),
        ]),
        "body_dy": curve([
            (0, 0.0), (0.14, 4.0),  # crouch down
            (0.5, -16.0), (0.62, -14.0),  # hop up
            (0.78, 2.0), (0.88, -1.0), (1.0, 0.0),  # land
        ]),
        "jaw": curve([
            (0, 0.0), (0.14, 0.1), (0.34, 1.0), (0.5, 0.7), (0.66, 0.3), (0.8, 0.0), (1.0, 0.0),
        ]),
        "head_dy": curve([(0, 0.0), (0.34, -3.0), (0.5, 2.0), (0.78, 3.0), (1.0, 0.0)]),
        "tail_rot": curve([(0, 0.0), (0.3, 7.0), (0.55, -5.0), (0.8, 3.0), (1.0, 0.0)]),
        "wing_back": curve([(0, 0.0), (0.34, 16.0), (0.55, -10.0), (0.8, 6.0), (1.0, 0.0)]),
        "wing_front": curve([(0, 0.0), (0.38, 12.0), (0.6, -8.0), (1.0, 0.0)]),
        "arm_rot": curve([(0, 0.0), (0.4, -14.0), (0.62, 6.0), (1.0, 0.0)]),
        "eyelid": curve([(0, 0.0), (0.34, 0.0), (0.42, 0.7), (0.55, 0.0), (1.0, 0.0)]),  # happy squint
    }


def _fail_shake():
    # One-shot from idle: a head/body shake that decays, a droop, then back to
    # idle. The shake is a decaying sine sampled through control points.
    shake = []
    n = 12
    for i in range(n + 1):
        t = i / n * 0.55  # shake occupies the first ~55% of the clip
        amp = 9.0 * math.exp(-5.0 * (t / 0.55) * 2.2)
        shake.append((t, amp * math.sin(2.0 * math.pi * 3.5 * t / 0.55)))
    shake = [(t, v) for (t, v) in shake if 0.0 <= t <= 0.55]
    shake.append((0.55, 0.0))
    shake.sort()
    return {
        "body_dx": curve(shake + [(0.55, 0.0), (1.0, 0.0)]),
        "body_rot": curve([(0, 0.0), (0.12, -3.0), (0.3, 3.0), (0.5, -2.0), (0.7, 1.0), (1.0, 0.0)]),
        "body_sy": curve([(0, 1.0), (0.6, 0.95), (0.8, 0.97), (1.0, 1.0)]),  # droop then recover
        "head_dy": curve([(0, 0.0), (0.6, 4.0), (0.85, 2.0), (1.0, 0.0)]),  # head hangs
        "head_rot": curve([(0, 0.0), (0.6, 6.0), (1.0, 0.0)]),
        "jaw": curve([(0, 0.0), (0.5, 0.15), (0.75, 0.05), (1.0, 0.0)]),
        "tail_rot": curve([(0, 0.0), (0.2, -6.0), (0.45, 5.0), (0.7, -3.0), (1.0, 0.0)]),
        "wing_back": curve([(0, 0.0), (0.25, -10.0), (0.5, 8.0), (0.75, -4.0), (1.0, 0.0)]),
        "wing_front": curve([(0, 0.0), (0.3, -7.0), (0.55, 5.0), (1.0, 0.0)]),
        "eyelid": curve([(0, 0.0), (0.55, 0.5), (0.8, 0.3), (1.0, 0.0)]),  # sad half-lids
    }


def _sleep():
    # Eyes shut, a slow deep breath (5.5 s). Closes on the sleep pose.
    return {
        "body_sy": curve([(0, 1.0), (0.5, 1.03), (1.0, 1.0)]),
        "body_sx": curve([(0, 1.0), (0.5, 0.985), (1.0, 1.0)]),
        "head_dy": curve([(0, 2.0), (0.5, 3.5), (1.0, 2.0)]),  # head rests a little lower
        "head_rot": curve([(0, 4.0), (0.5, 5.0), (1.0, 4.0)]),  # dozing tilt
        "eyelid": curve([(0, 1.0), (1.0, 1.0)]),  # shut the whole time
        "jaw": curve([(0, 0.12), (0.5, 0.2), (1.0, 0.12)]),  # slack jaw
        "tail_rot": curve([(0, 0.0), (0.5, 2.0), (1.0, 0.0)]),
        "wing_back": curve([(0, 0.0), (0.5, 1.5), (1.0, 0.0)]),
        "wing_front": curve([(0, 0.0), (0.5, 1.0), (1.0, 0.0)]),
    }


def _wake():
    # One-shot from idle: a big morning stretch-yawn. Arms up, mouth wide, the
    # body stretches tall with overshoot, then settles back to idle.
    return {
        "body_sy": curve([
            (0, 1.0), (0.2, 0.96),  # gather
            (0.5, 1.09), (0.64, 1.04),  # stretch tall + overshoot
            (0.82, 1.0), (1.0, 1.0),
        ]),
        "body_sx": curve([
            (0, 1.0), (0.2, 1.02), (0.5, 0.955), (0.64, 0.98), (1.0, 1.0),
        ]),
        "body_dy": curve([(0, 0.0), (0.5, -6.0), (0.7, -2.0), (1.0, 0.0)]),
        "jaw": curve([
            (0, 0.0), (0.25, 0.2), (0.5, 1.0), (0.62, 0.85), (0.78, 0.2), (1.0, 0.0),
        ]),  # yawn
        "head_dy": curve([(0, 0.0), (0.5, -3.0), (0.75, 1.0), (1.0, 0.0)]),
        "head_rot": curve([(0, 0.0), (0.5, -4.0), (1.0, 0.0)]),  # head tips back in a yawn
        "arm_rot": curve([(0, 0.0), (0.45, -30.0), (0.62, -22.0), (0.85, 0.0), (1.0, 0.0)]),  # arms up
        "tail_rot": curve([(0, 0.0), (0.4, 6.0), (0.7, -4.0), (1.0, 0.0)]),
        "wing_back": curve([(0, 0.0), (0.45, 18.0), (0.65, -10.0), (0.85, 4.0), (1.0, 0.0)]),
        "wing_front": curve([(0, 0.0), (0.5, 14.0), (0.7, -8.0), (1.0, 0.0)]),
        "eyelid": curve([(0, 0.0), (0.15, 0.6), (0.3, 0.0), (0.55, 0.5), (0.75, 0.0), (1.0, 0.0)]),
    }


def _idle_blink():
    # A quick blink: the eyelids drop, hold a moment, and lift. The body holds
    # the idle pose; the player crossfades in and out of the breathing loop.
    return {
        "eyelid": curve([(0, 0.0), (0.3, 1.0), (0.45, 1.0), (0.7, 0.0), (1.0, 0.0)]),
    }


def _idle_look():
    # A look around: the head turns to one side, back through centre to the
    # other, then home, with a small bob; the tail follows a beat behind.
    return {
        "head_rot": curve([(0, 0.0), (0.25, -7.0), (0.5, 0.0), (0.75, 7.0), (1.0, 0.0)]),
        "head_dy": curve([(0, 0.0), (0.25, 1.0), (0.5, 0.0), (0.75, 1.0), (1.0, 0.0)]),
        "tail_rot": curve([(0, 0.0), (0.3, 3.0), (0.55, -3.0), (0.8, 1.5), (1.0, 0.0)]),
    }


def _idle_tail():
    # A tail sway: the tail wags through a decaying oscillation while the body
    # stays put and a little wing lift rides along. Ends at the idle pose.
    return {
        "tail_rot": curve([(0, 0.0), (0.2, 9.0), (0.4, -7.0), (0.6, 5.0), (0.8, -3.0), (1.0, 0.0)]),
        "wing_back": curve([(0, 0.0), (0.25, 4.0), (0.5, -3.0), (0.75, 2.0), (1.0, 0.0)]),
        "body_rot": curve([(0, 0.0), (0.3, 1.5), (0.6, -1.0), (1.0, 0.0)]),
    }


CLIP_MOTION = {
    "idle": _idle,
    "hover": _hover,
    "open_mouth": _open_mouth,
    "eat": _eat,
    "burp_success": _burp_success,
    "fail_shake": _fail_shake,
    "sleep": _sleep,
    "wake": _wake,
    "idle_blink": _idle_blink,
    "idle_look": _idle_look,
    "idle_tail": _idle_tail,
}


# -- Motion sampling ---------------------------------------------------------
# Precompute the pose at every frame of the timeline by evaluating the clip's
# curves at the frame's local time. Loops and one-shots are handled by their
# curves; the result is a list of pose dicts indexed by global frame.

def _clip_at(frame):
    """(clip_name, local_t, duration) for a global frame."""
    for name, dur, _loop in CLIPS:
        start = CLIP_START[name]
        if start <= frame < start + dur:
            return name, (frame - start) / dur, dur
    # The very last frame belongs to the final clip's end.
    name, dur, _loop = CLIPS[-1]
    return name, 1.0, dur


def sample_motion():
    """Pose dicts for frames 0..TOTAL_FRAMES-1 (and one extra closing frame)."""
    motion_fn = {name: CLIP_MOTION[name]() for name in MARKER_NAMES}
    poses = []
    for frame in range(TOTAL_FRAMES + 1):
        name, t, _dur = _clip_at(min(frame, TOTAL_FRAMES - 1))
        if frame == TOTAL_FRAMES:
            name, t, _dur = CLIPS[-1][0], 1.0, CLIPS[-1][1]
        # Start from the idle pose so every clip defines every parameter; a
        # clip's curves override the ones it animates.
        pose = dict(IDLE_POSE)
        pose.update(pose_from(motion_fn[name], t))
        poses.append(pose)
    return poses


# -- Lottie geometry ---------------------------------------------------------
# All coordinates are in the 512x512 canvas. A layer's ``ks`` transform places
# its anchor at ``p``; child layers position in their parent's layer space.

def _val(k, animated=False):
    """A Lottie property value: static ``k`` or an animated keyframe list."""
    if animated:
        return {"a": 1, "k": k}
    return {"a": 0, "k": k}


def _static(v):
    return {"a": 0, "k": v}


def _keyframes(samples, eps=1e-4):
    """Build a Lottie keyframe list from (frame, value) samples.

    ``value`` is a scalar or a list. Consecutive samples within ``eps`` collapse
    (the last one before a change is kept), so static stretches stay tiny. Each
    keyframe carries a gentle ease-in-out tangent.

    A multi-frame static stretch keeps BOTH its first and its last sample: the
    value then holds across the whole stretch instead of interpolating from the
    first sample toward the next change. Keeping only the first sample let the
    next clip's opening value bleed back across a clip boundary (the idle mouth
    opened toward the hover value); keeping the last sample holds it.
    """
    keys = []
    first = None  # (frame, value) — the first sample of the current run
    last = None   # (frame, value) — the most recent sample of the current run
    for frame, value in samples:
        if first is None:
            first = last = (frame, value)
            keys.append(first)
            continue
        lv = first[1]
        same = (
            abs(value - lv) < eps
            if isinstance(value, (int, float))
            else all(abs(a - b) < eps for a, b in zip(value, lv))
        )
        if same:
            last = (frame, value)
            continue
        # The run ended. Keep its last sample too when it spanned more than one
        # frame, so the value holds until the end of the run.
        if last != first:
            keys.append(last)
        keys.append((frame, value))
        first = last = (frame, value)
    if last is not None and (not keys or last != keys[-1]):
        keys.append(last)
    out = []
    n = len(keys)
    for i, (frame, value) in enumerate(keys):
        kf = {"t": frame, "s": value if isinstance(value, list) else [value]}
        if i < n - 1:
            kf["i"] = {"x": [0.6], "y": [1.0]}
            kf["o"] = {"x": [0.4], "y": [0.0]}
        out.append(kf)
    return out


def _animated_track(poses, getter, eps=1e-4):
    """Sample ``getter(pose)`` over every frame into a keyframe list."""
    samples = [(f, getter(p)) for f, p in enumerate(poses)]
    return _keyframes(samples, eps)


def _ellipse(size, pos=(0, 0)):
    return {"ty": "el", "nm": "el", "d": 1, "s": _static(list(size)), "p": _static(list(pos) + [0])}


def _rect(size, pos=(0, 0), radius=0):
    return {
        "ty": "rc", "nm": "rc", "d": 1, "s": _static(list(size)),
        "p": _static(list(pos) + [0]), "r": _static(radius),
    }


def _fill(color, opacity=100):
    return {"ty": "fl", "nm": "fl", "c": _static(list(color)), "o": _static(opacity), "r": 1}


def _path(vertices, closed=True, tangents=None):
    """A bezier path shape. ``tangents`` optional (i, o) lists default to 0."""
    n = len(vertices)
    if tangents is None:
        ti = [[0.0, 0.0] for _ in range(n)]
        to = [[0.0, 0.0] for _ in range(n)]
    else:
        ti, to = tangents
    return {
        "ty": "sh", "nm": "sh", "ks": _static({
            "i": ti, "o": to, "v": [list(v) for v in vertices], "c": closed,
        }),
    }


def _group(items, tr=None, nm="g"):
    return {"ty": "gr", "nm": nm, "it": items + ([tr] if tr else [])}


def _prop(v):
    """A Lottie property: a static value or an animated keyframe list.

    A keyframe list is a non-empty list whose first element is a dict (the
    ``{"t": ..., "s": ...}`` objects ``_keyframes`` builds). Anything else is
    static; tuples become lists.
    """
    if isinstance(v, list) and v and isinstance(v[0], dict):
        return {"a": 1, "k": v}
    if isinstance(v, tuple):
        return {"a": 0, "k": list(v)}
    return {"a": 0, "k": v}


def _tr(p=(0, 0), a=(0, 0), s=(100, 100), r=0, o=100):
    """A group transform operator. ``p``/``s``/``r`` may be keyframe lists.

    Group transforms use 2D position/anchor/scale, matching the test Lottie.
    """
    return {
        "ty": "tr", "nm": "tr",
        "p": _prop(p), "a": _prop(a), "s": _prop(s), "r": _prop(r), "o": _prop(o),
    }


# -- Character geometry (world coordinates, 512x512, y down) -----------------
# The dragon fills the canvas with its feet near the bottom, so the overlay can
# draw the frame bottom-anchored like the sprite. Child layers position in their
# parent's layer space; the helpers below convert a world point to the layer
# space of a parent that sits at its base transform.
BODY_CX, BODY_CY = 256.0, 370.0  # body ellipse centre
BODY_RX, BODY_RY = 125.0, 115.0  # body half extents
BODY_BOTTOM = BODY_CY + BODY_RY  # 485, the body's bottom anchor (feet)
HEAD_CX, HEAD_CY = 256.0, 200.0  # head centre
HEAD_RX, HEAD_RY = 110.0, 105.0  # head half extents
HEAD_BOTTOM = HEAD_CY + HEAD_RY  # 305, the head's neck anchor

# Body layer-space position of a world point (body base transform: q + (256,370)).
def _wb(wx, wy):
    return (wx - BODY_CX, wy - BODY_CY)


# Head layer-space position of a world point (head base: world q + (256,200)).
def _wh(wx, wy):
    return (wx - HEAD_CX, wy - HEAD_CY)


def _layer(ind, name, parent, shapes, ks, ip=0):
    """A shape layer. ``ks`` is the transform dict; ``parent`` is the parent ind."""
    layer = {
        "ddd": 0, "ind": ind, "ty": 4, "nm": name, "sr": 1,
        "ks": ks, "ao": 0, "shapes": shapes,
        "ip": ip, "op": TOTAL_FRAMES + 1, "st": 0, "bm": 0,
    }
    if parent is not None:
        layer["parent"] = parent
    return layer


def _ks(p=None, a=(0, 0), s=(100, 100), r=0, o=100):
    """A layer transform. ``p``/``s``/``r`` may be keyframe lists (animated).

    Layer transforms use 3D position/anchor/scale, matching the test Lottie.
    """
    def p3(v, fill):
        if isinstance(v, list) and v and isinstance(v[0], dict):
            return _prop(v)  # animated keyframe list; getter supplies the dims
        if isinstance(v, tuple):
            return _prop((v[0], v[1], fill))
        return _prop(v)

    return {
        "o": _prop(o),
        "r": _prop(r),
        "p": p3(p if p is not None else (0, 0), 0),
        "a": p3(a, 0),
        "s": p3(s, 100),
    }


def build_layers(poses):
    """Build the 11 parented shape layers from the sampled poses."""
    n = len(poses)

    def trk(getter, eps=1e-4):
        return _animated_track(poses, getter, eps)

    # -- body (root): breathing scale, bob, shake, rotation.
    body_p = trk(lambda p: [BODY_CX + p["body_dx"], BODY_BOTTOM + p["body_dy"], 0.0])
    body_s = trk(lambda p: [100.0 * p["body_sx"], 100.0 * p["body_sy"], 100.0])
    body_r = trk(lambda p: [p["body_rot"]])
    # Step 9-2: a darker teal rim inside the body ellipse reads as shading
    # around the belly plate; peach toe bumps peek below the body silhouette.
    body_shapes = [
        _group([
            _ellipse((220, 124), (0, 42)),
            _fill(TEAL_SHADE),
            _tr(),
        ], nm="body_shade"),
        # A shade band across the top of the body separates the head from the
        # body; the head ellipse covers most of it, leaving a neck shadow.
        _group([
            _ellipse((200, 40), (0, -60)),
            _fill(TEAL_SHADE),
            _tr(),
        ], nm="neck_shade"),
        _group([
            _ellipse((2 * BODY_RX, 2 * BODY_RY)),
            _fill(TEAL),
            _tr(),
        ], nm="body"),
        _group([
            _ellipse((16, 10), (-16, 109)),
            _ellipse((16, 10), (16, 109)),
            _fill(PEACH),
            _tr(),
        ], nm="toes"),
    ]
    body = _layer(1, "body", None, body_shapes,
                  _ks(p=body_p, a=(0, BODY_RY), s=body_s, r=body_r))

    # -- tail (child of body): a curved path anchored at its base (inside the
    # body so it reads as attached), sweeping up-left, sways with lag.
    tail_base = _wb(205, 445)
    tail_path = _path([
        (0, -14), (-40, -16), (-82, -26), (-112, -46), (-122, -66), (-104, -72),
        (-66, -52), (-24, -30),
    ], tangents=(
        [[0, 0], [-14, -2], [-16, -4], [-14, -10], [-8, -12], [-2, -4], [-14, -4], [-6, -2]],
        [[5, 1], [-14, 0], [-16, -4], [-10, -12], [-2, -6], [-14, -2], [-10, -2], [0, 0]],
    ))
    tail_r = trk(lambda p: [p["tail_rot"]])
    tail = _layer(3, "tail", 1, [
        _group([tail_path, _fill(TEAL_DARK), _tr()], nm="tail"),
    ], _ks(p=tail_base, a=(0, 0), r=tail_r))

    # -- belly (child of body): peach ellipse on the front with segment
    # grooves (step 9-2): darker peach bars across the plate, on top of it.
    belly = _layer(5, "belly", 1, [
        _group([
            _rect((110, 6), (0, -22), 3),
            _rect((130, 6), (0, 0), 3),
            _rect((110, 6), (0, 22), 3),
            _fill(PEACH_DARK),
            _tr(),
        ], nm="belly_segments"),
        _group([_ellipse((150, 138)), _fill(PEACH), _tr()], nm="belly"),
    ], _ks(p=_wb(256, 402), a=(0, 0)))

    # -- arm (child of body): two groups, each rotating at its own shoulder.
    # Step 9-2: peach claws peek below each hand.
    arm_l_shoulder = _wb(150, 360)
    arm_r_shoulder = _wb(362, 360)
    arm_l_r = trk(lambda p: [-p["arm_rot"]])
    arm_r_r = trk(lambda p: [p["arm_rot"]])

    def arm_group(side, shoulder, rot):
        return _group([
            _group([
                _ellipse((9, 12), (-11, 52)),
                _ellipse((9, 12), (0, 55)),
                _ellipse((9, 12), (11, 52)),
                _fill(PEACH),
                _tr(),
            ], nm="claws"),
            _group([_ellipse((44, 62), (0, 28)), _fill(TEAL_SHADE), _tr()], nm="arm"),
            _tr(p=shoulder, r=rot),
        ], nm=f"arm_{'l' if side < 0 else 'r'}")

    arm = _layer(6, "arm", 1, [
        arm_group(-1, arm_l_shoulder, arm_l_r),
        arm_group(1, arm_r_shoulder, arm_r_r),
    ], _ks(p=(0, 0), a=(0, 0)))

    # -- wings (children of body): membrane plus finger bones on top of it.
    def wing_bones(tips):
        bones = []
        for tx, ty in tips:
            bones.append(_path([(-2.5, 0), (2.5, 0), (tx + 2.5, ty), (tx - 2.5, ty)]))
        return _group(bones + [_fill(ORANGE_DARK), _tr()], nm="wing_bones")

    wb_shoulder = _wb(198, 282)
    wb_path = _path([
        (0, 0), (-36, -42), (-84, -70), (-115, -60), (-100, -24), (-62, 3), (-24, 10),
    ], tangents=(
        [[0, 0], [-10, -17], [-19, -10], [-7, 10], [-2, 7], [-14, 5], [-5, 2]],
        [[5, 2], [-7, -17], [-17, -12], [-5, 12], [0, 5], [-12, 3], [0, 0]],
    ))
    wb_r = trk(lambda p: [p["wing_back"]])
    back_wing = _layer(4, "back_wing", 1, [
        wing_bones([(-32, -38), (-78, -62), (-100, -50)]),
        _group([wb_path, _fill(ORANGE), _tr()], nm="wing"),
    ], _ks(p=wb_shoulder, a=(0, 0), r=wb_r))

    wf_shoulder = _wb(314, 282)
    wf_path = _path([
        (0, 0), (36, -42), (84, -70), (115, -60), (100, -24), (62, 3), (24, 10),
    ], tangents=(
        [[0, 0], [10, -17], [19, -10], [7, 10], [2, 7], [14, 5], [5, 2]],
        [[-5, -2], [7, -17], [17, -12], [5, 12], [0, 5], [12, 3], [0, 0]],
    ))
    wf_r = trk(lambda p: [-p["wing_front"]])
    front_wing = _layer(7, "front_wing", 1, [
        wing_bones([(32, -38), (78, -62), (100, -50)]),
        _group([wf_path, _fill(ORANGE), _tr()], nm="wing"),
    ], _ks(p=wf_shoulder, a=(0, 0), r=wf_r))

    # -- head (child of body): bobs and tilts around the neck.
    head_p = trk(lambda p: [0.0, -65.0 - p["head_dy"], 0.0])
    head_r = trk(lambda p: [p["head_rot"]])
    # Step 9-2: nostril dots on top of the head, a ridge of spikes peeking
    # above the head silhouette (drawn under the head ellipse).
    head_shapes = [
        _group([
            _ellipse((10, 6), (-16, 44)),
            _ellipse((10, 6), (16, 44)),
            _fill(NOSTRIL),
            _tr(),
        ], nm="nostrils"),
        _group([_ellipse((2 * HEAD_RX, 2 * HEAD_RY)), _fill(TEAL), _tr()], nm="head"),
        _group([
            _path([(-28, -94), (-12, -94), (-20, -114)]),
            _path([(-4, -100), (12, -100), (4, -122)]),
            _path([(20, -94), (36, -94), (28, -114)]),
            _fill(TEAL),
            _tr(),
        ], nm="ridge"),
    ]
    head = _layer(2, "head", 1, head_shapes,
                  _ks(p=head_p, a=(0, HEAD_RY), r=head_r))

    # -- jaw (child of head): mouth interior opens, chin drops. Step 9-2 adds
    # upper teeth and a tongue. They scale with a threshold on the jaw so a
    # closed mouth is a clean dark line: the teeth and tongue collapse to
    # zero height until the mouth is open. The threshold (0.35) sits above the
    # eat clip's closed-jaw value (0.3) so the chew loop still closes exactly.
    mouth_y = _wh(256, 258)[1]  # mouth line in head space
    mouth_sy = trk(lambda p: [100.0, 100.0 * (0.16 + 0.84 * p["jaw"])])
    open_sy = trk(lambda p: [100.0, 100.0 * max(0.0, (p["jaw"] - 0.35) / 0.65)])
    chin_dy = trk(lambda p: [0.0, 18.0 * p["jaw"]])
    jaw = _layer(8, "jaw", 2, [
        _group([
            _path([(-20, 0), (-6, 0), (-13, 11)]),
            _path([(4, 0), (18, 0), (11, 11)]),
            _fill(WHITE),
            _tr(a=(0, 0), s=open_sy),
        ], nm="teeth"),
        _group([
            _ellipse((44, 20), (0, 32)),
            _fill(TONGUE),
            _tr(a=(0, 0), s=open_sy),
        ], nm="tongue"),
        # Mouth interior: dark ellipse anchored at the top, opens downward.
        _group([
            _ellipse((66, 46), (0, 23)),
            _fill(MOUTH),
            _tr(a=(0, 0), s=mouth_sy),
        ], nm="mouth"),
        # Chin: a peach rounded shape below the mouth, drops when open.
        _group([
            _ellipse((58, 28), (0, 0)),
            _fill(PEACH),
            _tr(p=chin_dy),
        ], nm="chin"),
    ], _ks(p=(0.0, mouth_y), a=(0, 0)))

    # -- eyes (child of head): two big eyes. Lottie paints earlier items on
    # top, so the stack is glint, pupil, iris, sclera (sclera at the bottom).
    # Each coloured part is its own subgroup so the fills do not accumulate.
    def eye_group(side):
        cx = _wh(256 + side * 48, 185)[0]
        cy = _wh(256, 185)[1]
        return _group([
            _group([_ellipse((11, 11), (cx + side * 10, cy - 9)), _fill(WHITE), _tr()], nm="glint"),
            _group([_ellipse((22, 26), (cx + side * 5, cy + 4)), _fill(DARK), _tr()], nm="pupil"),
            _group([_ellipse((44, 50), (cx + side * 4, cy + 2)), _fill(AMBER), _tr()], nm="iris"),
            _group([_ellipse((68, 76), (cx, cy)), _fill(WHITE), _tr()], nm="sclera"),
            _tr(),
        ], nm=f"eye_{'l' if side < 0 else 'r'}")

    eyes = _layer(9, "eyes", 2, [eye_group(-1), eye_group(1)], _ks(p=(0, 0)))

    # -- eyelids (child of head): teal covers that scale down over the eyes.
    def lid_group(side):
        cx = _wh(256 + side * 48, 185)[0]
        top = _wh(256, 185 - 35)[1]  # top of the eye
        sy = trk(lambda p, s=side: [100.0, 100.0 * p["eyelid"]])
        return _group([
            _ellipse((72, 82), (0, 38)),
            _fill(TEAL),
            _tr(p=(cx, top), a=(0, 0), s=sy),
        ], nm=f"lid_{'l' if side < 0 else 'r'}")

    eyelids = _layer(10, "eyelids", 2, [lid_group(-1), lid_group(1)], _ks(p=(0, 0)))

    # -- horns (child of head): two curved peach horns with darker rings,
    # static relative to the head (step 9-2). Wider and longer than the first
    # pass so they read as dragon horns, not ears.
    def horn(side):
        base = _wh(256 + side * 52, 108)
        path = _path([
            (-22, 0), (22, 0), (17, -32), (8, -62), (-10, -36),
        ], tangents=(
            [[0, 0], [0, 0], [-3, -13], [-5, -9], [-4, -9]],
            [[0, 0], [0, -13], [2, -13], [-3, -7], [-4, -7]],
        ))
        rings = _group([
            _ellipse((30, 6), (1, -18)),
            _ellipse((20, 6), (2, -36)),
            _fill(PEACH_DARK),
            _tr(),
        ], nm="horn_rings")
        return _group([
            rings,
            _group([path, _fill(PEACH), _tr()], nm="horn"),
            _tr(p=base, r=side * 22),
        ], nm=f"horn_{'l' if side < 0 else 'r'}")

    horns = _layer(11, "horns", 2, [horn(-1), horn(1)], _ks(p=(0, 0)))

    # -- shadow (root, unparented): a soft contact shadow under the feet.
    # Two stacked translucent ellipses stand in for a radial gradient (the
    # runtime draws none). Static: it stays on the ground while the body moves.
    shadow = _layer(12, "shadow", None, [
        _group([_ellipse((230, 26)), _fill(SHADOW, 10), _tr()], nm="shadow_outer"),
        _group([_ellipse((150, 16)), _fill(SHADOW, 13), _tr()], nm="shadow_core"),
    ], _ks(p=(256, 492, 0), a=(0, 0)))

    # Draw order (top first): eyelids, eyes, jaw, head, horns, front wing,
    # arm, belly, body, tail, back wing, shadow.
    return [eyelids, eyes, jaw, head, horns, front_wing, arm, belly, body, tail, back_wing, shadow]


# -- Markers ------------------------------------------------------------------
def build_markers():
    """One marker per clip: ``tm`` start frame, ``cm`` name, ``dr`` duration."""
    return [
        {"tm": CLIP_START[name], "cm": name, "dr": dur}
        for (name, dur, _loop) in CLIPS
    ]


def build():
    poses = sample_motion()
    doc = {
        "v": "5.7.4",
        "fr": FPS,
        "ip": 0,
        "op": TOTAL_FRAMES + 1,
        "w": W,
        "h": H,
        "nm": "draky",
        "ddd": 0,
        "markers": build_markers(),
        "layers": build_layers(poses),
    }
    return doc, poses


# -- Self-checks --------------------------------------------------------------
def verify(doc, poses):
    """Assert the invariants the Rust player relies on, before writing."""
    names = [m["cm"] for m in doc["markers"]]
    assert names == MARKER_NAMES, f"marker names/order wrong: {names}"

    # Loop closure and one-shot idle anchoring are properties of the motion
    # curves at local time 0 and 1. The clips share timeline boundaries (a
    # loop's t=1 frame is the next clip's t=0 frame), so the sampled pose list
    # cannot show a loop's closing pose; evaluate the curves directly.
    for name, dur, loop in CLIPS:
        curves = CLIP_MOTION[name]()
        first = dict(IDLE_POSE)
        first.update(pose_from(curves, 0.0))
        last = dict(IDLE_POSE)
        last.update(pose_from(curves, 1.0))
        if loop:
            for key in IDLE_POSE:
                assert abs(first[key] - last[key]) < 1e-3, (
                    f"loop {name} does not close on {key}: "
                    f"{first[key]} != {last[key]}"
                )
        else:
            # One-shots start and end at the idle pose.
            for key in IDLE_POSE:
                assert abs(first[key] - IDLE_POSE[key]) < 1e-3, (
                    f"one-shot {name} does not start at idle on {key}: "
                    f"{first[key]} != {IDLE_POSE[key]}"
                )
                assert abs(last[key] - IDLE_POSE[key]) < 1e-3, (
                    f"one-shot {name} does not end at idle on {key}: "
                    f"{last[key]} != {IDLE_POSE[key]}"
                )

    # Every layer is parented to an existing layer (body is the root).
    inds = {layer["ind"] for layer in doc["layers"]}
    for layer in doc["layers"]:
        parent = layer.get("parent")
        if parent is not None:
            assert parent in inds, f"layer {layer['nm']} has a missing parent"
    assert len(doc["layers"]) == 12, f"expected 12 layers, got {len(doc['layers'])}"

    # No forbidden features: no expressions, images or text layers.
    raw = json.dumps(doc)
    for banned in ('"ty": 2', '"ty": 5', '"x": "'):
        assert banned not in raw, f"forbidden feature {banned} in output"


def main():
    doc, poses = build()
    verify(doc, poses)
    out_dir = os.path.join(
        os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
        "apps", "draction-native", "assets", "draky-lottie",
    )
    os.makedirs(out_dir, exist_ok=True)
    out_path = os.path.join(out_dir, "draky.json")
    with open(out_path, "w") as fh:
        json.dump(doc, fh, separators=(",", ":"))
    size = os.path.getsize(out_path)
    print(
        f"PASS: wrote {out_path}\n"
        f"  {TOTAL_FRAMES + 1} frames @ {FPS} fps, {W}x{H}, "
        f"{len(doc['layers'])} layers, {len(doc['markers'])} markers, "
        f"{size / 1024:.0f} KiB"
    )
    for name, dur, loop in CLIPS:
        kind = "loop" if loop else "one-shot"
        print(f"  marker {name:<13} frames {CLIP_START[name]:>4}..{CLIP_START[name] + dur:<4} ({kind})")


if __name__ == "__main__":
    main()
