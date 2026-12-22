#!/usr/bin/env python3
"""Face: eyes, closed-eye lids and lashes, brows, mouth and teeth."""
from .common import (COLORS, group, sh, stroke, fill, ellipse, single_cubic_path,
                     part_groups)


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