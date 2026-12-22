#!/usr/bin/env python3
"""Common SVG parsing, part assignment, Lottie helpers, and layer assembly."""
import re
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


def find_group(shapes, name):
    for item in shapes:
        if item.get("ty") == "gr" and item.get("nm") == name:
            return item
        if item.get("ty") == "gr":
            found = find_group(item.get("it", []), name)
            if found:
                return found
    return None


def parse_svg(svg_path=SVG_PATH):
    """Parse SVG, return (paths, parsed, by_part)."""
    tree = ET.parse(svg_path)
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

    return paths, parsed, by_part