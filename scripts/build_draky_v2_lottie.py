#!/usr/bin/env python3
"""Build the Draky v2 Lottie candidate from assets/draky-recraft/draky-v2.svg.

Task 101 (correction round). Standard library only, deterministic output.
Reads the SVG, maps every path to a named rig part, converts the paths to
Lottie bezier shapes on a 512x512 canvas, gives each part its own thin dark
outline (a stroke kept under the part's own fills, so the outline always
moves with the part), adds a teal torso underlay under belly and arms, rigs
the parts as Lottie layers with the eight required markers plus the three
idle-variation markers, and writes target/draky-candidate.json.

The black silhouette of the SVG (path 1) is NOT used: in the reference it
only shows as a thin rim, and cutting it into fragments produced black
blocks. Closed eyes hide the eye group and show a curved dark lash line
instead of squashing the eye; the open mouth is a composite shape
crossfaded against the smile.

Run:  python3 scripts/build_draky_v2_lottie.py
Check: python3 scripts/check_draky_lottie.py target/draky-candidate.json
"""

import json
import os
import re
import sys
import xml.etree.ElementTree as ET

SVG_PATH = "assets/draky-recraft/draky-v2.svg"
OUT_PATH = "target/draky-candidate.json"

CANVAS = 512.0
FPS = 60
# The SVG viewBox is 0 0 4358 4358. Map it so the feet land at ~95% of the
# canvas (y=485) and the character is horizontally centred (x=256).
SVG_SIZE = 4358.0
SCALE = CANVAS / SVG_SIZE
TX = 256.0 - 2007.45 * SCALE
TY = 485.0 - 4011.7 * SCALE

# -- palette (the SVG's own colours; the two linear gradients become solids) --
COLORS = {
    "teal": (81, 195, 189),
    "teal_dark": (35, 156, 154),
    "cream": (240, 220, 201),
    "peach": (240, 174, 139),
    "orange": (230, 152, 76),
    "orange_dark": (224, 131, 93),
    "brown": (144, 84, 45),
    "ink": (36, 27, 26),
    "white": (255, 255, 255),
    "mouth_red": (136, 72, 67),
    "grad1": (241, 160, 119),  # Gradient1 mid stop, solid
    "grad2": (151, 88, 45),    # Gradient2 mid stop, solid
}
OUTLINE_W = 0.75  # stroke width; half of it falls outside the fill (~1.5 px rim)

# -- part assignment: every path index of the SVG, by position and colour ----
# 0 white canvas rect (excluded), 1 black silhouette (not used at all).
PARTS = {
    0: "background",
    1: "outline",
    2: "head", 3: "head", 18: "head",
    33: "brow_left", 34: "brow_left", 35: "brow_right", 36: "brow_right",
    37: "head", 38: "head", 39: "head",
    59: "head", 86: "head", 87: "head",
    57: "horns", 58: "horns", 60: "horns",
    68: "horns", 69: "horns", 95: "horns",
    70: "crest", 73: "crest", 84: "crest", 85: "crest",
    4: "eyes_left", 5: "eyes_left", 6: "eyes_left", 7: "eyes_left",
    8: "eyes_left", 9: "eyes_left", 10: "eyes_left", 11: "eyes_left",
    12: "eyes_left", 13: "eyes_left", 14: "eyes_left",
    15: "eyes_right", 16: "eyes_right", 17: "eyes_right", 19: "eyes_right",
    20: "eyes_right", 26: "eyes_right", 27: "eyes_right", 28: "eyes_right",
    29: "eyes_right", 30: "eyes_right", 31: "eyes_right", 32: "eyes_right",
    21: "mouth", 22: "mouth", 23: "mouth", 24: "mouth",
    25: "mouth",
    88: "body", 89: "body", 93: "body",
    40: "belly", 41: "belly", 42: "belly", 43: "belly",
    44: "belly", 45: "belly", 46: "belly", 47: "belly",
    52: "arm_left", 53: "arm_left", 54: "arm_left", 55: "arm_left",
    56: "arm_left",
    74: "arm_right", 75: "arm_right", 76: "arm_right",
    67: "wing_left", 71: "wing_left", 72: "wing_left", 92: "wing_left",
    77: "wing_right", 78: "wing_right", 79: "wing_right", 80: "wing_right",
    81: "wing_right", 82: "wing_right", 83: "wing_right",
    65: "tail", 66: "tail", 90: "tail", 91: "tail", 94: "tail",
    48: "feet", 49: "feet", 50: "feet", 51: "feet",
    61: "feet", 62: "feet", 63: "feet", 64: "feet",
}

# Paths that carry the part's outer silhouette and therefore get the dark
# outline stroke. Inner shading, glints and ink lines are not stroked: the
# reference shows no dark line around them.
STROKED = {
    "head": (2, 86, 87),
    "horns": (57, 68),
    "crest": (70, 73, 84),
    "wing_left": (67, 92),
    "wing_right": (77,),
    "tail": (65, 90, 91, 94),
    "feet": (48, 61),
    "arm_left": (52,),
    "arm_right": (74,),
    "belly": (40,),
}

# Fill of each path index, resolved to an RGB triple.
def resolve_fill(fill_attr):
    if fill_attr.startswith("url(#"):
        gid = fill_attr[5:-1]
        return COLORS["grad1"] if gid == "Gradient1" else COLORS["grad2"]
    m = re.match(r"rgb\((\d+),(\d+),(\d+)\)", fill_attr)
    if m:
        return tuple(int(g) for g in m.groups())
    raise SystemExit(f"unsupported fill: {fill_attr}")


# -- SVG path data -> list of cubic segments (p0, c1, c2, p3) -----------------
TOKEN_RE = re.compile(r"([MmLlHhVvCcSsQqTtAaZz])|(-?\d*\.?\d+(?:[eE][-+]?\d+)?)")


def parse_path(d):
    """Return (cubics, closed): cubics is a list of (p0,c1,c2,p3) in SVG units."""
    tokens = TOKEN_RE.findall(d)
    cmds = []
    i = 0
    cur = None
    nums = []
    while i < len(tokens):
        letter, num = tokens[i]
        if letter:
            if nums and cur is not None:
                cmds.append((cur, nums))
            cur = letter
            nums = []
        else:
            nums.append(float(num))
        i += 1
    if nums and cur is not None:
        cmds.append((cur, nums))
    elif cur in ("Z", "z"):
        cmds.append((cur, []))
    cubics = []
    pos = (0.0, 0.0)
    start = (0.0, 0.0)
    closed = False
    prev_c2 = None
    for cmd, args in cmds:
        c = cmd.upper()
        rel = cmd.islower()
        idx = 0
        while idx < len(args):
            if c == "M":
                pos = (args[idx], args[idx + 1])
                start = pos
                idx += 2
                c = "L"
            elif c == "L":
                nxt = (args[idx], args[idx + 1])
                if rel:
                    nxt = (pos[0] + nxt[0], pos[1] + nxt[1])
                cubics.append((pos, pos, nxt, nxt))
                pos = nxt
                idx += 2
            elif c == "H":
                nxt = (pos[0] + args[idx], pos[1]) if rel else (args[idx], pos[1])
                cubics.append((pos, pos, nxt, nxt))
                pos = nxt
                idx += 1
            elif c == "V":
                nxt = (pos[0], pos[1] + args[idx]) if rel else (pos[0], args[idx])
                cubics.append((pos, pos, nxt, nxt))
                pos = nxt
                idx += 1
            elif c == "C":
                p1 = (args[idx], args[idx + 1])
                p2 = (args[idx + 2], args[idx + 3])
                p3 = (args[idx + 4], args[idx + 5])
                if rel:
                    p1 = (pos[0] + p1[0], pos[1] + p1[1])
                    p2 = (pos[0] + p2[0], pos[1] + p2[1])
                    p3 = (pos[0] + p3[0], pos[1] + p3[1])
                cubics.append((pos, p1, p2, p3))
                prev_c2 = p2
                pos = p3
                idx += 6
            elif c == "S":
                p1 = (2 * pos[0] - prev_c2[0], 2 * pos[1] - prev_c2[1]) if prev_c2 else pos
                p2 = (args[idx], args[idx + 1])
                p3 = (args[idx + 2], args[idx + 3])
                if rel:
                    p2 = (pos[0] + p2[0], pos[1] + p2[1])
                    p3 = (pos[0] + p3[0], pos[1] + p3[1])
                cubics.append((pos, p1, p2, p3))
                prev_c2 = p2
                pos = p3
                idx += 4
            elif c == "Z":
                closed = True
                if pos != start:
                    cubics.append((pos, pos, start, start))
                pos = start
                idx = len(args)
            else:
                raise SystemExit(f"unsupported path command {cmd}")
    return cubics, closed


def to_canvas(pt):
    return (pt[0] * SCALE + TX, pt[1] * SCALE + TY)


def lottie_path(cubics, closed, canvas_units=False):
    """Convert cubic segments to a Lottie shape dict (v/i/o in canvas units)."""
    tf = (lambda p: p) if canvas_units else to_canvas
    verts = []
    ins = []
    outs = []
    for (p0, c1, c2, p3) in cubics:
        a = tf(p0)
        b = tf(p3)
        if not verts:
            verts.append(a)
            ins.append((0.0, 0.0))
        else:
            ins.append((tf(c2)[0] - b[0], tf(c2)[1] - b[1]))
            verts.append(b)
        outs.append((tf(c1)[0] - a[0], tf(c1)[1] - a[1]))
    r2 = lambda v: round(v, 2)
    return {
        "i": [[r2(x), r2(y)] for (x, y) in ins],
        "o": [[r2(x), r2(y)] for (x, y) in outs],
        "v": [[r2(x), r2(y)] for (x, y) in verts],
        "c": bool(closed),
    }


def smooth_closed(pts):
    """Closed Catmull-Rom spline through pts (canvas units) -> cubics."""
    n = len(pts)
    cubics = []
    for i in range(n):
        p0 = pts[(i - 1) % n]
        p1 = pts[i]
        p2 = pts[(i + 1) % n]
        p3 = pts[(i + 2) % n]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6.0, p1[1] + (p2[1] - p0[1]) / 6.0)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6.0, p2[1] - (p3[1] - p1[1]) / 6.0)
        cubics.append((p1, c1, c2, p2))
    return cubics, True


# -- Lottie JSON helpers -------------------------------------------------------
EASE_I = {"x": [0.58], "y": [1.0]}
EASE_O = {"x": [0.42], "y": [0.0]}


def static(value):
    return {"a": 0, "k": value}


def track(points):
    """points: list of (frame, value). Eased keyframes; last frame repeats."""
    kfs = []
    for frame, value in points:
        kfs.append({"t": frame, "s": value, "i": EASE_I, "o": EASE_O})
    return {"a": 1, "k": kfs}


def fill(color, rule=1):
    r, g, b = color
    return {"ty": "fl", "nm": "fl", "c": static([r / 255.0, g / 255.0, b / 255.0, 1.0]),
            "o": static(100), "r": rule}


def stroke(color, width=OUTLINE_W):
    r, g, b = color
    return {"ty": "st", "nm": "st", "c": static([r / 255.0, g / 255.0, b / 255.0, 1.0]),
            "o": static(100), "w": static(width), "lc": 2, "lj": 2}


def sh(path, nm):
    return {"ty": "sh", "nm": nm, "ks": static(path)}


def ellipse(cx, cy, w, h, nm):
    return {"ty": "el", "nm": nm, "d": 1, "s": static([w, h]),
            "p": static([cx, cy, 0])}


def group(nm, items, opacity=None):
    tr = {"ty": "tr", "nm": "tr", "p": static([0, 0]), "a": static([0, 0]),
          "s": static([100, 100]), "r": static(0),
          "o": opacity if opacity is not None else static(100)}
    return {"ty": "gr", "nm": nm, "it": items + [tr]}


def layer(ind, nm, parent, anchor, shapes, ks=None):
    ks = ks or {}
    # anchor == position == pivot: the layer transform rotates and scales
    # around the pivot in canvas space, and child layers compose correctly.
    base = {"o": static(100), "r": static(0),
            "p": static([anchor[0], anchor[1], 0]),
            "a": static([anchor[0], anchor[1], 0]), "s": static([100, 100])}
    base.update(ks)
    return {"ddd": 0, "ind": ind, "ty": 4, "nm": nm, "sr": 1, "ks": base,
            "ao": 0, "shapes": shapes, "ip": 0, "op": 1207, "st": 0, "bm": 0}


def pivot(svg_pt):
    x, y = to_canvas(svg_pt)
    return (round(x, 2), round(y, 2))


def part_groups(part, parsed, by_part, opacity=None):
    """Fills (reversed SVG order) on top, outline strokes at the bottom so
    the rim shows only outside the part's own edge and moves with it."""
    fills = []
    for i in reversed(by_part[part]):
        color, cubics, closed = parsed[i]
        fills.append(group(f"p{i}", [sh(lottie_path(cubics, closed), f"p{i}"),
                                     fill(color)]))
    strokes = []
    for i in STROKED.get(part, ()):
        color, cubics, closed = parsed[i]
        strokes.append(group(f"s{i}", [sh(lottie_path(cubics, closed), f"s{i}"),
                                       stroke(COLORS["ink"])]))
    return fills + strokes


def single_cubic_path(seg, canvas_units=False):
    """One open cubic segment (p0,c1,c2,p3) -> Lottie path in canvas units."""
    tf = (lambda p: p) if canvas_units else to_canvas
    a, c1, c2, b = (tf(p) for p in seg)
    r2 = lambda v: round(v, 2)
    return {"i": [[0.0, 0.0], [r2(c2[0] - b[0]), r2(c2[1] - b[1])]],
            "o": [[r2(c1[0] - a[0]), r2(c1[1] - a[1])], [0.0, 0.0]],
            "v": [[r2(a[0]), r2(a[1])], [r2(b[0]), r2(b[1])]],
            "c": False}


def build():
    tree = ET.parse(SVG_PATH)
    root = tree.getroot()
    for child in list(root):
        if child.tag.split("}")[-1] in ("metadata", "defs"):
            root.remove(child)
    paths = [el for el in root.iter() if el.tag.split("}")[-1] == "path"]
    if len(paths) != 96:
        raise SystemExit(f"expected 96 paths, got {len(paths)}")
    unassigned = [i for i in range(len(paths)) if i not in PARTS]
    if unassigned:
        raise SystemExit(f"unassigned paths: {unassigned}")

    parsed = []
    for i, el in enumerate(paths):
        cubics, closed = parse_path(el.get("d", ""))
        parsed.append((resolve_fill(el.get("fill", "rgb(0,0,0)")), cubics, closed))

    by_part = {}
    for i, part in PARTS.items():
        by_part.setdefault(part, []).append(i)

    # Closed-eye lash lines (canvas units): happy arc for eat/burp, a gentle
    # downward arc with an outer flick for sleep/blink, as in the PNG refs.
    lash_happy = [
        [[(239, 197), (247, 172), (287, 172), (295, 197)]],
        [[(313, 191), (321, 166), (361, 166), (369, 191)]],
    ]
    lash_sleep = [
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

    # Open mouth composite (eat/burp/open_mouth): dark maw, teeth, tongue.
    # Lottie draws the first group on top, so teeth and tongue come first.
    open_mouth = group("open_mouth", [
        group("teeth", [ellipse(328, 231, 26, 10, "teeth"), fill(COLORS["white"]),
                        stroke(COLORS["ink"], 2.0)]),
        group("tongue", [ellipse(328, 247, 22, 12, "tongue"), fill(COLORS["peach"])]),
        group("maw", [ellipse(328, 240, 42, 30, "maw"), fill(COLORS["mouth_red"]),
                      stroke(COLORS["ink"], 3.0)]),
    ])

    # Teal torso underlay: smooth closed blob from neck to hips under belly
    # and arms so no gap opens when a limb moves away from the body. The
    # right side bulges out at the shoulder band so a raised arm does not
    # enclose a background pocket.
    torso_pts = [(250, 248), (236, 282), (230, 340), (236, 404), (252, 440),
                 (280, 450), (308, 450), (336, 440), (352, 404), (364, 375),
                 (376, 340), (358, 312), (352, 296), (338, 248)]
    torso = group("torso_underlay", [
        sh(lottie_path(*smooth_closed(torso_pts), canvas_units=True), "torso"),
        fill(COLORS["teal"]), stroke(COLORS["ink"])])

    # Neck wedge under the head: covers the sliver between head and torso
    # when the head tilts. Same teal as the body and no outline, so it stays
    # seamless in the idle pose. Kept narrow (neck only) so it never shows in
    # the white notch between wing, head and arm.
    neck_wedge = group("neck_wedge", [
        sh(lottie_path(*smooth_closed([(240, 250), (278, 250), (282, 272),
                                       (278, 290), (240, 290), (236, 272)]),
                       canvas_units=True), "neck_wedge"),
        fill(COLORS["teal"])])

    puff_items = [group("puff_a", [ellipse(396, 212, 26, 22, "puff_a"),
                                   fill(COLORS["white"]), stroke(COLORS["ink"], 2.0)]),
                  group("puff_b", [ellipse(408, 224, 18, 16, "puff_b"),
                                   fill(COLORS["cream"]), stroke(COLORS["ink"], 2.0)]),
                  group("puff_c", [ellipse(386, 226, 14, 12, "puff_c"),
                                   fill(COLORS["white"]), stroke(COLORS["ink"], 2.0)])]

    P = {
        "eyes_left": pivot((2110, 1470)), "eyes_right": pivot((2933, 1435)),
        "mouth": pivot((2620, 1900)), "head": pivot((2300, 2250)),
        "horns": pivot((2300, 900)), "crest": pivot((2300, 600)),
        "brow_left": pivot((2084, 1000)), "brow_right": pivot((2866, 1000)),
        "wing_left": pivot((1800, 2200)), "wing_right": pivot((2700, 2200)),
        "tail": pivot((1600, 3300)), "feet": pivot((2300, 3800)),
        "belly": pivot((2466, 2920)), "arm_left": pivot((1900, 2300)),
        "arm_right": pivot((2900, 2600)), "body": (256.0, 485.0),
        "puff": pivot((3150, 1750)),
    }
    layers = [
        layer(1, "eyes_left", 9, P["eyes_left"], [
            group("open", part_groups("eyes_left", parsed, by_part)),
            lash_group("lash_happy", lash_happy, None),
            lash_group("lash_sleep", lash_sleep, None)]),
        layer(2, "eyes_right", 9, P["eyes_right"], [
            group("open", part_groups("eyes_right", parsed, by_part)),
            lash_group("lash_happy", lash_happy, None),
            lash_group("lash_sleep", lash_sleep, None)]),
        layer(3, "mouth", 9, P["mouth"], [
            group("smile", part_groups("mouth", parsed, by_part)),
            open_mouth]),
        layer(4, "puff", 9, P["puff"], puff_items),
        layer(5, "arm_left", 17, P["arm_left"], part_groups("arm_left", parsed, by_part)),
        layer(6, "arm_right", 17, P["arm_right"], part_groups("arm_right", parsed, by_part)),
        layer(7, "brow_left", 9, P["brow_left"], part_groups("brow_left", parsed, by_part)),
        layer(8, "brow_right", 9, P["brow_right"], part_groups("brow_right", parsed, by_part)),
        layer(9, "head", 17, P["head"], part_groups("head", parsed, by_part)),
        layer(10, "horns", 9, P["horns"], part_groups("horns", parsed, by_part)),
        layer(11, "crest", 9, P["crest"], part_groups("crest", parsed, by_part)),
        layer(12, "wing_left", 17, P["wing_left"], part_groups("wing_left", parsed, by_part)),
        layer(13, "wing_right", 17, P["wing_right"], part_groups("wing_right", parsed, by_part)),
        layer(14, "tail", 17, P["tail"], part_groups("tail", parsed, by_part)),
        layer(15, "feet", 17, P["feet"], part_groups("feet", parsed, by_part)),
        layer(16, "belly", 17, P["belly"], part_groups("belly", parsed, by_part)),
        layer(17, "body", None, P["body"],
              part_groups("body", parsed, by_part) + [neck_wedge, torso]),
    ]
    for lay in layers:
        parent = {1: 9, 2: 9, 3: 9, 4: 9, 7: 9, 8: 9, 10: 9, 11: 9}.get(lay["ind"])
        if parent:
            lay["parent"] = parent
        elif lay["ind"] not in (9, 17):
            lay["parent"] = 17
    return layers, by_part, P


# -- animation tracks (absolute frames) ---------------------------------------
# Every one-shot starts and ends on the idle pose; every loop closes. Values
# jump between adjacent frames only where a clip boundary demands it (the app
# crossfades 150 ms), so no keyframe time repeats.
EYE_OPEN_O = [(0, 100), (336, 100), (340, 0), (450, 0), (454, 100),
              (476, 100), (480, 0), (544, 0), (548, 100), (653, 100),
              (654, 0), (983, 0), (984, 100), (1084, 100), (1086, 0),
              (1094, 0), (1098, 100), (1207, 100)]
LASH_HAPPY_O = [(0, 0), (336, 0), (340, 100), (450, 100), (454, 0),
                (476, 0), (480, 100), (544, 100), (548, 0), (1207, 0)]
LASH_SLEEP_O = [(0, 0), (653, 0), (654, 100), (983, 100), (984, 0),
                (1084, 0), (1086, 100), (1094, 100), (1098, 0), (1207, 0)]
MOUTH_OPEN_O = [(0, 0), (296, 0), (300, 100), (330, 100), (334, 0),
                (336, 0), (340, 100), (450, 100), (454, 0), (476, 0),
                (480, 100), (544, 100), (548, 0), (1207, 0)]
SMILE_O = [(0, 100), (296, 100), (300, 0), (330, 0), (334, 100),
           (336, 100), (340, 0), (450, 0), (454, 100), (476, 100),
           (480, 0), (544, 0), (548, 100), (1207, 100)]
BODY_S = [(0, 100), (48, 102), (96, 100), (144, 102), (192, 100),
          (204, 103), (216, 100), (228, 103), (240, 100), (252, 103),
          (264, 100), (276, 103), (288, 100), (306, 104), (335, 100),
          (336, 101), (356, 102), (396, 101), (436, 102), (455, 101),
          (456, 100), (480, 105), (520, 103), (544, 100), (564, 100),
          (584, 98), (614, 98), (634, 100), (653, 100), (654, 98),
          (736, 100), (820, 98), (904, 100), (983, 98), (984, 100),
          (1008, 104), (1032, 101), (1080, 100), (1104, 100), (1152, 100),
          (1174, 101), (1196, 100), (1207, 100)]
HEAD_R = [(0, 0), (48, -1.2), (96, 0), (144, -1.2), (192, 0),
          (216, -3), (240, 0), (264, -3), (288, 0), (306, -4), (335, 0),
          (336, -3), (356, -4), (376, -3), (396, -4), (416, -3),
          (436, -4), (455, -3), (456, 0), (480, -6), (520, -4), (544, 0),
          (564, 0), (574, 4), (584, -4), (594, 4), (604, -4), (614, 4),
          (624, -4), (634, 4), (644, 0), (653, 0), (654, 3), (736, 4),
          (820, 3), (904, 4), (983, 3), (984, 0), (1008, -5), (1032, -2),
          (1080, 0), (1104, 0), (1116, 4), (1132, -4), (1152, 0),
          (1174, 1.5), (1196, -1.5), (1206, 0), (1207, 0)]
HEAD_P = [(0, [0, 0]), (48, [0, 1.0]), (96, [0, 0]), (144, [0, 1.0]),
          (192, [0, 0]), (216, [0, -1]), (240, [0, 0]), (264, [0, -1]),
          (288, [0, 0]), (336, [0, 0]), (456, [0, 0]), (564, [0, 0]),
          (653, [0, 0]), (654, [0, 4]), (820, [0, 5]), (983, [0, 4]), (984, [0, 0]),
          (1008, [0, -3]), (1080, [0, 0]), (1104, [0, 0]), (1116, [2, 0]),
          (1132, [-2, 0]), (1152, [0, 0]), (1207, [0, 0])]
TAIL_R = [(0, 0), (48, 2.5), (96, 0), (144, -2.5), (192, 0),
          (204, 6), (216, 0), (228, -6), (240, 0), (252, 6), (264, 0),
          (276, -6), (288, 0), (312, 3), (335, 0), (336, 0), (376, 3),
          (416, 0), (455, 0), (456, 0), (500, 4), (544, 0), (564, 0),
          (600, -4), (634, 0), (653, 0), (654, -6), (820, -4), (983, -6),
          (984, 0), (1020, 4), (1080, 0), (1104, 0), (1128, 2), (1152, 0),
          (1162, 7), (1174, -7), (1186, 7), (1194, -7), (1202, -2),
          (1206, 0), (1207, 0)]
WING_L_R = [(0, 0), (48, 1.5), (96, 0), (144, -1.5), (192, 0),
            (204, 10), (216, 0), (228, -6), (240, 0), (252, 10),
            (264, 0), (276, -6), (288, 0), (336, 0), (456, 0), (564, 0),
            (653, 0), (654, -8), (820, -6), (983, -8), (984, 0),
            (1008, -6), (1080, 0), (1104, 0), (1152, 0), (1207, 0)]
ARM_L_R = [(0, 0), (48, 0.8), (96, 0), (144, -0.8), (192, 0),
           (204, 3), (216, 0), (228, -3), (240, 0), (252, 3), (264, 0),
           (276, -3), (288, 0), (306, -6), (335, 0), (336, -45), (356, -41),
           (376, -45), (396, -41), (416, -45), (436, -41), (455, -45),
           (456, 0), (480, -20), (520, -16), (544, 0), (564, 0), (584, 55),
           (614, 55), (634, 0), (654, -35), (820, -33), (983, -35), (984, 0),
           (1008, -12), (1032, 0), (1080, 0), (1104, 0), (1116, 2),
           (1132, -2), (1152, 0), (1174, 1), (1196, 0), (1207, 0)]
ARM_R_R = [(0, 0), (48, -0.8), (96, 0), (144, 0.8), (192, 0),
           (204, -3), (216, 0), (228, 3), (240, 0), (252, -3), (264, 0),
           (276, 3), (288, 0), (306, 6), (335, 0), (336, 45), (356, 41),
           (376, 45), (396, 41), (416, 45), (436, 41), (455, 45),
           (456, 0), (480, 10), (520, 8), (544, 0), (564, 0), (584, -55),
           (614, -55), (634, 0), (654, 35), (820, 33), (983, 35), (984, 0),
           (1008, 12), (1032, 0), (1080, 0), (1104, 0), (1116, -2),
           (1132, 2), (1152, 0), (1174, -1), (1196, 0), (1207, 0)]
PUFF_O = [(0, 0), (456, 0), (480, 100), (520, 80), (544, 0), (564, 0),
          (1207, 0)]
PUFF_S = [(0, [40, 40]), (456, [40, 40]), (480, [100, 100]),
          (520, [120, 120]), (544, [40, 40]), (564, [40, 40]),
          (1207, [40, 40])]
PUFF_P = [(0, [0, 0]), (456, [0, 0]), (480, [2, -2]), (544, [6, -4]),
          (564, [0, 0]), (1207, [0, 0])]
BROW_L_R = [(0, 0), (564, 0), (584, -12), (614, -12), (634, 0), (654, 0),
            (1207, 0)]

MARKERS = [
    {"tm": 0, "cm": "idle", "dr": 192},
    {"tm": 192, "cm": "hover", "dr": 96},
    {"tm": 288, "cm": "open_mouth", "dr": 48},
    {"tm": 336, "cm": "eat", "dr": 120},
    {"tm": 456, "cm": "burp_success", "dr": 108},
    {"tm": 564, "cm": "fail_shake", "dr": 90},
    {"tm": 654, "cm": "sleep", "dr": 330},
    {"tm": 984, "cm": "wake", "dr": 96},
    {"tm": 1080, "cm": "idle_blink", "dr": 24},
    {"tm": 1104, "cm": "idle_look", "dr": 48},
    {"tm": 1152, "cm": "idle_tail", "dr": 54},
]


def find_group(shapes, name):
    for item in shapes:
        if item.get("ty") == "gr" and item.get("nm") == name:
            return item
        if item.get("ty") == "gr":
            found = find_group(item.get("it", []), name)
            if found:
                return found
    return None


def apply_tracks(layers, P):
    by_ind = {lay["ind"]: lay for lay in layers}

    def set_ks(ind, **props):
        for key, points in props.items():
            by_ind[ind]["ks"][key] = track(points)

    def set_p(ind, points):
        px, py = P[by_ind[ind]["nm"]]
        by_ind[ind]["ks"]["p"] = track(
            [(f, [px + v[0], py + v[1]]) for f, v in points])

    def set_group_o(ind, name, points):
        lay = find_group(by_ind[ind]["shapes"], name)
        if lay is None:
            raise SystemExit(f"group {name} not found in layer {ind}")
        lay["it"][-1]["o"] = track(points)

    for ind in (1, 2):
        set_group_o(ind, "open", EYE_OPEN_O)
        set_group_o(ind, "lash_happy", LASH_HAPPY_O)
        set_group_o(ind, "lash_sleep", LASH_SLEEP_O)
    set_group_o(3, "smile", SMILE_O)
    set_group_o(3, "open_mouth", MOUTH_OPEN_O)
    set_ks(4, o=PUFF_O, s=PUFF_S)
    set_p(4, PUFF_P)
    set_ks(5, r=ARM_L_R)
    set_ks(6, r=ARM_R_R)
    set_ks(7, r=BROW_L_R)
    set_ks(8, r=[(f, -v) for f, v in BROW_L_R])
    set_ks(9, r=HEAD_R)
    set_p(9, HEAD_P)
    set_ks(12, r=WING_L_R)
    set_ks(13, r=[(f, -v) for f, v in WING_L_R])
    set_ks(14, r=TAIL_R)
    set_ks(17, s=[(f, [100, v]) for f, v in BODY_S])


def main():
    layers, by_part, P = build()
    apply_tracks(layers, P)
    doc = {
        "v": "5.7.4", "fr": FPS, "w": 512, "h": 512, "ip": 0, "op": 1207,
        "nm": "draky-v2-candidate", "ddd": 0,
        "assets": [], "markers": MARKERS, "layers": layers,
    }
    with open(OUT_PATH, "w") as fh:
        json.dump(doc, fh, separators=(",", ":"), sort_keys=False)
    size = os.path.getsize(OUT_PATH)
    print(f"wrote {OUT_PATH} ({size / 1024:.0f} KiB)")
    print("part -> path count")
    for part in sorted(by_part, key=lambda p: (-len(by_part[p]), p)):
        print(f"  {part:12s} {len(by_part[part]):3d}")
    print(f"  {'background':12s} {len(by_part['background']):3d} (excluded)")
    print(f"  {'outline':12s} {len(by_part['outline']):3d} (not used)")


if __name__ == "__main__":
    main()
