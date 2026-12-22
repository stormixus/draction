#!/usr/bin/env python3
"""Measure world-space positions of key markers in the Draky Lottie candidate.

Computes transformed positions of: left paw tip, right paw tip, mouth centre,
head centre, hip/body bottom, feet bottom, tail tip.

Applies full parent chain transforms (anchor/position/scale/rotation) from root
to target layer. Prints a table per marker at 4 sample frames.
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


def measure_poses():
    data = load_candidate()
    layers = data.get("layers", [])
    markers = data.get("markers", [])
    
    # Build layer index
    by_name = {lay.get("nm"): lay for lay in layers}
    
    # Define landmark points in rest pose (canvas coordinates)
    # These will be transformed through the parent chain
    landmarks = {}
    
    # Head centre
    hv = get_part_vertices(by_name["head"])
    hx = [p[0] for p in hv]
    hy = [p[1] for p in hv]
    landmarks["head"] = ((min(hx) + max(hx)) / 2, (min(hy) + max(hy)) / 2)
    
    # Mouth centre
    mv = get_part_vertices(by_name["mouth"])
    mx = [p[0] for p in mv]
    my = [p[1] for p in mv]
    landmarks["mouth"] = ((min(mx) + max(mx)) / 2, (min(my) + max(my)) / 2)
    
    # Paw tips (lowest points of each arm)
    for arm in ["arm_left", "arm_right"]:
        av = get_part_vertices(by_name[arm])
        ay = [p[1] for p in av]
        lowest_y = max(ay)
        paw_xs = [p[0] for p in av if p[1] > lowest_y - 5]
        paw_tip_x = sum(paw_xs) / len(paw_xs)
        landmarks[arm] = (paw_tip_x, lowest_y)
    
    # Body bottom
    bv = get_part_vertices(by_name["body"])
    by = [p[1] for p in bv]
    landmarks["body"] = (256, max(by))  # x at centre, y at bottom
    
    # Feet bottom
    fv = get_part_vertices(by_name["feet"])
    fy = [p[1] for p in fv]
    landmarks["feet"] = (256, max(fy))
    
    # Tail tip (leftmost point)
    tv = get_part_vertices(by_name["tail"])
    tx = [p[0] for p in tv]
    ty = [p[1] for p in tv]
    leftmost_x = min(tx)
    tail_tip_y = [p[1] for p in tv if p[0] < leftmost_x + 5]
    tail_tip_y_avg = sum(tail_tip_y) / len(tail_tip_y)
    landmarks["tail"] = (leftmost_x, tail_tip_y_avg)
    
    # Select 4 frames per marker for analysis
    sample_frames = {}
    for marker in markers:
        tm = marker["tm"]
        dr = marker["dr"]
        cm = marker["cm"]
        # 4 frames: start, early, mid, end
        frames = [tm, tm + dr // 4, tm + dr // 2, tm + dr - 1]
        sample_frames[cm] = frames
    
    print("Draky Lottie Pose Measurements")
    print("=" * 90)
    print(f"Canvas: {data.get('w')}x{data.get('h')}, FPS: {data.get('fr')}, Total frames: {data.get('op')}")
    print(f"Ground line (feet bottom): y≈485")
    print()
    
    # Print rest pose landmarks
    print("REST POSE LANDMARKS:")
    for name, (x, y) in landmarks.items():
        print(f"  {name:12s}: ({x:6.1f}, {y:6.1f})")
    print()
    
    # Measure at sample frames
    for cm, frames in sample_frames.items():
        if cm not in ["idle", "eat", "sleep"]:
            continue
        
        print(f"\n{cm.upper()}:")
        print(f"  Frames: {frames}")
        
        # Print table header
        parts = ["head", "mouth", "arm_left", "arm_right", "body", "feet", "tail"]
        headers = ["Frame"] + [p.replace("_", " ").title() for p in parts]
        col_width = 14
        print("  " + " | ".join(f"{h:<{col_width}}" for h in headers))
        print("  " + "-" * (col_width * len(headers) + 3 * (len(headers) - 1)))
        
        for frame in frames:
            row = [str(frame)]
            for part in parts:
                # Find the layer
                if part in ["head", "mouth", "arm_left", "arm_right", "body", "feet", "tail"]:
                    layer = by_name.get(part)
                    if not layer:
                        row.append("—")
                        continue
                    
                    ind = layer["ind"]
                    local_pt = landmarks[part]
                    
                    try:
                        world_pos = compute_world_position(ind, local_pt, frame, layers)
                        row.append(f"({world_pos[0]:6.1f},{world_pos[1]:6.1f})")
                    except Exception as e:
                        row.append("err")
                else:
                    row.append("—")
            
            print("  " + " | ".join(f"{cell:<{col_width}}" for cell in row))


if __name__ == "__main__":
    measure_poses()