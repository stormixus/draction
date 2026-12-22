#!/usr/bin/env python3
"""Draky v2 후보의 "모양" 검사기 (task 101 수정 라운드).

lottie_sheet 예제가 쓴 PNG(셀당 마커별 4프레임, 왼쪽 어두운 배경/오른쪽
밝은 배경)와 원본 미리보기 assets/draky-recraft/draky-v2-preview.png를
표준 라이브러리만으로 비교한다. 검사 항목:

a) idle 첫 프레임과 미리보기: 캐릭터 픽셀 중 RGB 채널별 차이 40 미만
   비율이 93% 이상.
b) 모든 샘플 프레임에서 캐릭터 안의 거의 검은 영역(모든 채널 < 60)
   비율이 미리보기의 1.5배 이하(eat/burp의 벌린 입 제외), 그리고
   거의 검은 연결 영역이 눈동자보다 크지 않을 것.
c) 모든 마커에서 idle 자세에 없는 배경색 구멍이 캐릭터 안에 없을 것.

사용법: python3 scripts/check_draky_v2_look.py [sheet.png] [candidate.json]
종료 코드: 0 = 통과, 1 = 실패.
"""

import json
import struct
import sys
import zlib

PREVIEW = "assets/draky-recraft/draky-v2-preview.png"
LIGHT_BG = (246, 246, 246)
WHITE_BG = (255, 255, 255)
BG_TOL = 12
HOLE_TOL = 2  # 구멍 판정: 배경색과 거의 같은 픽셀만 (흰 이빨/반사광 제외)
NEAR_BLACK = 60
MATCH_TOL = 40
MATCH_MIN = 0.93
BLACK_RATIO_MAX = 1.5
MOUTH_BOX = (300, 216, 356, 258)  # 캔버스 좌표: eat/burp 벌린 입 영역
HOLE_MIN_AREA = 4


def read_png(path):
    """8비트 비인터레이스 PNG -> (w, h, ch, rgb bytes)."""
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"{path}: not a PNG")
    pos = 8
    idat = b""
    w = h = ct = None
    while pos < len(data):
        ln = struct.unpack(">I", data[pos:pos + 4])[0]
        typ = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + ln]
        if typ == b"IHDR":
            w, h, depth, ct = struct.unpack(">IIBB", chunk[:10])
            if depth != 8 or ct not in (2, 6):
                raise SystemExit(f"{path}: unsupported PNG (depth {depth}, ct {ct})")
        elif typ == b"IDAT":
            idat += chunk
        pos += 12 + ln
    raw = zlib.decompress(idat)
    ch = 3 if ct == 2 else 4
    stride = w * ch
    out = bytearray(h * stride)
    prev = bytearray(stride)
    p = 0
    for y in range(h):
        f = raw[p]
        p += 1
        line = bytearray(raw[p:p + stride])
        p += stride
        if f == 1:
            for i in range(ch, stride):
                line[i] = (line[i] + line[i - ch]) & 255
        elif f == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 255
        elif f == 3:
            for i in range(stride):
                a = line[i - ch] if i >= ch else 0
                line[i] = (line[i] + ((a + prev[i]) >> 1)) & 255
        elif f == 4:
            for i in range(stride):
                a = line[i - ch] if i >= ch else 0
                b = prev[i]
                c = prev[i - ch] if i >= ch else 0
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 255
        out[y * stride:(y + 1) * stride] = line
        prev = line
    return w, h, ch, bytes(out)


def components(mask, w, h, min_area=1):
    """4-연결 컴포넌트: [(area, (cx, cy)), ...]"""
    seen = bytearray(w * h)
    out = []
    for start in range(w * h):
        if not mask[start] or seen[start]:
            continue
        stack = [start]
        seen[start] = 1
        area = 0
        sx = sy = 0
        while stack:
            i = stack.pop()
            area += 1
            x, y = i % w, i // w
            sx += x
            sy += y
            for j in (i - 1, i + 1, i - w, i + w):
                if 0 <= j < w * h and mask[j] and not seen[j]:
                    jx, jy = j % w, j // w
                    if abs(jx - x) + abs(jy - y) == 1:
                        seen[j] = 1
                        stack.append(j)
        if area >= min_area:
            out.append((area, (sx / area, sy / area)))
    return out


def char_mask(px, w, h, ch, bg):
    mask = bytearray(w * h)
    for i in range(w * h):
        r, g, b = px[i * ch], px[i * ch + 1], px[i * ch + 2]
        if max(abs(r - bg[0]), abs(g - bg[1]), abs(b - bg[2])) > BG_TOL:
            mask[i] = 1
    return mask


def bbox(mask, w, h):
    xs = [i % w for i in range(w * h) if mask[i]]
    ys = [i // w for i in range(w * h) if mask[i]]
    return (min(xs), min(ys), max(xs) + 1, max(ys) + 1)


def main():
    sheet_path = sys.argv[1] if len(sys.argv) > 1 else "target/draky-candidate-sheet.png"
    json_path = sys.argv[2] if len(sys.argv) > 2 else "target/draky-candidate.json"
    with open(json_path) as fh:
        markers = [m["cm"] for m in json.load(fh)["markers"]]
    sw, sh, sch, spx = read_png(sheet_path)
    pw, ph, pch, ppx = read_png(PREVIEW)
    cell = sw // 8
    fails = []

    # 미리보기 기준: 캐릭터 마스크, 거의 검은 비율, 눈동자 크기.
    pmask = char_mask(ppx, pw, ph, pch, WHITE_BG)
    pblack = bytearray(pw * ph)
    for i in range(pw * ph):
        if pmask[i]:
            r, g, b = ppx[i * pch], ppx[i * pch + 1], ppx[i * pch + 2]
            if r < NEAR_BLACK and g < NEAR_BLACK and b < NEAR_BLACK:
                pblack[i] = 1
    pchar = sum(pmask)
    pshare = sum(pblack) / pchar
    pup = components(pblack, pw, ph)
    pupil = None
    for target in ((251, 175), (341, 172)):  # 왼쪽/오른쪽 눈동자 중심(미리보기)
        for area, cen in pup:
            if abs(cen[0] - target[0]) < 14 and abs(cen[1] - target[1]) < 14:
                pupil = area if pupil is None else max(pupil, area)
    if pupil is None:
        fails.append("미리보기에서 눈동자 검은 영역을 찾지 못함")
        pupil = 0

    idle_holes = None
    scale = cell / 512.0
    mbox = (MOUTH_BOX[0] * scale, MOUTH_BOX[1] * scale,
            MOUTH_BOX[2] * scale, MOUTH_BOX[3] * scale)
    for row in range(min(len(markers), sh // cell)):
        name = markers[row]
        x0 = 4 * cell  # 밝은 배경 셀
        y0 = row * cell
        rgb = [spx[(y0 + y) * sw * sch + (x0 + x) * sch:
                   (y0 + y) * sw * sch + (x0 + x) * sch + 3]
               for y in range(cell) for x in range(cell)]
        sub = bytearray(cell * cell)
        for i in range(cell * cell):
            r, g, b = rgb[i]
            if abs(r - g) <= 2 and abs(g - b) <= 2 and abs(r - 128) <= 2:
                continue  # 격자선
            if max(abs(r - LIGHT_BG[0]), abs(g - LIGHT_BG[1]),
                   abs(b - LIGHT_BG[2])) > BG_TOL:
                sub[i] = 1
        black = bytearray(cell * cell)
        for i in range(cell * cell):
            if not sub[i]:
                continue
            r, g, b = rgb[i]
            if r < NEAR_BLACK and g < NEAR_BLACK and b < NEAR_BLACK:
                cx, cy = i % cell, i // cell
                if name in ("eat", "burp_success") and \
                   mbox[0] <= cx <= mbox[2] and mbox[1] <= cy <= mbox[3]:
                    continue
                black[i] = 1
        share = sum(black) / sum(sub)
        comps = components(black, cell, cell)
        biggest = max((a for a, _ in comps), default=0)
        # 구멍: 배경색이고 테두리와 연결되지 않은 영역
        bgm = bytearray(1 if (abs(r - g) <= 2 and abs(g - b) <= 2 and abs(r - 128) <= 2)
                        or max(abs(r - LIGHT_BG[0]), abs(g - LIGHT_BG[1]),
                               abs(b - LIGHT_BG[2])) <= HOLE_TOL else 0
                        for r, g, b in rgb)
        outside = bytearray(cell * cell)
        stack = [i for i in range(cell) if bgm[i]] + \
                [i for i in range(cell * (cell - 1), cell * cell) if bgm[i]] + \
                [y * cell for y in range(cell) if bgm[y * cell]] + \
                [y * cell + cell - 1 for y in range(cell) if bgm[y * cell + cell - 1]]
        for i in stack:
            outside[i] = 1
        while stack:
            i = stack.pop()
            x, y = i % cell, i // cell
            for j in (i - 1, i + 1, i - cell, i + cell):
                if 0 <= j < cell * cell and bgm[j] and not outside[j]:
                    jx, jy = j % cell, j // cell
                    if abs(jx - x) + abs(jy - y) == 1:
                        outside[j] = 1
                        stack.append(j)
        holes = components(bytearray(1 if (bgm[i] and not outside[i]) else 0
                                     for i in range(cell * cell)),
                           cell, cell, HOLE_MIN_AREA)
        if name == "idle":
            idle_holes = holes
        else:
            for area, cen in holes:
                if not any(abs(cen[0] - ic[0]) < 8 and abs(cen[1] - ic[1]) < 8
                           and abs(area - ia) < max(6, ia * 0.4)
                           for ia, ic in (idle_holes or [])):
                    fails.append(f"{name}: idle에 없는 구멍 (면적 {area}, 중심 {cen})")
        if share > pshare * BLACK_RATIO_MAX:
            fails.append(f"{name}: 검은 비율 {share:.3f} > {pshare * BLACK_RATIO_MAX:.3f}")
        if biggest > pupil:
            fails.append(f"{name}: 검은 덩어리 {biggest} > 눈동자 {pupil}")
        print(f"{name:14s} 검은 비율 {share:.3f} (기준 {pshare:.3f}, 한도 "
              f"{pshare * BLACK_RATIO_MAX:.3f}) 최대 덩어리 {biggest} "
              f"(눈동자 {pupil}) 구멍 {len(holes)}개")

    # a) idle 첫 프레임과 미리보기 비교
    x0, y0 = 4 * cell, 0
    sub = bytearray(cell * cell)
    for y in range(cell):
        for x in range(cell):
            i = (y0 + y) * sw * sch + (x0 + x) * sch
            r, g, b = spx[i], spx[i + 1], spx[i + 2]
            if abs(r - g) <= 2 and abs(g - b) <= 2 and abs(r - 128) <= 2:
                continue  # 격자선
            if max(abs(r - LIGHT_BG[0]), abs(g - LIGHT_BG[1]),
                   abs(b - LIGHT_BG[2])) > BG_TOL:
                sub[y * cell + x] = 1
    cb = bbox(sub, cell, cell)
    pb = bbox(pmask, pw, ph)
    good = total = 0
    for py in range(pb[1], pb[3]):
        for px in range(pb[0], pb[2]):
            if not pmask[py * pw + px]:
                continue
            total += 1
            cx = cb[0] + (px - pb[0]) * (cb[2] - cb[0]) / (pb[2] - pb[0])
            cy = cb[1] + (py - pb[1]) * (cb[3] - cb[1]) / (pb[3] - pb[1])
            i = (py * pw + px) * pch
            j = (int(cy) * sw + (x0 + int(cx))) * sch
            if max(abs(ppx[i] - spx[j]), abs(ppx[i + 1] - spx[j + 1]),
                   abs(ppx[i + 2] - spx[j + 2])) < MATCH_TOL:
                good += 1
    ratio = good / total
    print(f"idle 첫 프레임 일치율 {ratio:.3f} (기준 {MATCH_MIN})")
    if ratio < MATCH_MIN:
        fails.append(f"idle 첫 프레임 일치율 {ratio:.3f} < {MATCH_MIN}")

    for msg in fails:
        print(f"실패: {msg}")
    print("통과" if not fails else f"실패: {len(fails)}건")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
