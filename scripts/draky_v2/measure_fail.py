#!/usr/bin/env python3
"""Measure the fail marker of target/draky-candidate.json by numbers.

For 4 frames inside the fail_shake marker prints:
- mouth layer: opacity of smile / open_mouth / frown groups, and for the
  visible shape (the frown) its end points, midpoint, lowest and highest
  point in world space
- brows: inner and outer end heights (world space) + raise vs idle
- eyes: which layers are visible (opacity) and the pupil (layer) shift
- sweat drop: world centre, slide offset, opacity, fill colour
- head shake amplitude/cycles, shoulder drop, and a return check that every
  fail track equals its idle value at the marker end.
"""
import json
import math
from pathlib import Path

CANDIDATE_PATH = Path(__file__).parent.parent.parent / "target" / "draky-candidate.json"


def load_candidate():
    with open(CANDIDATE_PATH) as f:
        return json.load(f)


def interp_value(track, frame):
    """Interpolate a Lottie property (static or keyframed) at a frame."""
    if track is None:
        return None
    if isinstance(track, dict) and track.get("a") == 1:
        kfs = track.get("k", [])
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
                a = (frame - t0) / (t1 - t0)
                if isinstance(s0, list):
                    return [s0[j] + a * (s1[j] - s0[j]) for j in range(len(s0))]
                return s0 + a * (s1 - s0)
        return kfs[-1]["s"]
    if isinstance(track, dict):
        return track.get("k")
    return track


def get_layer_transform(layer, frame):
    ks = layer.get("ks", {})
    anchor = interp_value(ks.get("a"), frame) or [0, 0]
    pos = interp_value(ks.get("p"), frame) or [0, 0]
    scale = interp_value(ks.get("s"), frame) or [100, 100]
    rot = interp_value(ks.get("r"), frame) or 0
    return {
        "pos": list(pos)[:2],
        "scale": [scale[0] / 100.0, scale[1] / 100.0],
        "rot": math.radians(rot),
        "anchor": list(anchor)[:2],
    }


def build_parent_chain(layers, layer_ind):
    by_ind = {lay["ind"]: lay for lay in layers}
    chain = []
    current = layer_ind
    while current in by_ind:
        chain.append(current)
        current = by_ind[current].get("parent")
    return list(reversed(chain))


def compute_world_position(layer_ind, local_point, frame, layers):
    """World position of a local point through the parent chain."""
    by_ind = {lay["ind"]: lay for lay in layers}
    x, y = local_point
    for ind in build_parent_chain(layers, layer_ind):
        ks = get_layer_transform(by_ind[ind], frame)
        x -= ks["anchor"][0]
        y -= ks["anchor"][1]
        x *= ks["scale"][0]
        y *= ks["scale"][1]
        cos_r, sin_r = math.cos(ks["rot"]), math.sin(ks["rot"])
        x, y = x * cos_r - y * sin_r, x * sin_r + y * cos_r
        x += ks["pos"][0]
        y += ks["pos"][1]
    return (x, y)


def find_group(shapes, name):
    for item in shapes:
        if item.get("ty") == "gr":
            if item.get("nm") == name:
                return item
            found = find_group(item.get("it", []), name)
            if found:
                return found
    return None


def get_group_opacity(layer, group_name, frame):
    grp = find_group(layer.get("shapes", []), group_name)
    if not grp:
        return None
    return interp_value(grp["it"][-1].get("o"), frame)


def get_frown_curve(layer):
    """Reconstruct the frown cubic (A, C1, C2, B) from the frown_mouth group."""
    grp = find_group(layer.get("shapes", []), "frown_mouth")
    if not grp:
        return None
    for it in grp["it"]:
        if it.get("ty") == "sh":
            k = it["ks"]["k"]
            A, B = k["v"][0], k["v"][1]
            c1o, c2i = k["o"][0], k["i"][1]
            C1 = (A[0] + c1o[0], A[1] + c1o[1])
            C2 = (B[0] + c2i[0], B[1] + c2i[1])
            return (A, C1, C2, B)
    return None


def bez(curve, t):
    A, C1, C2, B = curve
    mt = 1 - t
    x = mt**3 * A[0] + 3 * mt**2 * t * C1[0] + 3 * mt * t**2 * C2[0] + t**3 * B[0]
    y = mt**3 * A[1] + 3 * mt**2 * t * C1[1] + 3 * mt * t**2 * C2[1] + t**3 * B[1]
    return (x, y)


def get_part_vertices(layer):
    verts = []

    def walk(item):
        if not isinstance(item, dict):
            return
        if item.get("ty") == "gr":
            for it in item.get("it", []):
                walk(it)
        elif item.get("ty") == "sh":
            kk = item.get("ks", {}).get("k")
            if isinstance(kk, dict):
                for v in kk.get("v", []):
                    verts.append(v[:2])

    for s in layer.get("shapes", []):
        walk(s)
    return verts


def get_sweat_body_fill(layer, frame):
    grp = find_group(layer.get("shapes", []), "sweat_body")
    if not grp:
        return None
    for it in grp["it"]:
        if it.get("ty") == "fl":
            c = interp_value(it.get("c"), frame)
            if isinstance(c, list) and len(c) >= 3:
                return tuple(round(x * 255) for x in c[:3])
    return None


def get_sweat_body_ellipse(layer):
    grp = find_group(layer.get("shapes", []), "sweat_body")
    if not grp:
        return None
    for it in grp["it"]:
        if it.get("ty") == "el":
            return interp_value(it.get("p"), frame=0)[:2]
    return None


def flatten(value):
    if isinstance(value, list):
        out = []
        for v in value:
            out.extend(flatten(v))
        return out
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        return [float(value)]
    return []


def measure_fail():
    data = load_candidate()
    layers = data.get("layers", [])
    markers = data.get("markers", [])
    by_name = {lay.get("nm"): lay for lay in layers}

    fail_marker = next((m for m in markers if m["cm"] == "fail_shake"), None)
    if not fail_marker:
        print("ERROR: fail_shake marker not found")
        return
    tm, dr = fail_marker["tm"], fail_marker["dr"]
    frames = [tm, tm + dr // 4, tm + dr // 2, tm + dr - 1]
    idle_frame = tm  # marker start equals idle by design

    print("Draky Fail Marker Measurements")
    print("=" * 90)
    print(f"Canvas: {data.get('w')}x{data.get('h')}, FPS: {data.get('fr')}, "
          f"Total frames: {data.get('op')}")
    print(f"Fail marker: tm={tm}, dr={dr}; sample frames: {frames}")

    # ---- mouth ----------------------------------------------------------
    mouth = by_name.get("mouth")
    frown_curve = get_frown_curve(mouth) if mouth else None
    print("\n" + "=" * 90)
    print("MOUTH (visible shape = frown; smile/open_mouth must be hidden):")
    for frame in frames:
        smile_o = get_group_opacity(mouth, "smile", frame)
        open_o = get_group_opacity(mouth, "open_mouth", frame)
        frown_o = get_group_opacity(mouth, "frown_mouth", frame)
        print(f"  Frame {frame}: smile_o={smile_o}, open_mouth_o={open_o}, "
              f"frown_o={frown_o}")
        if frown_curve and (frown_o or 0) > 0:
            A, C1, C2, B = frown_curve
            samples = [bez(frown_curve, t / 20.0) for t in range(21)]
            mid = bez(frown_curve, 0.5)
            hi = min(samples, key=lambda p: p[1])
            lo = max(samples, key=lambda p: p[1])
            ind = mouth["ind"]
            aw = compute_world_position(ind, A, frame, layers)
            bw = compute_world_position(ind, B, frame, layers)
            mw = compute_world_position(ind, mid, frame, layers)
            hw = compute_world_position(ind, hi, frame, layers)
            lw = compute_world_position(ind, lo, frame, layers)
            print(f"    end points (world): left=({aw[0]:.1f}, {aw[1]:.1f})  "
                  f"right=({bw[0]:.1f}, {bw[1]:.1f})")
            print(f"    midpoint:           ({mw[0]:.1f}, {mw[1]:.1f})")
            print(f"    highest (min y):    ({hw[0]:.1f}, {hw[1]:.1f})")
            print(f"    lowest  (max y):    ({lw[0]:.1f}, {lw[1]:.1f})")
            frown_ok = mw[1] < aw[1] and mw[1] < bw[1]
            print(f"    frown (middle higher than both corners)? {frown_ok}")

    # ---- brows ------------------------------------------------------------
    print("\n" + "=" * 90)
    print("BROWS (inner/outer end heights, world space):")
    for brow_name in ("brow_left", "brow_right"):
        brow = by_name.get(brow_name)
        verts = get_part_vertices(brow)
        if brow_name == "brow_left":
            inner = max(verts, key=lambda p: p[0])
            outer = min(verts, key=lambda p: p[0])
        else:
            inner = min(verts, key=lambda p: p[0])
            outer = max(verts, key=lambda p: p[0])
        idle_inner_y = compute_world_position(brow["ind"], inner, idle_frame, layers)[1]
        idle_outer_y = compute_world_position(brow["ind"], outer, idle_frame, layers)[1]
        print(f"  {brow_name}: idle inner y={idle_inner_y:.1f}, "
              f"outer y={idle_outer_y:.1f}")
        for frame in frames:
            iw = compute_world_position(brow["ind"], inner, frame, layers)
            ow = compute_world_position(brow["ind"], outer, frame, layers)
            raise_i = idle_inner_y - iw[1]
            print(f"    Frame {frame}: inner y={iw[1]:6.1f} (raised "
                  f"{raise_i:4.1f}px vs idle), outer y={ow[1]:6.1f}, "
                  f"inner-higher-than-outer? {iw[1] < ow[1]}")

    # ---- eyes -------------------------------------------------------------
    print("\n" + "=" * 90)
    print("EYES (visible layers + pupil shift):")
    for eye_name in ("eyes_left", "eyes_right"):
        eye = by_name.get(eye_name)
        print(f"  {eye_name}:")
        for frame in frames:
            open_o = get_group_opacity(eye, "open", frame)
            lh_o = get_group_opacity(eye, "lash_happy", frame)
            ls_o = get_group_opacity(eye, "lash_sleep", frame)
            pos = get_layer_transform(eye, frame)["pos"]
            idle_pos = get_layer_transform(eye, idle_frame)["pos"]
            shift = pos[1] - idle_pos[1]
            print(f"    Frame {frame}: open={open_o}, lash_happy={lh_o}, "
                  f"lash_sleep={ls_o}, pos=({pos[0]:.1f}, {pos[1]:.1f}), "
                  f"down-shift={shift:.1f}px")

    # ---- sweat drop -------------------------------------------------------
    print("\n" + "=" * 90)
    print("SWEAT DROP:")
    sweat = by_name.get("sweat")
    if sweat:
        anchor = get_layer_transform(sweat, 0)["anchor"]
        ell = get_sweat_body_ellipse(sweat)
        for frame in frames:
            o = interp_value(sweat["ks"].get("o"), frame)
            p = interp_value(sweat["ks"].get("p"), frame)
            slide_y = p[1] - anchor[1]
            centre = compute_world_position(sweat["ind"], ell, frame, layers)
            colour = get_sweat_body_fill(sweat, frame)
            print(f"    Frame {frame}: opacity={o}, world centre="
                  f"({centre[0]:.1f}, {centre[1]:.1f}), slide={slide_y:.1f}px, "
                  f"fill={colour}")
    else:
        print("  No sweat layer found")

    # ---- head shake / shoulders -------------------------------------------
    print("\n" + "=" * 90)
    print("HEAD SHAKE / SHOULDERS:")
    head = by_name.get("head")
    r_track = head["ks"].get("r", {})
    fail_kfs = [(kf["t"], kf["s"]) for kf in r_track.get("k", [])
                if tm <= kf["t"] < tm + dr]
    amps = [abs(v) for _, v in fail_kfs if v != 0]
    signs = [1 if v > 0 else -1 for _, v in fail_kfs if v != 0]
    peaks = sum(1 for i in range(1, len(signs)) if signs[i] != signs[i - 1]) + 1
    print(f"  Head: max amplitude={max(amps):.1f} deg, "
          f"cycles~{peaks / 2:.1f}, keyframes in window={len(fail_kfs)}")
    body = by_name.get("body")
    for frame in frames:
        scale = get_layer_transform(body, frame)["scale"]
        drop = 237 * (1 - scale[1])
        print(f"  Frame {frame}: body Y scale={scale[1] * 100:.1f}%, "
              f"shoulder drop~{drop:.1f}px")

    # ---- return check ------------------------------------------------------
    print("\n" + "=" * 90)
    print("RETURN CHECK (fail tracks at marker end vs idle):")
    checks = [
        ("head", "r"), ("head", "p"),
        ("brow_left", "r"), ("brow_left", "p"),
        ("brow_right", "r"), ("brow_right", "p"),
        ("eyes_left", "p"), ("eyes_right", "p"),
        ("arm_left", "r"), ("arm_right", "r"),
        ("body", "s"), ("body", "p"),
        ("sweat", "o"), ("sweat", "p"),
    ]
    worst = 0.0
    worst_path = ""
    for lay_name, prop in checks:
        lay = by_name.get(lay_name)
        if not lay:
            continue
        track = lay["ks"].get(prop)
        v_end = interp_value(track, tm + dr - 1)
        v_idle = interp_value(track, idle_frame)
        a, b = flatten(v_end), flatten(v_idle)
        if len(a) != len(b):
            continue
        for x, y in zip(a, b):
            if abs(x - y) > worst:
                worst, worst_path = abs(x - y), f"{lay_name}/{prop}"
    for grp_name in ("smile", "open_mouth", "frown_mouth"):
        v_end = get_group_opacity(mouth, grp_name, tm + dr - 1)
        v_idle = get_group_opacity(mouth, grp_name, idle_frame)
        if v_end is not None and abs(v_end - v_idle) > worst:
            worst, worst_path = abs(v_end - v_idle), f"mouth/{grp_name}"
    print(f"  Max |end - idle| across fail tracks: {worst:.2f} "
          f"({worst_path or 'all equal'})")


if __name__ == "__main__":
    measure_fail()