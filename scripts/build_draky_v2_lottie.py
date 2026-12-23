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
from draky_v2.common import (SVG_PATH, OUT_PATH, FPS, COLORS, parse_svg,
                             lottie_path, smooth_closed, group, sh, fill, stroke,
                             ellipse, layer, pivot, part_groups, find_group, track)
from draky_v2.face import (get_lash_happy, get_lash_sleep, lash_group, get_open_mouth)
from draky_v2.markers import MARKERS
from draky_v2 import poses
from draky_v2 import fail


def build():
    paths, parsed, by_part = parse_svg()
    # Head path 18 is a black outline sliver under the right eye that belongs
    # with the open eye art; with the eye closed (eat, sleep) it was left on
    # the face as a stray black tick. The open eye looks the same without it.
    by_part["head"] = [i for i in by_part["head"] if i != 18]

    lash_happy = get_lash_happy()
    lash_sleep = get_lash_sleep()

    open_mouth = get_open_mouth()
    fail_face = fail.FAIL_FACE
    sweat_drop = fail.FAIL_SWEAT_DROP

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
        "sweat": (380.0, 200.0),
    }
    layers = [
        # Right arm first (topmost) so the paw shows in front of the mouth
        # when it is raised to eat.
        layer(6, "arm_right", 17, P["arm_right"], part_groups("arm_right", parsed, by_part)),
        layer(1, "eyes_left", 9, P["eyes_left"], [
            group("open", part_groups("eyes_left", parsed, by_part)),
            lash_group("lash_happy", lash_happy, None),
            lash_group("lash_sleep", lash_sleep, None)]),
        layer(2, "eyes_right", 9, P["eyes_right"], [
            fail_face,
            group("open", part_groups("eyes_right", parsed, by_part)),
            lash_group("lash_happy", lash_happy, None),
            lash_group("lash_sleep", lash_sleep, None)]),
        layer(3, "mouth", 9, P["mouth"], [
            group("smile", part_groups("mouth", parsed, by_part)),
            open_mouth]),
        layer(4, "puff", 9, P["puff"], puff_items),
        layer(18, "sweat", 9, (380.0, 200.0), [sweat_drop]),
        layer(5, "arm_left", 17, P["arm_left"], part_groups("arm_left", parsed, by_part)),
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
        parent = {1: 9, 2: 9, 3: 9, 4: 9, 7: 9, 8: 9, 10: 9, 11: 9, 18: 9}.get(lay["ind"])
        if parent:
            lay["parent"] = parent
        elif lay["ind"] not in (9, 17):
            lay["parent"] = 17
    return layers, by_part, P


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
        set_group_o(ind, "open", poses.EYE_OPEN_O)
        set_group_o(ind, "lash_happy", poses.LASH_HAPPY_O)
        set_group_o(ind, "lash_sleep", poses.LASH_SLEEP_O)
    # Eye position: shift down 4px during fail to look down
    set_p(1, fail.FAIL_EYES_L_P_TRACK)
    set_p(2, fail.FAIL_EYES_R_P_TRACK)
    set_group_o(3, "smile", poses.SMILE_O)
    set_group_o(3, "open_mouth", poses.MOUTH_OPEN_O)
    set_group_o(2, "fail_face", fail.FAIL_FROWN_O)
    set_ks(4, o=poses.PUFF_O, s=poses.PUFF_S)
    set_p(4, poses.PUFF_P)
    set_ks(5, r=poses.ARM_L_R)
    set_ks(6, r=poses.ARM_R_R)
    set_ks(7, r=poses.BROW_L_R)
    set_ks(8, r=[(f, -v) for f, v in poses.BROW_L_R])
    # Brow position: raise inner ends during fail
    set_p(7, fail.FAIL_BROW_L_P)
    set_p(8, fail.FAIL_BROW_R_P)
    set_ks(9, r=poses.HEAD_R)
    set_p(9, poses.HEAD_P)
    set_ks(12, r=poses.WING_L_R)
    set_ks(13, r=[(f, -v) for f, v in poses.WING_L_R])
    set_ks(14, r=poses.TAIL_R)
    set_p(14, poses.TAIL_P)
    set_p(15, poses.FEET_P)
    set_ks(17, s=[(f, [100, v]) for f, v in poses.BODY_S])
    set_p(17, poses.BODY_P)
    # Sweat drop tracks
    set_p(18, fail.FAIL_SWEAT_P_TRACK)
    set_ks(18, o=fail.FAIL_SWEAT_O_TRACK)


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