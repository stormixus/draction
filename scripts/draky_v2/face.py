#!/usr/bin/env python3
"""Face: eyes, closed-eye lids and lashes, brows, mouth and teeth."""
from .common import (COLORS, group, sh, stroke, fill, ellipse, single_cubic_path,
                     part_groups, lottie_path, smooth_closed)


def get_lash_happy():
    """Happy arc for eat/burp."""
    return [
        [[(239, 197), (247, 172), (287, 172), (295, 197)]],
        [[(313, 191), (321, 166), (361, 166), (369, 191)]],
    ]


def get_lash_sleep():
    """Gentle downward arc with an outer flick for sleep/blink."""
    return [
        [[(239, 181), (251, 188), (281, 190), (295, 184)],
         [(295, 184), (297, 181), (299, 179), (301, 177)]],
        [[(313, 175), (325, 182), (355, 184), (369, 178)],
         [(369, 178), (371, 175), (373, 173), (375, 171)]],
    ]


def lash_group(nm, arcs, opacity):
    items = []
    for n, arcs_eye in enumerate(arcs):
        for k, seg in enumerate(arcs_eye):
            items.append(group(f"{nm}_{n}_{k}",
                               [sh(single_cubic_path(seg, True),
                                  f"{nm}_{n}_{k}"),
                                stroke(COLORS["ink"], 5.0)]))
    return group(nm, items, opacity=opacity)


def get_closed_lid():
    """Skin/teal lid covering the eye area when closed."""
    # Left eye lid - covers the eye area with a smooth curve
    left_lid_pts = [(235, 170), (245, 165), (265, 165), (285, 170), 
                    (295, 180), (295, 195), (285, 200), (265, 200), 
                    (245, 200), (235, 195), (235, 180)]
    
    # Right eye lid - covers the eye area with a smooth curve
    right_lid_pts = [(310, 170), (320, 165), (340, 165), (360, 170),
                     (370, 180), (370, 195), (360, 200), (340, 200),
                     (320, 200), (310, 195), (310, 180)]
    
    return [
        group("lid_left", [
            sh(lottie_path(*smooth_closed(left_lid_pts), canvas_units=True), "lid_left"),
            fill(COLORS["teal"])
        ]),
        group("lid_right", [
            sh(lottie_path(*smooth_closed(right_lid_pts), canvas_units=True), "lid_right"),
            fill(COLORS["teal"])
        ])
    ]


def get_open_mouth():
    """Open mouth composite (eat/burp/open_mouth): dark maw, teeth, tongue.
    Lottie draws the first group on top, so teeth and tongue come first."""
    return group("open_mouth", [
        group("teeth", [ellipse(328, 231, 26, 10, "teeth"), fill(COLORS["white"]),
                        stroke(COLORS["ink"], 2.0)]),
        group("tongue", [ellipse(328, 247, 22, 12, "tongue"), fill(COLORS["peach"])]),
        group("maw", [ellipse(328, 240, 42, 30, "maw"), fill(COLORS["mouth_red"]),
                      stroke(COLORS["ink"], 3.0)]),
    ])


def get_smile():
    """Normal mouth: small smiling line with two little white front teeth."""
    # Smiling line - a gentle upward curve (4 points for cubic bezier)
    smile_pts = [(310, 245), (320, 240), (335, 238), (360, 245)]
    
    # Two small white teeth
    tooth_left = ellipse(325, 242, 8, 12, "tooth_left")
    tooth_right = ellipse(345, 242, 8, 12, "tooth_right")
    
    return group("smile", [
        group("smile_line", [
            sh(single_cubic_path(smile_pts, True), True),
            stroke(COLORS["ink"], 3.0)
        ]),
        group("teeth", [
            sh(tooth_left, "tooth_left"),
            fill(COLORS["white"]),
            stroke(COLORS["ink"], 1.5)
        ]),
        group("teeth", [
            sh(tooth_right, "tooth_right"),
            fill(COLORS["white"]),
            stroke(COLORS["ink"], 1.5)
        ])
    ])