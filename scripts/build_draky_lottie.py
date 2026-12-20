#!/usr/bin/env python3
"""Build a polished 3/4-view Draky Lottie animation.

Generates a Bodymovin v5.7.4 Lottie JSON (512x512, 60 fps, transparent
background) modeled after the real Draky sprite in
``apps/draction-native/assets/draky/r0_c0.png``:

* 3/4-view baby teal dragon with snout, cheek frills, 3-tuft crest ridge,
  curved ringed peach horns, amber eyes with double catchlights, tiny peeking
  fang, scalloped orange bat wing with teal leading-edge arm, curly spiked
  tail with peach underside, curved segmented peach belly, and grounded feet
  with peach claws.
* Flat cel-shaded vector fills only (no gradients, no expressions, no images,
  no audio, no layer effects) — 100% compatible with dotlottie-rs / ThorVG.
* All 8 required markers + 3 optional idle variation markers:
    idle, hover, open_mouth, eat, burp_success, fail_shake, sleep, wake,
    idle_blink, idle_look, idle_tail
* Smooth easing curves with anticipation, squash & stretch, overshoot, and
  follow-through (wings, tail, crest, arms, ears/head lag behind the body).

Usage:
    python3 scripts/build_draky_lottie.py [output_path]

Default output: ``target/draky-candidate.json`` (safe preview path).
Pass ``apps/draction-native/assets/draky-lottie/draky.json`` to update the
built-in asset.
"""

import json
import math
import os
import sys

# -- Canvas ------------------------------------------------------------------
FPS = 60
W = 512
H = 512
SAMPLE = 2  # frames between motion samples

# -- Palette (0..1 RGBA, flat cel-shaded colors inspired by r0_c0.png) -------
TEAL = [0.16, 0.72, 0.67, 1.0]         # primary dragon teal
TEAL_BRIGHT = [0.30, 0.83, 0.78, 1.0]  # soft top cel highlight
TEAL_MID = [0.13, 0.61, 0.57, 1.0]     # subtle mid shadow
TEAL_DARK = [0.10, 0.50, 0.47, 1.0]    # deep shadow / far limbs / spikes
TEAL_DEEP = [0.07, 0.36, 0.34, 1.0]    # nostril / crevice / crease
TEAL_RIM = [0.46, 0.91, 0.86, 1.0]     # crisp subtle rim highlight

PEACH = [1.00, 0.80, 0.64, 1.0]        # belly / horns / jaw / claws
PEACH_LIGHT = [1.00, 0.89, 0.79, 1.0]  # horn / claw / belly highlight
PEACH_SHADE = [0.92, 0.68, 0.50, 1.0]  # belly side shade / underside
PEACH_GROOVE = [0.83, 0.56, 0.38, 1.0] # belly segments / horn rings

ORANGE = [0.96, 0.55, 0.22, 1.0]       # wing membrane
ORANGE_LIGHT = [0.99, 0.68, 0.34, 1.0] # wing upper membrane accent
ORANGE_DARK = [0.82, 0.39, 0.12, 1.0]  # wing bone ribs & deep fold

WHITE = [1.00, 1.00, 1.00, 1.0]        # eye sclera / tooth / catchlights
SCLERA_SHADE = [0.86, 0.90, 0.92, 1.0] # subtle upper eyelid shadow on sclera
AMBER = [0.88, 0.54, 0.18, 1.0]        # iris base
AMBER_LIGHT = [0.96, 0.73, 0.31, 1.0]  # iris lower golden glow
DARK = [0.13, 0.16, 0.20, 1.0]         # pupil / eyelid crease
DARK_SOFT = [0.18, 0.26, 0.28, 1.0]    # gentle closed-eye smile stroke

MOUTH = [0.46, 0.15, 0.19, 1.0]        # mouth interior
MOUTH_DEEP = [0.30, 0.09, 0.12, 1.0]   # throat depth
TONGUE = [0.92, 0.42, 0.46, 1.0]       # tongue
TONGUE_LIGHT = [0.98, 0.62, 0.64, 1.0] # tongue highlight
BLUSH = [0.98, 0.55, 0.55, 1.0]        # cheek blush (used with opacity)
SHADOW = [0.06, 0.10, 0.12, 1.0]       # ground contact shadow

# -- Clips: (name, duration_frames, is_loop) ---------------------------------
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

CLIP_START = {}
_acc = 0
for _name, _dur, _loop in CLIPS:
    CLIP_START[_name] = _acc
    _acc += _dur
TOTAL_FRAMES = _acc
del _acc

# -- Neutral idle pose -------------------------------------------------------
IDLE_POSE = {
    "body_sx": 1.0,
    "body_sy": 1.0,
    "body_dx": 0.0,
    "body_dy": 0.0,
    "body_rot": 0.0,
    "head_dy": 0.0,
    "head_dx": 0.0,
    "head_rot": 0.0,
    "jaw": 0.0,          # 0 = closed (cute fang peeking), 1 = wide open
    "eyelid": 0.0,       # 0 = wide open, 1 = closed blink/sleep
    "happy_eye": 0.0,    # 0 = normal, 1 = joyful ^ ^ squint
    "sad_eye": 0.0,      # 0 = normal, 1 = droopy sad lids
    "tail_rot": 0.0,
    "wing_back": 0.0,
    "wing_front": 0.0,
    "arm_near": 0.0,
    "arm_far": 0.0,
    "pupil_dx": 0.0,
    "pupil_dy": 0.0,
    "blush": 0.0,        # extra cheek blush opacity (0..1)
    "shadow_s": 1.0,     # contact shadow scale
    "shadow_o": 1.0,     # contact shadow opacity factor
    "zzz": 0.0,          # 0..1 gentle floating sleep cycle
}


def smoothstep(x):
    x = 0.0 if x < 0.0 else (1.0 if x > 1.0 else x)
    return x * x * (3.0 - 2.0 * x)


def curve(points):
    """Smoothstep-interpolated curve over local time 0..1."""
    pts = sorted(points, key=lambda p: p[0])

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
    return {name: fn(t) for name, fn in curves.items()}


# -- Per-clip motion curves --------------------------------------------------
def _idle():
    # Gentle, living 3.2s breathing loop with subtle tail sway, wing float,
    # slight head tilt, tiny arm sway, and soft eye drift. Closes seamlessly.
    return {
        "body_sy": curve([(0.0, 1.0), (0.48, 1.024), (1.0, 1.0)]),
        "body_sx": curve([(0.0, 1.0), (0.48, 0.986), (1.0, 1.0)]),
        "head_dy": curve([(0.0, 0.0), (0.50, -3.5), (1.0, 0.0)]),
        "head_rot": curve([(0.0, 0.0), (0.35, 1.4), (0.72, -1.0), (1.0, 0.0)]),
        "tail_rot": curve([(0.0, 0.0), (0.28, 4.5), (0.62, -4.0), (0.86, 1.5), (1.0, 0.0)]),
        "wing_back": curve([(0.0, 0.0), (0.30, 3.8), (0.66, -2.5), (1.0, 0.0)]),
        "wing_front": curve([(0.0, 0.0), (0.34, 4.0), (0.68, -2.0), (1.0, 0.0)]),
        "arm_near": curve([(0.0, 0.0), (0.45, -3.0), (0.80, 1.5), (1.0, 0.0)]),
        "arm_far": curve([(0.0, 0.0), (0.50, 3.0), (1.0, 0.0)]),
        "pupil_dx": curve([(0.0, 0.0), (0.38, 1.8), (0.72, -1.2), (1.0, 0.0)]),
        "shadow_s": curve([(0.0, 1.0), (0.48, 0.98), (1.0, 1.0)]),
    }


def _hover():
    # Excited anticipation while a file hovers over Draky: leaning forward,
    # jaw eagerly open, wings fluttering energetically, tail wagging happily!
    return {
        "jaw": curve([(0.0, 0.68), (0.25, 0.88), (0.50, 0.62), (0.75, 0.88), (1.0, 0.68)]),
        "body_sy": curve([(0.0, 1.0), (0.25, 1.055), (0.50, 0.975), (0.75, 1.055), (1.0, 1.0)]),
        "body_sx": curve([(0.0, 1.0), (0.25, 0.972), (0.50, 1.022), (0.75, 0.972), (1.0, 1.0)]),
        "body_rot": curve([(0.0, 3.0), (0.50, 5.2), (1.0, 3.0)]),
        "head_dx": curve([(0.0, 5.0), (0.50, 8.0), (1.0, 5.0)]),
        "head_dy": curve([(0.0, 0.0), (0.25, -4.0), (0.50, 2.0), (0.75, -4.0), (1.0, 0.0)]),
        "head_rot": curve([(0.0, -3.5), (0.50, -6.0), (1.0, -3.5)]),
        "tail_rot": curve([(0.0, 4.0), (0.25, 11.0), (0.50, -8.0), (0.75, 11.0), (1.0, 4.0)]),
        "wing_back": curve([(0.0, 6.0), (0.25, 22.0), (0.50, -10.0), (0.75, 22.0), (1.0, 6.0)]),
        "wing_front": curve([(0.0, 8.0), (0.25, 26.0), (0.50, -6.0), (0.75, 26.0), (1.0, 8.0)]),
        "arm_near": curve([(0.0, -10.0), (0.50, -22.0), (1.0, -10.0)]),
        "arm_far": curve([(0.0, 12.0), (0.50, 24.0), (1.0, 12.0)]),
        "pupil_dx": curve([(0.0, 2.0), (0.50, 3.5), (1.0, 2.0)]),
        "pupil_dy": curve([(0.0, -2.5), (0.50, -4.0), (1.0, -2.5)]),
        "blush": curve([(0.0, 0.35), (0.50, 0.55), (1.0, 0.35)]),
    }


def _open_mouth():
    # Crisp eager snap open with overshoot, then returns to idle pose.
    return {
        "head_dy": curve([(0.0, 0.0), (0.16, 3.0), (0.40, -6.0), (0.68, -2.0), (0.90, 0.0), (1.0, 0.0)]),
        "head_rot": curve([(0.0, 0.0), (0.16, 3.0), (0.40, -7.5), (0.68, -3.5), (0.90, 0.0), (1.0, 0.0)]),
        "jaw": curve([(0.0, 0.0), (0.16, 0.05), (0.38, 1.0), (0.54, 0.84), (0.68, 0.88), (0.90, 0.0), (1.0, 0.0)]),
        "tail_rot": curve([(0.0, 0.0), (0.26, -6.0), (0.56, 6.0), (0.90, 0.0), (1.0, 0.0)]),
        "wing_back": curve([(0.0, 0.0), (0.24, -8.0), (0.48, 16.0), (0.72, 4.0), (0.92, 0.0), (1.0, 0.0)]),
        "wing_front": curve([(0.0, 0.0), (0.26, -6.0), (0.50, 18.0), (0.74, 5.0), (0.92, 0.0), (1.0, 0.0)]),
        "arm_near": curve([(0.0, 0.0), (0.40, -16.0), (0.68, -8.0), (0.92, 0.0), (1.0, 0.0)]),
        "eyelid": curve([(0.0, 0.0), (0.38, 0.0), (0.45, 0.35), (0.53, 0.0), (1.0, 0.0)]),
        "blush": curve([(0.0, 0.0), (0.42, 0.4), (0.90, 0.0), (1.0, 0.0)]),
    }


def _eat():
    # Joyful rhythmic chomping (4 chews per loop), eyes squinting happily.
    cycles = 4
    n = 2 * cycles
    jaw_pts, sy_pts, sx_pts, head_pts, rot_pts = [], [], [], [], []
    for k in range(n + 1):
        t = k / n
        odd = k % 2 == 1
        jaw_pts.append((t, 0.85 if odd else 0.18))
        sy_pts.append((t, 1.045 if odd else 0.975))
        sx_pts.append((t, 0.975 if odd else 1.022))
        head_pts.append((t, -4.0 if odd else 2.5))
        rot_pts.append((t, -2.5 if odd else 2.5))
    return {
        "jaw": curve(jaw_pts),
        "body_sy": curve(sy_pts),
        "body_sx": curve(sx_pts),
        "head_dy": curve(head_pts),
        "head_rot": curve(rot_pts),
        "tail_rot": curve([(0.0, 0.0), (0.25, 8.0), (0.50, -8.0), (0.75, 8.0), (1.0, 0.0)]),
        "wing_back": curve([(0.0, 2.0), (0.25, 11.0), (0.50, -6.0), (0.75, 11.0), (1.0, 2.0)]),
        "wing_front": curve([(0.0, 2.0), (0.25, 12.0), (0.50, -5.0), (0.75, 12.0), (1.0, 2.0)]),
        "arm_near": curve([(0.0, -8.0), (0.25, -18.0), (0.50, -6.0), (0.75, -18.0), (1.0, -8.0)]),
        "arm_far": curve([(0.0, 8.0), (0.25, 16.0), (0.50, 5.0), (0.75, 16.0), (1.0, 8.0)]),
        "happy_eye": curve([(0.0, 0.72), (0.50, 0.88), (1.0, 0.72)]),
        "blush": curve([(0.0, 0.45), (0.50, 0.65), (1.0, 0.45)]),
    }


def _burp_success():
    # Big joyful satisfied burp & hop! Crouch -> wide happy burp hop -> squash
    # land -> settle back to idle.
    return {
        "body_sy": curve([
            (0.0, 1.0), (0.14, 0.91), (0.34, 1.13), (0.48, 1.06),
            (0.60, 1.0), (0.76, 0.91), (0.87, 1.03), (1.0, 1.0),
        ]),
        "body_sx": curve([
            (0.0, 1.0), (0.14, 1.055), (0.34, 0.935), (0.48, 0.968),
            (0.60, 1.0), (0.76, 1.055), (0.87, 0.985), (1.0, 1.0),
        ]),
        "body_dy": curve([
            (0.0, 0.0), (0.14, 3.0), (0.44, -22.0), (0.58, -18.0),
            (0.76, 2.0), (0.87, -2.0), (1.0, 0.0),
        ]),
        "jaw": curve([
            (0.0, 0.0), (0.14, 0.05), (0.34, 1.0), (0.52, 0.75),
            (0.68, 0.25), (0.82, 0.0), (1.0, 0.0),
        ]),
        "head_dy": curve([(0.0, 0.0), (0.14, 4.0), (0.34, -7.0), (0.76, 4.0), (1.0, 0.0)]),
        "head_rot": curve([(0.0, 0.0), (0.14, 4.0), (0.36, -9.0), (0.72, 2.5), (1.0, 0.0)]),
        "tail_rot": curve([(0.0, 0.0), (0.28, 12.0), (0.55, -10.0), (0.80, 5.0), (1.0, 0.0)]),
        "wing_back": curve([(0.0, 0.0), (0.14, -10.0), (0.36, 28.0), (0.58, -12.0), (0.80, 8.0), (1.0, 0.0)]),
        "wing_front": curve([(0.0, 0.0), (0.16, -8.0), (0.38, 30.0), (0.60, -10.0), (0.82, 8.0), (1.0, 0.0)]),
        "arm_near": curve([(0.0, 0.0), (0.36, -28.0), (0.62, 6.0), (1.0, 0.0)]),
        "arm_far": curve([(0.0, 0.0), (0.36, 28.0), (0.62, -6.0), (1.0, 0.0)]),
        "happy_eye": curve([(0.0, 0.0), (0.28, 1.0), (0.64, 1.0), (0.84, 0.0), (1.0, 0.0)]),
        "blush": curve([(0.0, 0.0), (0.32, 0.85), (0.68, 0.70), (1.0, 0.0)]),
        "shadow_s": curve([(0.0, 1.0), (0.14, 1.05), (0.48, 0.78), (0.76, 1.05), (1.0, 1.0)]),
        "shadow_o": curve([(0.0, 1.0), (0.48, 0.62), (0.76, 1.05), (1.0, 1.0)]),
    }


def _fail_shake():
    # Damped head/body shake + sad droop, then bounces back to idle.
    shake = []
    n = 14
    for i in range(n + 1):
        t = i / n * 0.56
        amp = 11.0 * math.exp(-3.4 * (t / 0.56))
        shake.append((t, amp * math.sin(2.0 * math.pi * 3.5 * t / 0.56)))
    shake.append((0.62, 0.0))
    shake.append((1.0, 0.0))
    return {
        "body_dx": curve(shake),
        "body_rot": curve([(0.0, 0.0), (0.12, -4.0), (0.26, 4.0), (0.42, -3.0), (0.60, 1.5), (1.0, 0.0)]),
        "body_sy": curve([(0.0, 1.0), (0.58, 0.935), (0.80, 0.965), (1.0, 1.0)]),
        "body_sx": curve([(0.0, 1.0), (0.58, 1.032), (0.80, 1.015), (1.0, 1.0)]),
        "head_dy": curve([(0.0, 0.0), (0.58, 8.0), (0.82, 3.0), (1.0, 0.0)]),
        "head_rot": curve([(0.0, 0.0), (0.14, -6.0), (0.30, 6.0), (0.46, -4.0), (0.64, 7.0), (1.0, 0.0)]),
        "jaw": curve([(0.0, 0.0), (0.52, 0.14), (0.76, 0.04), (1.0, 0.0)]),
        "tail_rot": curve([(0.0, 0.0), (0.22, -10.0), (0.45, 7.0), (0.70, -6.0), (1.0, 0.0)]),
        "wing_back": curve([(0.0, 0.0), (0.22, -14.0), (0.46, 8.0), (0.72, -10.0), (1.0, 0.0)]),
        "wing_front": curve([(0.0, 0.0), (0.26, -12.0), (0.50, 6.0), (0.76, -8.0), (1.0, 0.0)]),
        "arm_near": curve([(0.0, 0.0), (0.62, 10.0), (1.0, 0.0)]),
        "sad_eye": curve([(0.0, 0.0), (0.16, 0.85), (0.70, 0.85), (1.0, 0.0)]),
    }


def _sleep():
    # Peaceful slow deep breath (5.5s), eyes gently closed, slack jaw, subtle
    # floating Zzz accent rising and fading in a clean closed loop.
    return {
        "body_sy": curve([(0.0, 1.0), (0.50, 1.036), (1.0, 1.0)]),
        "body_sx": curve([(0.0, 1.0), (0.50, 0.980), (1.0, 1.0)]),
        "head_dy": curve([(0.0, 4.0), (0.50, 7.5), (1.0, 4.0)]),
        "head_rot": curve([(0.0, 6.0), (0.50, 8.0), (1.0, 6.0)]),
        "eyelid": curve([(0.0, 1.0), (1.0, 1.0)]),
        "jaw": curve([(0.0, 0.10), (0.50, 0.22), (1.0, 0.10)]),
        "tail_rot": curve([(0.0, -3.0), (0.50, 1.0), (1.0, -3.0)]),
        "wing_back": curve([(0.0, -4.0), (0.50, -1.0), (1.0, -4.0)]),
        "wing_front": curve([(0.0, -4.0), (0.50, -1.5), (1.0, -4.0)]),
        "arm_near": curve([(0.0, 4.0), (0.50, 7.0), (1.0, 4.0)]),
        "zzz": curve([(0.0, 0.0), (0.50, 1.0), (1.0, 0.0)]),
    }


def _wake():
    # Big morning stretch & yawn! Gather -> tall stretch with wings & arms up ->
    # settle happily back into idle.
    return {
        "body_sy": curve([
            (0.0, 1.0), (0.18, 0.945), (0.48, 1.105), (0.64, 1.045),
            (0.84, 0.995), (1.0, 1.0),
        ]),
        "body_sx": curve([
            (0.0, 1.0), (0.18, 1.030), (0.48, 0.948), (0.64, 0.978), (1.0, 1.0),
        ]),
        "body_dy": curve([(0.0, 0.0), (0.48, -8.0), (0.68, -2.0), (1.0, 0.0)]),
        "jaw": curve([
            (0.0, 0.0), (0.22, 0.18), (0.48, 1.0), (0.62, 0.85),
            (0.78, 0.18), (1.0, 0.0),
        ]),
        "head_dy": curve([(0.0, 0.0), (0.48, -5.0), (0.76, 1.0), (1.0, 0.0)]),
        "head_rot": curve([(0.0, 0.0), (0.48, -7.0), (0.74, 2.0), (1.0, 0.0)]),
        "arm_near": curve([(0.0, 0.0), (0.46, -34.0), (0.64, -22.0), (0.86, 0.0), (1.0, 0.0)]),
        "arm_far": curve([(0.0, 0.0), (0.46, 30.0), (0.64, 20.0), (0.86, 0.0), (1.0, 0.0)]),
        "tail_rot": curve([(0.0, 0.0), (0.40, 9.0), (0.70, -5.0), (1.0, 0.0)]),
        "wing_back": curve([(0.0, 0.0), (0.46, 24.0), (0.68, -8.0), (0.88, 3.0), (1.0, 0.0)]),
        "wing_front": curve([(0.0, 0.0), (0.48, 26.0), (0.70, -6.0), (0.90, 3.0), (1.0, 0.0)]),
        "eyelid": curve([(0.0, 0.0), (0.14, 0.7), (0.28, 0.0), (0.48, 0.65), (0.72, 0.0), (1.0, 0.0)]),
        "blush": curve([(0.0, 0.0), (0.48, 0.4), (1.0, 0.0)]),
    }


def _idle_blink():
    return {
        "eyelid": curve([(0.0, 0.0), (0.28, 1.0), (0.46, 1.0), (0.72, 0.0), (1.0, 0.0)]),
    }


def _idle_look():
    return {
        "head_rot": curve([(0.0, 0.0), (0.26, -6.5), (0.50, 0.0), (0.76, 6.0), (1.0, 0.0)]),
        "head_dy": curve([(0.0, 0.0), (0.26, -2.0), (0.50, 0.0), (0.76, 2.0), (1.0, 0.0)]),
        "pupil_dx": curve([(0.0, 0.0), (0.26, -5.0), (0.50, 0.0), (0.76, 5.5), (1.0, 0.0)]),
        "tail_rot": curve([(0.0, 0.0), (0.32, 4.0), (0.60, -3.5), (0.85, 1.5), (1.0, 0.0)]),
    }


def _idle_tail():
    return {
        "tail_rot": curve([(0.0, 0.0), (0.18, 12.0), (0.38, -9.0), (0.58, 7.0), (0.78, -4.0), (1.0, 0.0)]),
        "wing_back": curve([(0.0, 0.0), (0.24, 5.5), (0.50, -3.5), (0.76, 2.0), (1.0, 0.0)]),
        "body_rot": curve([(0.0, 0.0), (0.28, 2.0), (0.58, -1.5), (1.0, 0.0)]),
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
def _clip_at(frame):
    for name, dur, _loop in CLIPS:
        start = CLIP_START[name]
        if start <= frame < start + dur:
            return name, (frame - start) / dur, dur
    name, dur, _loop = CLIPS[-1]
    return name, 1.0, dur


def sample_motion():
    motion_fn = {name: CLIP_MOTION[name]() for name in MARKER_NAMES}
    poses = []
    for frame in range(TOTAL_FRAMES + 1):
        name, t, _dur = _clip_at(min(frame, TOTAL_FRAMES - 1))
        if frame == TOTAL_FRAMES:
            name, t, _dur = CLIPS[-1][0], 1.0, CLIPS[-1][1]
        pose = dict(IDLE_POSE)
        pose.update(pose_from(motion_fn[name], t))
        poses.append(pose)
    return poses


# -- Lottie helpers ----------------------------------------------------------
def _static(v):
    return {"a": 0, "k": v}


def _prop(v):
    if isinstance(v, list) and v and isinstance(v[0], dict):
        return {"a": 1, "k": v}
    if isinstance(v, tuple):
        return {"a": 0, "k": list(v)}
    return {"a": 0, "k": v}


def _keyframes(samples, eps=1e-4):
    keys = []
    first = last = None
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
            kf["i"] = {"x": [0.58], "y": [1.0]}
            kf["o"] = {"x": [0.42], "y": [0.0]}
        out.append(kf)
    return out


def _animated_track(poses, getter, eps=2.5e-2):
    return _keyframes([(f, getter(p)) for f, p in enumerate(poses)], eps)


def _ellipse(size, pos=(0, 0)):
    return {"ty": "el", "nm": "el", "d": 1, "s": _static(list(size)), "p": _static(list(pos) + [0])}


def _fill(color, opacity=100):
    return {"ty": "fl", "nm": "fl", "c": _static(list(color)), "o": _prop(opacity), "r": 1}


def _stroke(color, width=6.0, opacity=100):
    return {
        "ty": "st", "nm": "st",
        "c": _static(list(color)),
        "o": _prop(opacity),
        "w": _static(width),
        "lc": 2,  # round cap
        "lj": 2,  # round join
    }


def _path(vertices, closed=True, tangents=None):
    n = len(vertices)
    if tangents is None:
        ti = [[0.0, 0.0] for _ in range(n)]
        to = [[0.0, 0.0] for _ in range(n)]
    else:
        ti, to = tangents
    return {
        "ty": "sh", "nm": "sh",
        "ks": _static({
            "i": [list(p) for p in ti],
            "o": [list(p) for p in to],
            "v": [list(v) for v in vertices],
            "c": closed,
        }),
    }


def _group(items, tr=None, nm="g"):
    return {"ty": "gr", "nm": nm, "it": items + [tr if tr else _tr()]}


def _tr(p=(0, 0), a=(0, 0), s=(100, 100), r=0, o=100):
    return {
        "ty": "tr", "nm": "tr",
        "p": _prop(p), "a": _prop(a), "s": _prop(s), "r": _prop(r), "o": _prop(o),
    }


def _ks(p=None, a=(0, 0), s=(100, 100), r=0, o=100):
    def p3(v, fill):
        if isinstance(v, list) and v and isinstance(v[0], dict):
            return _prop(v)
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


def _layer(ind, name, parent, shapes, ks, ip=0):
    layer = {
        "ddd": 0, "ind": ind, "ty": 4, "nm": name, "sr": 1,
        "ks": ks, "ao": 0, "shapes": shapes,
        "ip": ip, "op": TOTAL_FRAMES + 1, "st": 0, "bm": 0,
    }
    if parent is not None:
        layer["parent"] = parent
    return layer


# -- World coordinate anchors (512x512, y down, feet at y=485) ---------------
# Body root sits at its ground anchor (256, 485) so breathing/squash-stretch
# keeps the feet firmly planted on the floor.
ROOT_X, ROOT_Y = 256.0, 485.0
HEAD_PIVOT_X, HEAD_PIVOT_Y = 266.0, 294.0  # neck pivot in world coords


def _wb(wx, wy):
    """Convert world coordinates to body layer space (body anchor = (0, 0) at feet)."""
    return (wx - ROOT_X, wy - ROOT_Y)


def _wh(wx, wy):
    """Convert world coordinates to head layer space (head anchor = (0, 0) at neck)."""
    return (wx - HEAD_PIVOT_X, wy - HEAD_PIVOT_Y)


def _wpath(vertices, fn, tangents=None, closed=True):
    """Build a bezier path from world-space vertices shifted into layer space."""
    return _path([fn(x, y) for (x, y) in vertices], closed=closed, tangents=tangents)


def build_layers(poses):
    def trk(getter, eps=2.5e-2):
        return _animated_track(poses, getter, eps)

    # ========================================================================
    # 1. SHADOW (root, unparented) — soft layered flat ellipses at feet
    # ========================================================================
    sh_s = trk(lambda p: [100.0 * p["shadow_s"], 100.0 * p["shadow_s"], 100.0])
    sh_o_outer = trk(lambda p: [11.0 * p["shadow_o"]])
    sh_o_core = trk(lambda p: [16.0 * p["shadow_o"]])
    shadow = _layer(12, "shadow", None, [
        _group([_ellipse((172, 18), (4, 0)), _fill(SHADOW, sh_o_core)], nm="shadow_core"),
        _group([_ellipse((268, 28), (2, 2)), _fill(SHADOW, sh_o_outer)], nm="shadow_outer"),
    ], _ks(p=(264, 486, 0), a=(0, 0), s=sh_s))

    # ========================================================================
    # 2. BODY (root, anchored at ground (256, 485))
    # ========================================================================
    body_p = trk(lambda p: [ROOT_X + p["body_dx"], ROOT_Y + p["body_dy"], 0.0])
    body_s = trk(lambda p: [100.0 * p["body_sx"], 100.0 * p["body_sy"], 100.0])
    body_r = trk(lambda p: [p["body_rot"]])

    # Main 3/4 plump pear-shaped baby dragon torso
    torso_path = _wpath(
        [
            (228, 282),  # back neck
            (318, 282),  # front neck
            (354, 344),  # chest curve
            (354, 424),  # lower front belly curve
            (314, 464),  # under-belly front
            (218, 466),  # under-belly back
            (172, 424),  # plump hip
            (182, 344),  # back shoulder
        ],
        _wb,
        tangents=(
            [[-18, 0], [-20, -6], [-10, -26], [8, -26], [24, -4], [28, 8], [16, 22], [-10, 26]],
            [[22, -4], [18, 12], [12, 24], [-10, 24], [-28, 6], [-28, -4], [-14, -24], [12, -28]],
        ),
    )
    # Soft back/left cel-shade on torso
    torso_shade = _wpath(
        [
            (228, 282),
            (248, 304),
            (238, 372),
            (256, 444),
            (218, 466),
            (172, 424),
            (182, 344),
        ],
        _wb,
        tangents=(
            [[-10, 0], [-4, -10], [2, -24], [-6, -24], [22, 2], [16, 22], [-10, 26]],
            [[6, 8], [-2, 20], [-2, 26], [-16, 10], [-28, -4], [-14, -24], [12, -28]],
        ),
    )
    # Soft upper-neck shadow cast by the head
    neck_shadow = _group([
        _ellipse((116, 36), _wb(270, 298)),
        _fill(TEAL_DARK, 75),
    ], nm="neck_shadow")

    # Near chunky hip + foot grounded right on y=485
    near_leg_path = _wpath(
        [
            (208, 396),
            (242, 434),
            (244, 466),
            (256, 480),
            (244, 487),
            (184, 487),
            (176, 470),
            (178, 432),
        ],
        _wb,
        tangents=(
            [[-16, -2], [-6, -18], [0, -14], [-4, -8], [10, 0], [18, 0], [-2, 10], [-8, 18]],
            [[16, 8], [6, 14], [4, 10], [-4, 6], [-18, 2], [-10, -2], [-4, -12], [6, -20]],
        ),
    )
    near_leg_hl = _group([
        _ellipse((32, 44), _wb(210, 446)),
        _fill(TEAL_BRIGHT, 50),
    ], nm="near_leg_hl")
    # Three cute peach claws on the near foot resting at y=485
    near_claws = _group([
        _group([_ellipse((13, 14), _wb(244, 480)), _fill(PEACH)], nm="c3"),
        _group([_ellipse((15, 16), _wb(226, 481)), _fill(PEACH_LIGHT)], nm="c2"),
        _group([_ellipse((14, 15), _wb(206, 481)), _fill(PEACH)], nm="c1"),
    ], nm="near_claws")

    # Far leg (slightly darker teal for natural 3/4 depth)
    far_leg_path = _wpath(
        [
            (294, 412),
            (336, 442),
            (362, 466),
            (360, 482),
            (296, 482),
            (286, 466),
        ],
        _wb,
        tangents=(
            [[-12, 0], [-14, -12], [-12, -8], [4, -6], [16, 0], [2, 10]],
            [[16, 4], [12, 10], [8, 8], [-12, 2], [-12, -4], [0, -18]],
        ),
    )
    far_claws = _group([
        _group([_ellipse((14, 12), _wb(354, 478)), _fill(PEACH_SHADE)], nm="fc2"),
        _group([_ellipse((13, 11), _wb(338, 479)), _fill(PEACH)], nm="fc1"),
    ], nm="far_claws")

    body_shapes = [
        near_claws,
        near_leg_hl,
        _group([near_leg_path, _fill(TEAL)], nm="near_leg"),
        neck_shadow,
        _group([torso_shade, _fill(TEAL_MID, 65)], nm="torso_shade"),
        _group([torso_path, _fill(TEAL)], nm="torso"),
        far_claws,
        _group([far_leg_path, _fill(TEAL_DARK)], nm="far_leg"),
    ]
    body = _layer(1, "body", None, body_shapes,
                  _ks(p=body_p, a=(0, 0), s=body_s, r=body_r))

    # ========================================================================
    # 3. BELLY (child of body) — curved 3/4 peach belly with tapered grooves
    # ========================================================================
    belly_plate = _wpath(
        [
            (256, 294),  # top under neck
            (318, 298),  # top front
            (344, 356),  # mid chest
            (340, 424),  # lower belly
            (304, 464),  # bottom right
            (244, 458),  # bottom left
            (248, 378),  # mid left edge
        ],
        _wb,
        tangents=(
            [[-6, 0], [-20, -4], [-4, -24], [8, -22], [18, -8], [16, 4], [0, 24]],
            [[22, -2], [16, 12], [6, 22], [-10, 20], [-20, 4], [-10, -18], [0, -26]],
        ),
    )
    belly_shade = _wpath(
        [
            (256, 294),
            (276, 300),
            (266, 378),
            (268, 456),
            (244, 458),
            (248, 378),
        ],
        _wb,
        tangents=(
            [[-4, 0], [-6, -2], [2, -24], [-4, -22], [10, 2], [0, 24]],
            [[6, 2], [-4, 24], [-2, 24], [-8, 2], [-10, -18], [0, -26]],
        ),
    )

    def _groove(y_left, y_mid, y_right, x_left=252, x_mid=302, x_right=338):
        return _wpath(
            [(x_left, y_left), (x_mid, y_mid), (x_right, y_right)],
            _wb,
            closed=False,
            tangents=(
                [[0, 0], [-18, 2], [-12, -2]],
                [[16, 4], [18, -2], [0, 0]],
            ),
        )

    grooves = _group([
        _groove(328, 332, 326, 256, 298, 330),
        _groove(358, 363, 356, 252, 300, 338),
        _groove(390, 396, 388, 250, 302, 340),
        _groove(424, 430, 420, 252, 298, 332),
        _stroke(PEACH_GROOVE, 4.2, 85),
    ], nm="belly_grooves")

    belly = _layer(5, "belly", 1, [
        grooves,
        _group([belly_shade, _fill(PEACH_SHADE, 75)], nm="belly_shade"),
        _group([belly_plate, _fill(PEACH)], nm="belly_plate"),
    ], _ks(p=(0, 0), a=(0, 0)))

    # ========================================================================
    # 4. TAIL (child of body) — thick curly tail with peach underside & spikes
    # ========================================================================
    tail_pivot = _wb(210, 432)

    def _wt(wx, wy):
        return (wx - 210.0, wy - 432.0)

    tail_main = _wpath(
        [
            (226, 404),  # upper base (inside hip)
            (168, 412),  # inner curve low
            (116, 378),  # inner curve rising
            (84, 330),   # tip
            (80, 378),   # outer curve rising
            (108, 432),  # outer curve bottom-left
            (178, 464),  # lower base under hip
            (228, 456),  # deep inside hip
        ],
        _wt,
        tangents=(
            [[16, -4], [20, 6], [16, 20], [2, 18], [-8, -14], [-18, -14], [-26, -4], [-16, 6]],
            [[-18, 6], [-22, -4], [-18, -18], [-8, 16], [-4, 22], [18, 20], [20, 2], [12, -16]],
        ),
    )
    tail_highlight = _wpath(
        [
            (196, 412),
            (146, 402),
            (102, 366),
            (84, 330),
            (92, 368),
            (132, 412),
        ],
        _wt,
        tangents=(
            [[14, -2], [18, 8], [14, 14], [2, 14], [-6, -12], [-14, -10]],
            [[-16, 4], [-16, -8], [-10, -14], [-4, 14], [10, 18], [18, 8]],
        ),
    )
    tail_underside = _wpath(
        [
            (86, 368),
            (114, 424),
            (178, 456),
            (218, 452),
            (212, 464),
            (168, 468),
            (102, 436),
            (78, 384),
        ],
        _wt,
        tangents=(
            [[-4, -10], [-14, -16], [-24, -4], [-12, 4], [12, -2], [24, 4], [18, 16], [0, 14]],
            [[4, 20], [16, 18], [18, 2], [-2, 6], [-14, 4], [-26, -4], [-18, -16], [-2, -12]],
        ),
    )
    # Cute rounded teal back spikes along the tail curve
    tail_spikes = _group([
        _wpath([(186, 414), (178, 392), (168, 412)], _wt),
        _wpath([(162, 408), (150, 386), (144, 404)], _wt),
        _wpath([(138, 394), (124, 372), (122, 388)], _wt),
        _wpath([(118, 376), (104, 356), (104, 370)], _wt),
        _fill(TEAL_DARK),
    ], nm="tail_spikes")

    tail_r = trk(lambda p: [p["tail_rot"]])
    tail = _layer(3, "tail", 1, [
        tail_spikes,
        _group([tail_underside, _fill(PEACH)], nm="tail_underside"),
        _group([tail_highlight, _fill(TEAL_BRIGHT, 55)], nm="tail_hl"),
        _group([tail_main, _fill(TEAL)], nm="tail_main"),
    ], _ks(p=tail_pivot, a=(0, 0), r=tail_r))

    # ========================================================================
    # 5. BACK WING (child of body) — iconic orange bat wing + teal wing arm
    # ========================================================================
    wb_pivot = _wb(226, 314)

    def _wwb(wx, wy):
        return (wx - 226.0, wy - 314.0)

    # Scalloped orange bat membrane
    wb_membrane = _wpath(
        [
            (226, 314),  # shoulder root
            (164, 270),  # elbow / arch peak
            (108, 250),  # wing tip high
            (60, 294),   # far outer wing tip
            (92, 312),   # scallop 1 notch
            (126, 344),  # scallop 2 peak
            (160, 330),  # scallop 2 notch
            (204, 344),  # inner root
        ],
        _wwb,
        tangents=(
            [[16, -12], [22, 2], [18, -6], [14, -22], [-12, -2], [-10, -14], [-14, 0], [-14, -10]],
            [[-18, -14], [-22, -8], [-22, 10], [16, -4], [14, 14], [12, -10], [14, 0], [10, -10]],
        ),
    )
    # Warm cel-shaded lower fold of membrane
    wb_shade = _wpath(
        [
            (164, 270),
            (108, 250),
            (60, 294),
            (92, 312),
            (126, 344),
            (146, 326),
        ],
        _wwb,
        tangents=(
            [[10, -6], [18, -6], [14, -22], [-12, -2], [-10, -14], [-4, 10]],
            [[-22, -8], [-22, 10], [16, -4], [14, 14], [10, -6], [8, -20]],
        ),
    )
    # Crisp wing bone ribs radiating from wrist arch (142, 260)
    wb_ribs = _group([
        _wpath([(148, 262), (94, 312)], _wwb, closed=False),
        _wpath([(152, 266), (132, 336)], _wwb, closed=False),
        _wpath([(158, 272), (168, 326)], _wwb, closed=False),
        _stroke(ORANGE_DARK, 4.5, 90),
    ], nm="wb_ribs")
    # Iconic teal outer wing-arm edge (matching r0_c0.png!)
    wb_arm = _wpath(
        [
            (226, 306),
            (172, 262),
            (116, 240),
            (54, 292),
        ],
        _wwb,
        closed=False,
        tangents=(
            [[0, 0], [22, 12], [20, 0], [18, -24]],
            [[-20, -12], [-20, -12], [-26, 2], [0, 0]],
        ),
    )
    wb_arm_hl = _wpath(
        [(224, 303), (170, 259), (114, 237), (56, 288)],
        _wwb,
        closed=False,
        tangents=(
            [[0, 0], [22, 12], [20, 0], [18, -24]],
            [[-20, -12], [-20, -12], [-26, 2], [0, 0]],
        ),
    )

    wb_r = trk(lambda p: [p["wing_back"]])
    back_wing = _layer(4, "back_wing", 1, [
        _group([wb_arm_hl, _stroke(TEAL_BRIGHT, 5.0, 75)], nm="wb_arm_hl"),
        _group([wb_arm, _stroke(TEAL, 14.0)], nm="wb_arm"),
        wb_ribs,
        _group([wb_shade, _fill(ORANGE_LIGHT, 45)], nm="wb_shade"),
        _group([wb_membrane, _fill(ORANGE)], nm="wb_membrane"),
    ], _ks(p=wb_pivot, a=(0, 0), r=wb_r))

    # ========================================================================
    # 6. FRONT / FAR WING (child of body) — tucked behind chest for clean 3/4
    #    silhouette; peeks out gently when hovering/waking/burping.
    # ========================================================================
    wf_pivot = _wb(318, 326)

    def _wwf(wx, wy):
        return (wx - 318.0, wy - 326.0)

    wf_membrane = _wpath(
        [
            (318, 326),
            (348, 314),
            (374, 324),
            (358, 348),
            (334, 352),
        ],
        _wwf,
        tangents=(
            [[-10, -4], [-10, 4], [-10, -8], [6, -8], [8, -4]],
            [[12, -8], [10, -4], [-2, 10], [-8, 4], [-10, -4]],
        ),
    )
    wf_arm = _wpath(
        [(318, 320), (348, 308), (376, 320)],
        _wwf,
        closed=False,
        tangents=([[0, 0], [-10, 4], [-10, -8]], [[12, -8], [10, -4], [0, 0]]),
    )
    wf_r = trk(lambda p: [-p["wing_front"]])
    front_wing = _layer(7, "front_wing", 1, [
        _group([wf_arm, _stroke(TEAL_DARK, 9.0)], nm="wf_arm"),
        _group([wf_membrane, _fill(ORANGE_DARK)], nm="wf_membrane"),
    ], _ks(p=wf_pivot, a=(0, 0), r=wf_r))

    # ========================================================================
    # 7. ARMS (children of body) — foreground near arm + far arm
    # ========================================================================
    arm_n_pivot = _wb(218, 344)

    def _wan(wx, wy):
        return (wx - 218.0, wy - 344.0)

    arm_near_path = _wpath(
        [
            (208, 334),
            (238, 338),
            (262, 376),
            (270, 396),
            (256, 408),
            (242, 400),
            (218, 392),
            (200, 366),
        ],
        _wan,
        tangents=(
            [[-10, -4], [-10, -8], [-6, -12], [2, -8], [8, -2], [4, 4], [10, 2], [-4, 14]],
            [[12, -4], [12, 10], [8, 10], [0, 10], [-8, 2], [-8, 0], [-12, -6], [-2, -16]],
        ),
    )
    arm_near_hl = _group([
        _ellipse((20, 40), _wan(224, 368)),
        _fill(TEAL_BRIGHT, 48),
    ], nm="arm_near_hl")
    arm_near_claws = _group([
        _ellipse((8, 9), _wan(264, 402)),
        _ellipse((8, 9), _wan(252, 407)),
        _fill(PEACH),
    ], nm="arm_near_claws")
    arm_n_r = trk(lambda p: [p["arm_near"]])
    near_arm = _layer(6, "arm", 1, [
        arm_near_claws,
        arm_near_hl,
        _group([arm_near_path, _fill(TEAL)], nm="arm_near"),
    ], _ks(p=arm_n_pivot, a=(0, 0), r=arm_n_r))

    arm_f_pivot = _wb(332, 344)

    def _waf(wx, wy):
        return (wx - 332.0, wy - 344.0)

    arm_far_path = _wpath(
        [
            (324, 336),
            (350, 340),
            (366, 378),
            (362, 402),
            (344, 404),
            (334, 382),
        ],
        _waf,
        tangents=(
            [[-8, 0], [-10, -6], [-4, -12], [4, -6], [6, 2], [-2, 10]],
            [[10, -2], [10, 8], [4, 12], [-4, 6], [-8, -2], [-2, -14]],
        ),
    )
    arm_f_r = trk(lambda p: [p["arm_far"]])
    far_arm = _layer(13, "far_arm", 1, [
        _group([arm_far_path, _fill(TEAL_DARK)], nm="arm_far"),
    ], _ks(p=arm_f_pivot, a=(0, 0), r=arm_f_r))

    # ========================================================================
    # 8. HEAD (child of body, anchored at neck (266, 294))
    # ========================================================================
    head_p = trk(lambda p: [
        _wb(HEAD_PIVOT_X, HEAD_PIVOT_Y)[0] + p["head_dx"],
        _wb(HEAD_PIVOT_X, HEAD_PIVOT_Y)[1] + p["head_dy"],
        0.0,
    ])
    head_r = trk(lambda p: [p["head_rot"]])

    # Iconic 3/4 baby dragon head silhouette with plump snout & cheek frills!
    head_outline = _wpath(
        [
            (256, 114),  # crown top
            (328, 122),  # far brow bump
            (358, 168),  # far cheek / snout bridge
            (390, 206),  # snout tip top
            (392, 236),  # nose front
            (352, 266),  # upper lip front
            (274, 272),  # under cheek
            (196, 250),  # cheek base
            (196, 224),  # lower cheek frill root
            (164, 212),  # lower cheek frill tip
            (192, 198),  # notch between frills
            (156, 174),  # upper cheek frill tip
            (198, 160),  # upper frill root
            (218, 126),  # back forehead
        ],
        _wh,
        tangents=(
            [[-20, 0], [-22, -12], [-6, -24], [-12, -14], [4, -14], [24, -4], [28, 6], [22, 16], [-4, 10], [10, 6], [-12, 8], [14, 12], [-10, 12], [-12, 18]],
            [[24, -2], [20, 14], [10, 20], [10, 14], [-4, 18], [-26, 8], [-28, -2], [-6, -8], [-12, -2], [12, -6], [-14, -8], [14, -8], [4, -16], [14, -12]],
        ),
    )
    # Soft top forehead cel highlight
    head_highlight = _group([
        _ellipse((116, 48), _wh(272, 142)),
        _fill(TEAL_BRIGHT, 52),
    ], nm="head_hl")
    # Snout top highlight
    snout_highlight = _group([
        _ellipse((68, 28), _wh(348, 202)),
        _fill(TEAL_BRIGHT, 46),
    ], nm="snout_hl")
    # Subtle cel shade along lower-left back of head
    head_shade = _wpath(
        [
            (218, 126),
            (198, 160),
            (156, 174),
            (192, 198),
            (164, 212),
            (196, 224),
            (196, 250),
            (260, 270),
            (238, 240),
            (214, 190),
        ],
        _wh,
        tangents=(
            [[0, 0], [4, -12], [14, -6], [-12, -8], [10, -4], [-10, -2], [-6, -8], [-24, -2], [12, 14], [8, 18]],
            [[-10, 14], [-14, 6], [14, 12], [-12, 6], [12, 6], [0, 10], [18, 14], [-12, -6], [-10, -18], [4, -24]],
        ),
    )
    # Cute rounded 3-tuft teal head crest ridge (soft baby-dragon fins!)
    head_crest = _group([
        _wpath([(292, 128), (312, 96), (326, 128)], _wh,
               tangents=([[0, 0], [-10, 6], [-2, -14]], [[4, -14], [10, 6], [0, 0]])),
        _wpath([(258, 122), (275, 76), (299, 120)], _wh,
               tangents=([[0, 0], [-12, 6], [-2, -18]], [[4, -18], [12, 8], [0, 0]])),
        _wpath([(228, 128), (242, 92), (264, 120)], _wh,
               tangents=([[0, 0], [-10, 6], [-2, -14]], [[4, -14], [10, 6], [0, 0]])),
        _fill(TEAL_MID),
    ], nm="crest_ridge")
    head_crest_hl = _group([
        _wpath([(275, 78), (297, 120), (281, 118)], _wh,
               tangents=([[-2, -2], [-2, -14], [0, 0]], [[10, 8], [-4, 0], [-2, -16]])),
        _wpath([(242, 94), (262, 120), (248, 118)], _wh,
               tangents=([[-2, -2], [-2, -10], [0, 0]], [[8, 6], [-4, 0], [-2, -12]])),
        _fill(TEAL_BRIGHT, 72),
    ], nm="crest_hl")
    # Cute nostrils on snout
    nostrils = _group([
        _group([_ellipse((14, 10), _wh(338, 224)), _fill(TEAL_DEEP)], nm="nostril_near"),
        _group([_ellipse((9, 6), _wh(384, 214)), _fill(TEAL_DARK)], nm="nostril_far"),
    ], nm="nostrils")
    # Cheek blush (soft coral, intensifies on hover/eat/burp)
    blush_o = trk(lambda p: [20.0 + 42.0 * p["blush"]])
    blush = _group([
        _ellipse((34, 18), _wh(288, 238)),
        _fill(BLUSH, blush_o),
    ], nm="cheek_blush")

    head_shapes = [
        nostrils,
        blush,
        snout_highlight,
        head_highlight,
        _group([head_shade, _fill(TEAL_MID, 60)], nm="head_shade"),
        _group([head_outline, _fill(TEAL)], nm="head_main"),
        head_crest_hl,
        head_crest,
    ]
    head = _layer(2, "head", 1, head_shapes,
                  _ks(p=head_p, a=(0, 0), r=head_r))

    # ========================================================================
    # 9. HORNS (child of head) — curved peach horns with groove rings
    # ========================================================================
    # Near horn (foreground, top-left of crown, gracefully curved up!)
    hn_path = _wpath(
        [
            (238, 134),  # front base
            (200, 154),  # back base
            (158, 116),  # outer curve sweeping left
            (144, 62),   # curved tip pointing up-left
            (178, 90),   # inner curve
            (218, 112),  # upper base
        ],
        _wh,
        tangents=(
            [[6, -6], [16, -4], [18, 14], [-6, 20], [-12, -10], [-12, -8]],
            [[-14, 10], [-22, -10], [-18, -18], [16, 6], [14, 10], [10, 8]],
        ),
    )
    hn_rings = _group([
        _wpath([(214, 144), (218, 112)], _wh, closed=False, tangents=([[0, 0], [0, 0]], [[-10, -10], [0, 0]])),
        _wpath([(188, 128), (196, 100)], _wh, closed=False, tangents=([[0, 0], [0, 0]], [[-8, -8], [0, 0]])),
        _wpath([(166, 106), (176, 88)], _wh, closed=False, tangents=([[0, 0], [0, 0]], [[-6, -6], [0, 0]])),
        _stroke(PEACH_GROOVE, 3.6, 85),
    ], nm="hn_rings")
    hn_hl = _wpath(
        [(232, 128), (198, 104), (156, 78)],
        _wh,
        closed=False,
        tangents=([[0, 0], [10, 8], [10, 6]], [[-12, -10], [-12, -10], [0, 0]]),
    )
    horn_near = _layer(11, "horns", 2, [
        hn_rings,
        _group([hn_hl, _stroke(PEACH_LIGHT, 5.0, 65)], nm="hn_hl"),
        _group([hn_path, _fill(PEACH)], nm="horn_near"),
    ], _ks(p=(0, 0), a=(0, 0)))

    # Far horn (slightly behind crown on right)
    hf_path = _wpath(
        [
            (300, 116),
            (336, 122),
            (342, 86),
            (322, 60),
            (308, 86),
        ],
        _wh,
        tangents=(
            [[-4, -4], [-10, 0], [0, 14], [10, 6], [2, -10]],
            [[12, -2], [6, -12], [-4, -14], [-6, 10], [-4, 12]],
        ),
    )
    horn_far = _layer(14, "horn_far", 2, [
        _group([hf_path, _fill(PEACH_SHADE)], nm="horn_far"),
    ], _ks(p=(0, 0), a=(0, 0)))

    # ========================================================================
    # 10. JAW (child of head) — cute chin + peeking fang; opens cleanly!
    # ========================================================================
    jaw_pivot = _wh(308, 256)

    def _wj(wx, wy):
        return (wx - 308.0, wy - 256.0)

    chin_dy = trk(lambda p: [0.0, 26.0 * p["jaw"]])
    chin_rot = trk(lambda p: [10.0 * p["jaw"]])
    mouth_sy = trk(lambda p: [100.0, 100.0 * max(0.0, p["jaw"])])
    open_sy = trk(lambda p: [100.0, 100.0 * max(0.0, (p["jaw"] - 0.25) / 0.75)])

    # Rounded peach lower jaw hugging neatly under the snout
    chin_path = _wpath(
        [
            (242, 246),
            (318, 258),
            (378, 244),
            (366, 274),
            (302, 286),
            (238, 268),
        ],
        _wj,
        tangents=(
            [[-6, -4], [-22, 4], [-16, 4], [10, -8], [22, 2], [12, 6]],
            [[20, 12], [22, 0], [0, 14], [-20, 10], [-24, 0], [-6, -10]],
        ),
    )
    # Adorable tiny white tooth peeking right over the closed upper lip (r0_c0.png!)
    # Fades away cleanly when the mouth opens (stays 0 throughout `eat`).
    closed_o = trk(lambda p: [100.0 * max(0.0, min(1.0, (0.14 - p["jaw"]) / 0.14))])
    peek_fang = _group([
        _wpath([(322, 254), (336, 255), (329, 265)], _wj),
        _fill(WHITE, closed_o),
    ], nm="peek_fang")
    # Crisp closed smile lip line (fades out when mouth opens)
    lip_line = _group([
        _wpath([(248, 248), (318, 260), (376, 245)], _wj, closed=False,
               tangents=([[0, 0], [-24, 2], [-18, 4]], [[22, 10], [22, -2], [0, 0]])),
        _stroke(TEAL_DEEP, 3.2, closed_o),
    ], nm="lip_line")
    # Open mouth interior + tongue + upper fang (scaled vertically by jaw)
    mouth_bg = _group([
        _ellipse((96, 56), _wj(316, 272)),
        _fill(MOUTH),
        _tr(a=(0, 0), s=mouth_sy),
    ], nm="mouth_bg")
    mouth_deep = _group([
        _ellipse((68, 36), _wj(312, 266)),
        _fill(MOUTH_DEEP),
        _tr(a=(0, 0), s=mouth_sy),
    ], nm="mouth_deep")
    tongue = _group([
        _ellipse((56, 26), _wj(316, 286)),
        _fill(TONGUE),
        _tr(a=(0, 0), s=open_sy),
    ], nm="tongue")
    tongue_hl = _group([
        _ellipse((30, 10), _wj(320, 280)),
        _fill(TONGUE_LIGHT, 75),
        _tr(a=(0, 0), s=open_sy),
    ], nm="tongue_hl")
    upper_fangs = _group([
        _wpath([(292, 254), (304, 255), (298, 266)], _wj),
        _wpath([(342, 252), (353, 250), (349, 262)], _wj),
        _fill(WHITE),
        _tr(a=(0, 0), s=open_sy),
    ], nm="upper_fangs")

    jaw = _layer(8, "jaw", 2, [
        peek_fang,
        lip_line,
        upper_fangs,
        tongue_hl,
        tongue,
        mouth_deep,
        mouth_bg,
        _group([chin_path, _fill(PEACH)], nm="chin", tr=_tr(p=chin_dy, r=chin_rot)),
    ], _ks(p=jaw_pivot, a=(0, 0)))

    # ========================================================================
    # 11. EYES (child of head) — expressive 3/4 amber eyes + animated pupils
    # ========================================================================
    pupil_p = trk(lambda p: [p["pupil_dx"], p["pupil_dy"]])

    # Near eye (large, adorable D-rounded shape facing right-forward)
    ne_cx, ne_cy = _wh(272, 198)
    near_eye = _group([
        _group([
            _ellipse((13, 13), (ne_cx + 16, ne_cy - 10)),
            _ellipse((6, 6), (ne_cx + 5, ne_cy + 14)),
            _fill(WHITE),
            _tr(p=pupil_p),
        ], nm="ne_glints"),
        _group([
            _ellipse((26, 36), (ne_cx + 11, ne_cy + 3)),
            _fill(DARK),
            _tr(p=pupil_p),
        ], nm="ne_pupil"),
        _group([
            _ellipse((36, 18), (ne_cx + 9, ne_cy + 14)),
            _fill(AMBER_LIGHT, 85),
            _tr(p=pupil_p),
        ], nm="ne_iris_glow"),
        _group([
            _ellipse((44, 54), (ne_cx + 8, ne_cy + 3)),
            _fill(AMBER),
            _tr(p=pupil_p),
        ], nm="ne_iris"),
        _group([
            _ellipse((68, 72), (ne_cx, ne_cy - 3)),
            _fill(SCLERA_SHADE, 65),
        ], nm="ne_sclera_shade"),
        _group([
            _ellipse((66, 74), (ne_cx, ne_cy)),
            _fill(WHITE),
        ], nm="ne_sclera"),
    ], nm="eye_near")

    # Far eye (foreshortened oval on right side of snout)
    fe_cx, fe_cy = _wh(348, 188)
    far_eye = _group([
        _group([
            _ellipse((9, 9), (fe_cx + 6, fe_cy - 9)),
            _fill(WHITE),
            _tr(p=pupil_p),
        ], nm="fe_glint"),
        _group([
            _ellipse((15, 28), (fe_cx + 4, fe_cy + 3)),
            _fill(DARK),
            _tr(p=pupil_p),
        ], nm="fe_pupil"),
        _group([
            _ellipse((24, 42), (fe_cx + 2, fe_cy + 2)),
            _fill(AMBER),
            _tr(p=pupil_p),
        ], nm="fe_iris"),
        _group([
            _ellipse((34, 56), (fe_cx, fe_cy)),
            _fill(WHITE),
        ], nm="fe_sclera"),
    ], nm="eye_far")

    eyes = _layer(9, "eyes", 2, [near_eye, far_eye], _ks(p=(0, 0), a=(0, 0)))

    # ========================================================================
    # 12. EYELIDS (child of head) — blinks, peaceful sleep arc, happy ^ ^, sad
    # ========================================================================
    # Normal blink/sleep lid cover
    lid_sy = trk(lambda p: [100.0, 100.0 * max(p["eyelid"], p["happy_eye"])])
    lid_sleep_o = trk(lambda p: [100.0 * max(0.0, (p["eyelid"] - 0.55) / 0.45)])
    lid_happy_o = trk(lambda p: [100.0 * max(0.0, (p["happy_eye"] - 0.45) / 0.55)])
    lid_sad_sy = trk(lambda p: [100.0, 100.0 * 0.46 * p["sad_eye"]])

    ne_lid_top = ne_cy - 40
    fe_lid_top = fe_cy - 32

    near_lid = _group([
        _ellipse((76, 82), (0, 39)),
        _fill(TEAL),
        _tr(p=(ne_cx, ne_lid_top), a=(0, 0), s=lid_sy),
    ], nm="lid_near")
    far_lid = _group([
        _ellipse((44, 66), (0, 31)),
        _fill(TEAL),
        _tr(p=(fe_cx, fe_lid_top), a=(0, 0), s=lid_sy),
    ], nm="lid_far")

    # Peaceful closed-eye curved arc (sleep)
    sleep_arcs = _group([
        _path([(ne_cx - 24, ne_cy + 4), (ne_cx + 2, ne_cy + 15), (ne_cx + 24, ne_cy + 4)],
              closed=False, tangents=([[0, 0], [-12, 2], [-8, -2]], [[10, 4], [12, 0], [0, 0]])),
        _path([(fe_cx - 12, fe_cy + 4), (fe_cx + 2, fe_cy + 11), (fe_cx + 12, fe_cy + 4)],
              closed=False, tangents=([[0, 0], [-6, 1], [-4, -1]], [[6, 2], [6, 0], [0, 0]])),
        _stroke(DARK_SOFT, 5.2, lid_sleep_o),
    ], nm="sleep_arcs")

    # Joyful happy squint arcs (^ ^) for eat & burp_success!
    happy_arcs = _group([
        _path([(ne_cx - 24, ne_cy + 8), (ne_cx + 2, ne_cy - 11), (ne_cx + 24, ne_cy + 6)],
              closed=False, tangents=([[0, 0], [-12, -2], [-8, 2]], [[10, -6], [12, -2], [0, 0]])),
        _path([(fe_cx - 12, fe_cy + 6), (fe_cx + 2, fe_cy - 9), (fe_cx + 12, fe_cy + 5)],
              closed=False, tangents=([[0, 0], [-6, -2], [-4, 1]], [[6, -4], [6, -1], [0, 0]])),
        _stroke(DARK_SOFT, 6.6, lid_happy_o),
    ], nm="happy_arcs")

    # Droopy sad angled upper lids for fail_shake
    sad_lids = _group([
        _group([
            _ellipse((78, 56), (0, 24)),
            _fill(TEAL),
            _tr(p=(ne_cx, ne_lid_top), a=(0, 0), s=lid_sad_sy, r=-18),
        ], nm="sad_near"),
        _group([
            _ellipse((46, 44), (0, 18)),
            _fill(TEAL),
            _tr(p=(fe_cx, fe_lid_top), a=(0, 0), s=lid_sad_sy, r=14),
        ], nm="sad_far"),
    ], nm="sad_lids")

    eyelids = _layer(10, "eyelids", 2, [
        sleep_arcs,
        happy_arcs,
        sad_lids,
        near_lid,
        far_lid,
    ], _ks(p=(0, 0), a=(0, 0)))

    # ========================================================================
    # 13. SLEEP Zzz ACCENT (unparented, subtle floating vector Z marks)
    # ========================================================================
    z_o = trk(lambda p: [95.0 * math.sin(math.pi * p["zzz"])])
    z_p = trk(lambda p: [392.0 + 18.0 * p["zzz"], 140.0 - 44.0 * p["zzz"], 0.0])
    z_s = trk(lambda p: [75.0 + 48.0 * p["zzz"], 75.0 + 48.0 * p["zzz"], 100.0])
    zzz_path = _path([(-13, -15), (13, -15), (-13, 15), (13, 15)], closed=False)
    zzz_layer = _layer(15, "sleep_z", None, [
        _group([zzz_path, _stroke(TEAL_RIM, 6.2, z_o)], nm="z_glyph"),
        _group([zzz_path, _stroke(TEAL_DARK, 10.0, z_o)], nm="z_outline"),
    ], _ks(p=z_p, a=(0, 0), s=z_s))

    # Draw order (top/front FIRST, back/bottom LAST):
    return [
        zzz_layer,
        eyelids,
        eyes,
        jaw,
        horn_near,
        head,
        horn_far,
        near_arm,
        belly,
        body,
        far_arm,
        tail,
        back_wing,
        front_wing,
        shadow,
    ]


# -- Markers & document ------------------------------------------------------
def build_markers():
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


def verify(doc, poses):
    names = [m["cm"] for m in doc["markers"]]
    assert names == MARKER_NAMES, f"marker names/order wrong: {names}"

    for name, dur, loop in CLIPS:
        curves = CLIP_MOTION[name]()
        first = dict(IDLE_POSE)
        first.update(pose_from(curves, 0.0))
        last = dict(IDLE_POSE)
        last.update(pose_from(curves, 1.0))
        if loop:
            for key in IDLE_POSE:
                assert abs(first[key] - last[key]) < 1e-3, (
                    f"loop {name} does not close on {key}: {first[key]} != {last[key]}"
                )
        else:
            for key in IDLE_POSE:
                assert abs(first[key] - IDLE_POSE[key]) < 1e-3, (
                    f"one-shot {name} does not start at idle on {key}: "
                    f"{first[key]} != {IDLE_POSE[key]}"
                )
                assert abs(last[key] - IDLE_POSE[key]) < 1e-3, (
                    f"one-shot {name} does not end at idle on {key}: "
                    f"{last[key]} != {IDLE_POSE[key]}"
                )

    inds = {layer["ind"] for layer in doc["layers"]}
    for layer in doc["layers"]:
        parent = layer.get("parent")
        if parent is not None:
            assert parent in inds, f"layer {layer['nm']} has missing parent {parent}"

    raw = json.dumps(doc)
    for banned in ('"ty": "gf"', '"ty": "gs"', '"ty": 2', '"ty": 5', '"ty": 6', '"x": "'):
        assert banned not in raw, f"forbidden feature {banned} in output"


def main():
    repo_root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    out_path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(repo_root, "target", "draky-candidate.json")
    os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)

    doc, poses = build()
    verify(doc, poses)
    with open(out_path, "w") as fh:
        json.dump(doc, fh, separators=(",", ":"))
    size = os.path.getsize(out_path)
    print(
        f"PASS: wrote {out_path}\n"
        f"  {TOTAL_FRAMES + 1} frames @ {FPS} fps, {W}x{H}, "
        f"{len(doc['layers'])} layers, {len(doc['markers'])} markers, "
        f"{size / 1024:.0f} KiB"
    )


if __name__ == "__main__":
    main()
