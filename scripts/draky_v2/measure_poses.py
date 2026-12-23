#!/usr/bin/env python3
"""Measure world-space positions of key markers in the Draky Lottie candidate.

Loads target/draky-candidate.json and, for sampled frames of each marker,
computes the world-space position of: left paw tip, right paw tip, mouth
centre, head centre, hip/body bottom, feet bottom, tail tip.

The full parent chain is applied with the standard Lottie composition: a
child layer's transform is applied first (in the parent's coordinate space),
then the parent's transform, up to the root.  i.e. for a chain
root -> ... -> parent -> layer the world point is

    M_root · ... · M_parent · M_layer · local

so the loop below walks from the layer up to the root and applies each
layer's anchor/scale/rotation/position matrix in that order.  (The previous
revision applied the root matrix first, which is wrong whenever a parent is
scaled or rotated — it mis-placed every child of the squashing sleep body.)

Landmarks are taken in rest pose from the layer's own shape vertices:
  * paw tip   = lowest vertex of the arm layer (mean x of the bottom vertices)
  * mouth     = centre of the visible "smile" group (the layer also carries a
                fail-only frown group whose stray path must not skew the box)
  * head      = centre of the head layer's vertex bounding box
  * body bottom / feet bottom = lowest vertex (x fixed at the body centre)
  * tail tip  = leftmost vertex (mean y of the left vertices)

Prints one table per marker (idle / eat / sleep) at four frames, then the
acceptance checks for the eat and sleep poses.

Run: python3 scripts/draky_v2/measure_poses.py
"""
import json
import math
from pathlib import Path

CANDIDATE_PATH = Path(__file__).resolve().parent.parent.parent / "target" / "draky-candidate.json"

# Markers we report on, and the four sample frames used for each.
REPORT_MARKERS = ("idle", "eat", "sleep")
GROUND_LINE = 485.0  # feet rest here per docs/design/draky-lottie.md (~95% of 512)


def load_candidate(path=CANDIDATE_PATH):
    with open(path) as fh:
        return json.load(fh)


# --------------------------------------------------------------------------
# keyframe interpolation (linear; the eased bezier is close enough for checks)
# --------------------------------------------------------------------------
def _static(track):
    if isinstance(track, dict):
        return track.get("k")
    return track


def interp_value(track, frame):
    """Interpolate a Lottie transform property (static or animated) at frame."""
    if track is None:
        return None
    if not isinstance(track, dict) or not track.get("a"):
        return _static(track)
    kfs = track.get("k", [])
    if not kfs:
        return None
    if frame <= kfs[0]["t"]:
        return kfs[0]["s"]
    if frame >= kfs[-1]["t"]:
        return kfs[-1]["s"]
    for i in range(len(kfs) - 1):
        if kfs[i]["t"] <= frame <= kfs[i + 1]["t"]:
            t0, s0 = kfs[i]["t"], kfs[i]["s"]
            t1, s1 = kfs[i + 1]["t"], kfs[i + 1]["s"]
            if t1 == t0:
                return s1
            alpha = (frame - t0) / (t1 - t0)
            if isinstance(s0, list):
                return [s0[j] + alpha * (s1[j] - s0[j]) for j in range(len(s0))]
            return s0 + alpha * (s1 - s0)
    return kfs[-1]["s"]


def layer_transform(layer, frame):
    ks = layer.get("ks", {})
    a = interp_value(ks.get("a"), frame) or [0, 0, 0]
    p = interp_value(ks.get("p"), frame) or [0, 0, 0]
    s = interp_value(ks.get("s"), frame) or [100, 100]
    r = interp_value(ks.get("r"), frame) or 0
    return {
        "anchor": (a[0], a[1]),
        "pos": (p[0], p[1]),
        "scale": (s[0] / 100.0, s[1] / 100.0),
        "rot": math.radians(r) if isinstance(r, (int, float)) else 0.0,
        "rot_deg": r if isinstance(r, (int, float)) else 0.0,
    }


def apply_matrix(tf, x, y):
    ax, ay = tf["anchor"]
    x -= ax
    y -= ay
    x *= tf["scale"][0]
    y *= tf["scale"][1]
    c, s = math.cos(tf["rot"]), math.sin(tf["rot"])
    xr = x * c - y * s
    yr = x * s + y * c
    return xr + tf["pos"][0], yr + tf["pos"][1]


def parent_chain(layers_by_ind, ind):
    """Chain from the layer up to the root: [layer, parent, ..., root]."""
    chain = []
    cur = ind
    seen = set()
    while cur is not None and cur in layers_by_ind and cur not in seen:
        chain.append(cur)
        seen.add(cur)
        cur = layers_by_ind[cur].get("parent")
    return chain


def world_position(layers_by_ind, ind, local_point, frame):
    """World position of a rest-pose local point through the full parent chain.

    Standard Lottie order: the layer's own matrix is applied first, then each
    ancestor's matrix out to the root (M_root · ... · M_layer · local).
    """
    x, y = local_point
    for ancestor in parent_chain(layers_by_ind, ind):
        tf = layer_transform(layers_by_ind[ancestor], frame)
        x, y = apply_matrix(tf, x, y)
    return (x, y)


# --------------------------------------------------------------------------
# rest-pose landmarks from shape vertices
# --------------------------------------------------------------------------
def group_vertices(shapes, name=None):
    """Vertices of a named group, or of the whole shape tree when name is None."""
    out = []

    def walk(item):
        if not isinstance(item, dict):
            return
        if item.get("ty") == "gr":
            if name is None or item.get("nm") == name:
                for sub in item.get("it", []):
                    walk(sub)
            elif name is not None:
                # still descend so a missing named group yields nothing
                pass
        elif item.get("ty") == "sh":
            k = item.get("ks", {})
            kk = k.get("k") if isinstance(k, dict) else k
            if isinstance(kk, dict):
                out.extend(v[:2] for v in kk.get("v", []))

    for s in shapes:
        walk(s)
    return out


def bbox_centre(verts):
    xs = [p[0] for p in verts]
    ys = [p[1] for p in verts]
    return ((min(xs) + max(xs)) / 2.0, (min(ys) + max(ys)) / 2.0)


def lowest_point(verts, band=5.0):
    ys = [p[1] for p in verts]
    low = max(ys)
    xs = [p[0] for p in verts if p[1] >= low - band]
    return (sum(xs) / len(xs), low)


def leftmost_point(verts, band=5.0):
    xs = [p[0] for p in verts]
    left = min(xs)
    ys = [p[1] for p in verts if p[0] <= left + band]
    return (left, sum(ys) / len(ys))


def build_landmarks(layers_by_name):
    lm = {}
    head_v = group_vertices(layers_by_name["head"]["shapes"])
    lm["head_centre"] = bbox_centre(head_v)
    lm["head_bottom"] = (lm["head_centre"][0], max(p[1] for p in head_v))

    # Mouth: prefer the visible smile group; fall back to the whole layer.
    mouth_layer = layers_by_name["mouth"]
    smile_v = group_vertices(mouth_layer["shapes"], "smile")
    mv = smile_v if smile_v else group_vertices(mouth_layer["shapes"])
    lm["mouth_centre"] = bbox_centre(mv)

    lm["paw_left"] = lowest_point(group_vertices(layers_by_name["arm_left"]["shapes"]))
    lm["paw_right"] = lowest_point(group_vertices(layers_by_name["arm_right"]["shapes"]))

    body_v = group_vertices(layers_by_name["body"]["shapes"])
    lm["body_bottom"] = (256.0, max(p[1] for p in body_v))
    lm["torso_top"] = (256.0, min(p[1] for p in body_v))

    feet_v = group_vertices(layers_by_name["feet"]["shapes"])
    lm["feet_bottom"] = (256.0, max(p[1] for p in feet_v))

    lm["tail_tip"] = leftmost_point(group_vertices(layers_by_name["tail"]["shapes"]))
    return lm


# --------------------------------------------------------------------------
# reporting
# --------------------------------------------------------------------------
def sample_frames(marker):
    tm, dr = marker["tm"], marker["dr"]
    return [tm, tm + dr // 4, tm + dr // 2, tm + dr - 1]


def measure(data, lm):
    layers = data["layers"]
    layers_by_ind = {lay["ind"]: lay for lay in layers}
    layers_by_name = {lay["nm"]: lay for lay in layers}
    markers = {m["cm"]: m for m in data.get("markers", [])}

    # landmark -> (layer name, local point)
    targets = [
        ("paw L", "arm_left", lm["paw_left"]),
        ("paw R", "arm_right", lm["paw_right"]),
        ("mouth", "mouth", lm["mouth_centre"]),
        ("head", "head", lm["head_centre"]),
        ("body bot", "body", lm["body_bottom"]),
        ("feet bot", "feet", lm["feet_bottom"]),
        ("tail tip", "tail", lm["tail_tip"]),
    ]

    print("=" * 100)
    print("Draky v2 pose measurements (world space, 512px canvas, ground line y=485)")
    print("=" * 100)
    print("Rest-pose landmarks:")
    for label, _, pt in targets:
        print(f"  {label:9s} ({pt[0]:6.1f}, {pt[1]:6.1f})")
    print(f"  {'torso top':9s} ({lm['torso_top'][0]:6.1f}, {lm['torso_top'][1]:6.1f})")

    results = {}
    for cm in REPORT_MARKERS:
        if cm not in markers:
            continue
        frames = sample_frames(markers[cm])
        results[cm] = {}
        print(f"\n{cm.upper()}  (marker tm={markers[cm]['tm']} dr={markers[cm]['dr']})")
        header = "  frame | " + " | ".join(f"{lab:>15s}" for lab, _, _ in targets)
        print(header)
        print("  " + "-" * (len(header) - 2))
        for fr in frames:
            cells = []
            for lab, lname, pt in targets:
                ind = layers_by_name[lname]["ind"]
                wp = world_position(layers_by_ind, ind, pt, fr)
                results[cm].setdefault(fr, {})[lab] = wp
                cells.append(f"({wp[0]:6.1f},{wp[1]:6.1f})")
            print(f"  {fr:5d} | " + " | ".join(f"{c:>15s}" for c in cells))
    return results, layers_by_ind, layers_by_name, markers


def check_eat(results, layers_by_ind, layers_by_name):
    print("\n" + "=" * 100)
    print("EAT checks: both paw tips within 45px of the mouth centre and below it")
    print("=" * 100)
    ok = True
    for fr, row in sorted(results.get("eat", {}).items()):
        m = row["mouth"]
        dl = math.hypot(row["paw L"][0] - m[0], row["paw L"][1] - m[1])
        dr = math.hypot(row["paw R"][0] - m[0], row["paw R"][1] - m[1])
        below_l = row["paw L"][1] > m[1]
        below_r = row["paw R"][1] > m[1]
        good = dl <= 45 and dr <= 45 and below_l and below_r
        ok = ok and good
        print(f"  f{fr:4d}  mouth({m[0]:6.1f},{m[1]:6.1f})  "
              f"L d={dl:5.1f} below={below_l}   R d={dr:5.1f} below={below_r}   "
              f"{'OK' if good else 'FAIL'}")
    # chew bob of the head: peak-to-peak of head centre y across the eat clip
    ys = [row["head"][1] for _, row in sorted(results.get("eat", {}).items())]
    if len(ys) >= 2:
        bob = max(ys) - min(ys)
        print(f"  head chew bob (sampled peak-to-peak): {bob:.1f}px  "
              f"{'OK (3-8px)' if 3 <= bob <= 8 else 'check'}")
    print(f"  eat paws: {'PASS' if ok else 'FAIL'}")
    return ok


def check_sleep(results, layers_by_ind, layers_by_name, lm, data):
    print("\n" + "=" * 100)
    print("SLEEP checks")
    print("=" * 100)
    idle = results.get("idle", {})
    idle_body_y = next(iter(idle.values()))["body bot"][1] if idle else None
    idle_head_y = next(iter(idle.values()))["head"][1] if idle else None

    head_ind = layers_by_name["head"]["ind"]
    body_ind = layers_by_name["body"]["ind"]
    # True geometric overlap: lowest world point of ANY head vertex vs highest
    # world point of ANY body (torso/neck-wedge) vertex. Rotation moves the
    # head's lowest point, so a single rest-pose vertex is not enough.
    head_v = group_vertices(layers_by_name["head"]["shapes"])
    body_v = group_vertices(layers_by_name["body"]["shapes"])
    ok_overlap = True
    ok_feet = True
    for fr, row in sorted(results.get("sleep", {}).items()):
        head_ys = [world_position(layers_by_ind, head_ind, p, fr)[1] for p in head_v]
        body_ys = [world_position(layers_by_ind, body_ind, p, fr)[1] for p in body_v]
        hb = max(head_ys)   # lowest point of the head (the chin)
        tt = min(body_ys)   # highest point of the torso/neck wedge
        overlap = hb - tt   # >0 means the head reaches below the torso top
        fb = row["feet bot"][1]
        feet_ok = abs(fb - GROUND_LINE) <= 4.0
        ok_overlap = ok_overlap and overlap >= 15.0
        ok_feet = ok_feet and feet_ok
        print(f"  f{fr:4d}  head_bot y={hb:6.1f}  torso_top y={tt:6.1f}  "
              f"overlap={overlap:5.1f}px {'OK' if overlap >= 15 else 'FAIL'}   "
              f"feet_bot y={fb:6.1f} {'OK' if feet_ok else 'FAIL'}")

    sleep_rows = [row for _, row in sorted(results.get("sleep", {}).items())]
    if sleep_rows and idle_body_y is not None:
        body_drop = sleep_rows[0]["body bot"][1] - idle_body_y
        head_drop = sleep_rows[0]["head"][1] - idle_head_y
        print(f"  body bottom lowered vs idle: {body_drop:.1f}px  "
              f"{'OK (>=40)' if body_drop >= 40 else 'FAIL'}")
        print(f"  head lowered vs idle:        {head_drop:.1f}px  "
              f"{'OK (>=25)' if head_drop >= 25 else 'FAIL'}")
    # head tilt from the rotation track
    head_r = layers_by_name["head"]["ks"].get("r")
    tilts = [interp_value(head_r, fr) for fr in sorted(results.get("sleep", {}))]
    if tilts:
        tmin, tmax = min(tilts), max(tilts)
        print(f"  head tilt: {tmin:.1f}..{tmax:.1f} deg  "
              f"{'OK (8-20)' if 8 <= tmin and tmax <= 20 else 'FAIL'}")
    # breathing scale from the body scale track
    body_s = layers_by_name["body"]["ks"].get("s")
    scales = [interp_value(body_s, fr)[1] for fr in sorted(results.get("sleep", {}))]
    if scales:
        smin, smax = min(scales), max(scales)
        pct = smax - smin
        print(f"  breathing scale: {smin:.0f}..{smax:.0f}%  (swing {pct:.0f}%)  "
              f"{'OK (1-3%)' if 1 <= pct <= 3 else 'check'}")
    print(f"  sleep overlap: {'PASS' if ok_overlap else 'FAIL'}   "
          f"feet on ground: {'PASS' if ok_feet else 'FAIL'}")
    return ok_overlap and ok_feet


def main():
    data = load_candidate()
    layers_by_name = {lay["nm"]: lay for lay in data["layers"]}
    lm = build_landmarks(layers_by_name)
    results, layers_by_ind, _, markers = measure(data, lm)
    eat_ok = check_eat(results, layers_by_ind, layers_by_name)
    sleep_ok = check_sleep(results, layers_by_ind, layers_by_name, lm, data)
    print("\n" + "=" * 100)
    print(f"OVERALL: eat={'PASS' if eat_ok else 'FAIL'}  sleep={'PASS' if sleep_ok else 'FAIL'}")


if __name__ == "__main__":
    main()