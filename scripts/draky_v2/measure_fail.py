#!/usr/bin/env python3
"""Measure fail marker face and body positions in the Draky Lottie candidate.

Reads target/draky-candidate.json and prints for 4 frames inside the fail marker:
- Mouth layer: end points and lowest/highest point of visible stroke/shape (world space)
- Brows: inner and outer end heights
- Eye layers: which are visible (opacity)
- Sweat drop: position and opacity
"""
import json
import math
from pathlib import Path

CANDIDATE_PATH = Path(__file__).parent.parent.parent / "target" / "draky-candidate.json"


def load_candidate():
    with open(CANDIDATE_PATH) as f:
        return json.load(f)


def interp_value(track, frame):
    """Interpolate a Lottie transform track at a given frame."""
    if not track:
        return None
    
    # Static value
    if isinstance(track, (int, float)):
        return track
    if isinstance(track, list) and track and not isinstance(track[0], dict):
        return track
    
    # Animated track
    kfs = track.get("k", []) if isinstance(track, dict) else track
    if not kfs or not isinstance(kfs[0], dict):
        return track.get("k") if isinstance(track, dict) else track
    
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
            # Linear interpolation
            alpha = (frame - t0) / (t1 - t0)
            if isinstance(s0, list):
                return [s0[j] + alpha * (s1[j] - s0[j]) for j in range(len(s0))]
            return s0 + alpha * (s1 - s0)
    
    return kfs[-1]["s"]


def get_layer_transform(layer, frame):
    """Extract position, scale, rotation, anchor at a specific frame."""
    ks = layer.get("ks", {})
    
    anchor = interp_value(ks.get("a"), frame)
    if isinstance(anchor, list):
        anchor = anchor[:2]
    else:
        anchor = [0, 0]
    
    pos = interp_value(ks.get("p"), frame)
    if isinstance(pos, list):
        pos = pos[:2]
    else:
        pos = [0, 0]
    
    scale = interp_value(ks.get("s"), frame)
    if isinstance(scale, list):
        scale = [scale[0] / 100.0, scale[1] / 100.0]
    else:
        scale = [1.0, 1.0]
    
    rot = interp_value(ks.get("r"), frame)
    rot_rad = math.radians(rot) if rot else 0
    
    return {
        "pos": pos,
        "scale": scale,
        "rot": rot_rad,
        "anchor": anchor
    }


def build_parent_chain(layers, layer_ind):
    """Build the chain from root to the given layer."""
    by_ind = {lay["ind"]: lay for lay in layers}
    chain = []
    current = layer_ind
    while current in by_ind:
        chain.append(current)
        current = by_ind[current].get("parent")
    return list(reversed(chain))


def compute_world_position(layer_ind, local_point, frame, layers):
    """Compute world position of a local point through the parent chain."""
    by_ind = {lay["ind"]: lay for lay in layers}
    chain = build_parent_chain(layers, layer_ind)
    
    x, y = local_point
    for ind in chain:
        lay = by_ind[ind]
        ks = get_layer_transform(lay, frame)
        
        # Translate by -anchor
        x -= ks["anchor"][0]
        y -= ks["anchor"][1]
        
        # Apply scale
        x *= ks["scale"][0]
        y *= ks["scale"][1]
        
        # Apply rotation
        cos_r = math.cos(ks["rot"])
        sin_r = math.sin(ks["rot"])
        x_rot = x * cos_r - y * sin_r
        y_rot = x * sin_r + y * cos_r
        x, y = x_rot, y_rot
        
        # Translate by position
        x += ks["pos"][0]
        y += ks["pos"][1]
    
    return (x, y)


def get_part_vertices(layer):
    """Get all shape vertices from a layer."""
    verts = []
    
    def walk(item):
        if not isinstance(item, dict):
            return
        if item.get("ty") == "gr":
            for it in item.get("it", []):
                walk(it)
        elif item.get("ty") == "sh":
            k = item.get("ks", {})
            kk = k.get("k") if isinstance(k, dict) else k
            if isinstance(kk, dict):
                for v in kk.get("v", []):
                    verts.append(v[:2])
    
    for s in layer.get("shapes", []):
        walk(s)
    
    return verts


def get_group_opacity(layer, group_name, frame):
    """Get opacity of a named group at a specific frame."""
    def find_group(shapes, name):
        for item in shapes:
            if item.get("ty") == "gr" and item.get("nm") == name:
                return item
            if item.get("ty") == "gr":
                found = find_group(item.get("it", []), name)
                if found:
                    return found
        return None
    
    grp = find_group(layer.get("shapes", []), group_name)
    if not grp:
        return None
    
    # Opacity is in the transform (last item)
    tr = grp["it"][-1]
    o_track = tr.get("o")
    return interp_value(o_track, frame)


def measure_fail():
    data = load_candidate()
    layers = data.get("layers", [])
    markers = data.get("markers", [])
    
    # Build layer index
    by_name = {lay.get("nm"): lay for lay in layers}
    
    # Find fail_shake marker
    fail_marker = None
    for m in markers:
        if m["cm"] == "fail_shake":
            fail_marker = m
            break
    
    if not fail_marker:
        print("ERROR: fail_shake marker not found")
        return
    
    tm = fail_marker["tm"]
    dr = fail_marker["dr"]
    
    # 4 frames: start, early, mid, end
    frames = [tm, tm + dr // 4, tm + dr // 2, tm + dr - 1]
    
    print("Draky Fail Marker Measurements")
    print("=" * 90)
    print(f"Canvas: {data.get('w')}x{data.get('h')}, FPS: {data.get('fr')}, Total frames: {data.get('op')}")
    print(f"Fail marker: tm={tm}, dr={dr}")
    print(f"Sample frames: {frames}")
    print()
    
    # Measure mouth layer
    mouth_layer = by_name.get("mouth")
    if mouth_layer:
        print("MOUTH LAYER:")
        mouth_verts = get_part_vertices(mouth_layer)
        if mouth_verts:
            # Get bounding box in local space
            xs = [p[0] for p in mouth_verts]
            ys = [p[1] for p in mouth_verts]
            local_min_x, local_max_x = min(xs), max(xs)
            local_min_y, local_max_y = min(ys), max(ys)
            
            # Check opacity of smile and open_mouth groups
            smile_o = get_group_opacity(mouth_layer, "smile", frames[1])
            open_mouth_o = get_group_opacity(mouth_layer, "open_mouth", frames[1])
            
            print(f"  Smile opacity at frame {frames[1]}: {smile_o}")
            print(f"  Open mouth opacity at frame {frames[1]}: {open_mouth_o}")
            
            # Compute world positions of mouth corners and center
            for frame in frames:
                # Left corner, right corner, center
                left_corner = compute_world_position(mouth_layer["ind"], (local_min_x, (local_min_y + local_max_y) / 2), frame, layers)
                right_corner = compute_world_position(mouth_layer["ind"], (local_max_x, (local_min_y + local_max_y) / 2), frame, layers)
                center = compute_world_position(mouth_layer["ind"], ((local_min_x + local_max_x) / 2, (local_min_y + local_max_y) / 2), frame, layers)
                
                # Lowest and highest points
                lowest_local = max(mouth_verts, key=lambda p: p[1])
                highest_local = min(mouth_verts, key=lambda p: p[1])
                lowest_world = compute_world_position(mouth_layer["ind"], lowest_local, frame, layers)
                highest_world = compute_world_position(mouth_layer["ind"], highest_local, frame, layers)
                
                print(f"\n  Frame {frame}:")
                print(f"    Left corner: ({left_corner[0]:6.1f}, {left_corner[1]:6.1f})")
                print(f"    Right corner: ({right_corner[0]:6.1f}, {right_corner[1]:6.1f})")
                print(f"    Center: ({center[0]:6.1f}, {center[1]:6.1f})")
                print(f"    Lowest point: ({lowest_world[0]:6.1f}, {lowest_world[1]:6.1f})")
                print(f"    Highest point: ({highest_world[0]:6.1f}, {highest_world[1]:6.1f})")
    
    # Measure brows
    print("\n" + "=" * 90)
    print("BROWS:")
    for brow_name in ["brow_left", "brow_right"]:
        brow_layer = by_name.get(brow_name)
        if brow_layer:
            brow_verts = get_part_vertices(brow_layer)
            if brow_verts:
                # Inner end = closer to face center (x=256), outer end = farther
                # brow_left is on left side (x < 256): inner = max x, outer = min x
                # brow_right is on right side (x > 256): inner = min x, outer = max x
                if brow_name == "brow_left":
                    inner_local = max(brow_verts, key=lambda p: p[0])  # rightmost = inner
                    outer_local = min(brow_verts, key=lambda p: p[0])  # leftmost = outer
                else:
                    inner_local = min(brow_verts, key=lambda p: p[0])  # leftmost = inner
                    outer_local = max(brow_verts, key=lambda p: p[0])  # rightmost = outer
                
                print(f"\n  {brow_name}:")
                for frame in frames:
                    inner_world = compute_world_position(brow_layer["ind"], inner_local, frame, layers)
                    outer_world = compute_world_position(brow_layer["ind"], outer_local, frame, layers)
                    print(f"    Frame {frame}: inner=({inner_world[0]:6.1f}, {inner_world[1]:6.1f}), outer=({outer_world[0]:6.1f}, {outer_world[1]:6.1f})")
    
    # Measure eyes
    print("\n" + "=" * 90)
    print("EYES:")
    for eye_name in ["eyes_left", "eyes_right"]:
        eye_layer = by_name.get(eye_name)
        if eye_layer:
            print(f"\n  {eye_name}:")
            for frame in frames:
                open_o = get_group_opacity(eye_layer, "open", frame)
                lash_happy_o = get_group_opacity(eye_layer, "lash_happy", frame)
                lash_sleep_o = get_group_opacity(eye_layer, "lash_sleep", frame)
                print(f"    Frame {frame}: open={open_o}, lash_happy={lash_happy_o}, lash_sleep={lash_sleep_o}")
    
    # Measure sweat drop (if exists in mouth layer or separate)
    print("\n" + "=" * 90)
    print("SWEAT DROP:")
    # Check if sweat is in mouth layer or separate layer
    sweat_layer = by_name.get("sweat")
    if sweat_layer:
        print(f"  Found separate sweat layer (ind={sweat_layer['ind']})")
        for frame in frames:
            sweat_o = interp_value(sweat_layer.get("ks", {}).get("o"), frame)
            sweat_p = interp_value(sweat_layer.get("ks", {}).get("p"), frame)
            print(f"    Frame {frame}: opacity={sweat_o}, position={sweat_p}")
    else:
        print(f"  No separate sweat layer found")
    
    # Measure frown mouth opacity
    print("\n" + "=" * 90)
    print("FROWN MOUTH:")
    mouth_layer = by_name.get("mouth")
    if mouth_layer:
        frown_o = get_group_opacity(mouth_layer, "frown_mouth", frames[1])
        print(f"  Frown mouth opacity at frame {frames[1]}: {frown_o}")
        
        # Measure frown geometry: middle vs corners
        # Find the frown_mouth group and get its path vertices
        def find_frown_verts(shapes):
            for item in shapes:
                if item.get("ty") == "gr" and item.get("nm") == "frown_mouth":
                    for it in item.get("it", []):
                        if it.get("ty") == "sh":
                            k = it.get("ks", {}).get("k")
                            if isinstance(k, dict):
                                return k.get("v", [])
                if item.get("ty") == "gr":
                    found = find_frown_verts(item.get("it", []))
                    if found:
                        return found
            return []
        
        frown_verts = find_frown_verts(mouth_layer.get("shapes", []))
        if frown_verts and len(frown_verts) >= 2:
            # The frown is one open cubic: v=[A,B], o[0]=C1-A, i[1]=C2-B.
            # Reconstruct control points and sample the curve to find the
            # true highest (min y) point and the midpoint.
            def find_frown_path(shapes):
                for item in shapes:
                    if item.get("ty") == "gr" and item.get("nm") == "frown_mouth":
                        for it in item.get("it", []):
                            if it.get("ty") == "sh":
                                return it.get("ks", {}).get("k", {})
                    if item.get("ty") == "gr":
                        found = find_frown_path(item.get("it", []))
                        if found:
                            return found
                return {}

            fp = find_frown_path(mouth_layer.get("shapes", []))
            fv = fp.get("v", [])
            fo = fp.get("o", [[0, 0], [0, 0]])
            fi = fp.get("i", [[0, 0], [0, 0]])
            if len(fv) >= 2:
                A = fv[0]
                B = fv[-1]
                C1 = (A[0] + fo[0][0], A[1] + fo[0][1])
                C2 = (B[0] + fi[-1][0], B[1] + fi[-1][1])

                def bez(t):
                    mt = 1 - t
                    x = mt**3*A[0] + 3*mt**2*t*C1[0] + 3*mt*t**2*C2[0] + t**3*B[0]
                    y = mt**3*A[1] + 3*mt**2*t*C1[1] + 3*mt*t**2*C2[1] + t**3*B[1]
                    return (x, y)

                # Sample the curve; find highest (min y) point and midpoint
                samples = [bez(t / 20.0) for t in range(21)]
                highest_local = min(samples, key=lambda p: p[1])
                mid_local = bez(0.5)

                left_world = compute_world_position(mouth_layer["ind"], A, frames[1], layers)
                right_world = compute_world_position(mouth_layer["ind"], B, frames[1], layers)
                mid_world = compute_world_position(mouth_layer["ind"], mid_local, frames[1], layers)
                highest_world = compute_world_position(mouth_layer["ind"], highest_local, frames[1], layers)
                lowest_world = compute_world_position(mouth_layer["ind"], max(samples, key=lambda p: p[1]), frames[1], layers)

                print(f"  Frown curve at frame {frames[1]} (world space):")
                print(f"    Left corner (start):  ({left_world[0]:6.1f}, {left_world[1]:6.1f})")
                print(f"    Right corner (end):   ({right_world[0]:6.1f}, {right_world[1]:6.1f})")
                print(f"    Midpoint (t=0.5):     ({mid_world[0]:6.1f}, {mid_world[1]:6.1f})")
                print(f"    Highest point (min y): ({highest_world[0]:6.1f}, {highest_world[1]:6.1f})")
                print(f"    Lowest point (max y):  ({lowest_world[0]:6.1f}, {lowest_world[1]:6.1f})")
                frown_ok = mid_world[1] < left_world[1] and mid_world[1] < right_world[1]
                print(f"    Frown (middle higher than both corners)? {frown_ok}")
    
    # Measure eye position (pupil shift)
    print("\n" + "=" * 90)
    print("EYE POSITION (pupil shift):")
    for eye_name in ["eyes_left", "eyes_right"]:
        eye_layer = by_name.get(eye_name)
        if eye_layer:
            print(f"\n  {eye_name}:")
            for frame in frames:
                pos = get_layer_transform(eye_layer, frame)["pos"]
                print(f"    Frame {frame}: position=({pos[0]:6.1f}, {pos[1]:6.1f})")
    
    # Measure head rotation (shake)
    print("\n" + "=" * 90)
    print("HEAD SHAKE:")
    head_layer = by_name.get("head")
    if head_layer:
        r_track = head_layer.get("ks", {}).get("r", {})
        if r_track.get("a") == 1:
            kfs = r_track.get("k", [])
            # Count keyframes in fail window and extract amplitudes
            fail_kfs = [(kf["t"], kf["s"]) for kf in kfs if tm <= kf["t"] < tm + dr]
            if fail_kfs:
                amplitudes = [abs(v) for t, v in fail_kfs if v != 0]
                max_amp = max(amplitudes) if amplitudes else 0
                # Count peaks (sign changes)
                signs = [1 if v > 0 else -1 for t, v in fail_kfs if v != 0]
                peaks = sum(1 for i in range(1, len(signs)) if signs[i] != signs[i-1]) + 1
                cycles = peaks / 2 if peaks > 0 else 0
                print(f"  Max amplitude: {max_amp:.1f}°")
                print(f"  Estimated cycles: {cycles:.1f}")
                print(f"  Keyframes in window: {len(fail_kfs)}")
    
    # Measure body scale (shoulder drop)
    print("\n" + "=" * 90)
    print("BODY SCALE (shoulder drop):")
    body_layer = by_name.get("body")
    if body_layer:
        for frame in frames:
            scale = get_layer_transform(body_layer, frame)["scale"]
            drop_pct = 100 - scale[1] * 100
            # Approximate shoulder drop: body pivot at y=485, torso top at y~248
            # Distance from pivot to torso top: 485 - 248 = 237 px
            # Drop = 237 * (drop_pct / 100)
            shoulder_drop = 237 * (drop_pct / 100)
            print(f"  Frame {frame}: Y scale={scale[1]*100:.1f}%, drop={drop_pct:.1f}%, shoulder drop≈{shoulder_drop:.1f}px")


if __name__ == "__main__":
    measure_fail()
