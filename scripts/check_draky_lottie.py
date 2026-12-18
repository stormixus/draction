#!/usr/bin/env python3
"""Draky Lottie 파일 검사기 (step 8-4).

디자이너가 만든 Draky Lottie 파일이 앱의 요구 조건을 충족하는지 검사하고
한국어로 결과를 출력한다. 검사 항목:

* 필수 마커 여덟 개(idle, hover, open_mouth, eat, burp_success, fail_shake,
  sleep, wake)와 구간 범위
* 캔버스 크기, 프레임 레이트, 파일 용량(앱의 16 MB 상한 포함)
* 런타임(dotlottie-rs 0.1.62)이 그리지 못하는 기능: 그라데이션, 표현식,
  오디오, 인라인 프리컴프 (2026-12-18 실측, docs/design/draky-lottie.md)
* 루프 닫힘: 루프 마커의 시작/끝 자세, 원샷 마커의 시작/끝 자세와 idle
  자세 비교. 키프레임은 선형 보간으로 평가하는 근사 검사다.

사용법:
    python3 scripts/check_draky_lottie.py <draky.json 또는 draky.lottie>

종료 코드: 0 = 통과(경고 허용), 1 = 실패.
표준 라이브러리만 사용한다.
"""

import io
import json
import os
import sys
import zipfile

# 앱이 요구하는 마커 (apps/draction-native/src/overlay/lottie/mod.rs).
REQUIRED_MARKERS = [
    "idle",
    "hover",
    "open_mouth",
    "eat",
    "burp_success",
    "fail_shake",
    "sleep",
    "wake",
]
# ClipPlayer가 루프로 다루는 마커 (overlay/lottie/anim.rs).
LOOP_MARKERS = {"idle", "hover", "eat", "sleep"}

MAX_FILE_BYTES = 16 * 1024 * 1024  # 앱의 상한과 동일
RECOMMENDED_BYTES = 2 * 1024 * 1024
CANVAS = 512
FPS = 60


class Report:
    """검사 결과를 모으는 도구. 실패/경고/정보를 한국어로 출력한다."""

    def __init__(self):
        self.fails = []
        self.warns = []
        self.infos = []

    def fail(self, msg):
        self.fails.append(msg)

    def warn(self, msg):
        self.warns.append(msg)

    def info(self, msg):
        self.infos.append(msg)

    def ok(self, msg):
        print(f"  확인됨: {msg}")

    def print_result(self):
        for msg in self.infos:
            print(f"  정보: {msg}")
        for msg in self.warns:
            print(f"  경고: {msg}")
        for msg in self.fails:
            print(f"  실패: {msg}")
        print()
        if self.fails:
            print(f"실패: 검사 {len(self.fails)}건, 경고 {len(self.warns)}건")
            print("파일을 수정한 뒤 다시 검사하세요.")
            return 1
        if self.warns:
            print(f"통과(경고 {len(self.warns)}건): 앱은 이 파일을 사용할 수 있습니다.")
            return 0
        print("통과: 모든 검사를 통과했습니다.")
        return 0


# -- 파일 읽기 ---------------------------------------------------------------


def load_lottie(path, report):
    """Lottie 바이트를 읽어 JSON 문서로 반환한다. .lottie는 압축을 푼다."""
    if not os.path.isfile(path):
        report.fail(f"파일이 없습니다: {path}")
        return None
    size = os.path.getsize(path)
    report.info(f"파일 크기: {size / 1024:.0f} KiB")
    if size > MAX_FILE_BYTES:
        report.fail(
            f"파일이 {size} 바이트로 앱의 상한({MAX_FILE_BYTES} 바이트)을 초과합니다. "
            "앱이 읽기 전에 거부합니다."
        )
        return None
    if size > RECOMMENDED_BYTES:
        report.warn(
            f"파일이 {size / 1024 / 1024:.1f} MB로 권장 상한(2 MB)을 초과합니다. "
            "용량이 크면 로드가 느려질 수 있습니다."
        )

    with open(path, "rb") as fh:
        raw = fh.read()

    if path.lower().endswith(".lottie") or raw[:2] == b"PK":
        return load_lottie_zip(raw, report)

    try:
        return json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        report.fail(f"JSON을 해석할 수 없습니다: {exc}")
        return None


def load_lottie_zip(raw, report):
    """.lottie 압축에서 본 애니메이션 JSON을 찾는다."""
    try:
        with zipfile.ZipFile(io.BytesIO(raw)) as zf:
            names = zf.namelist()
            # manifest.json의 initial.animation이 가리키는 파일을 먼저 찾는다.
            if "manifest.json" in names:
                try:
                    manifest = json.loads(zf.read("manifest.json"))
                    anim_id = (manifest.get("initial") or {}).get("animation")
                    if anim_id:
                        for name in names:
                            base = os.path.basename(name)
                            if base.startswith(anim_id) and name.endswith(".json"):
                                return json.loads(zf.read(name))
                except (json.JSONDecodeError, UnicodeDecodeError):
                    pass
            # 최선: layers를 가진 첫 JSON.
            for name in names:
                if not name.endswith(".json") or name == "manifest.json":
                    continue
                try:
                    doc = json.loads(zf.read(name))
                except (json.JSONDecodeError, UnicodeDecodeError):
                    continue
                if isinstance(doc, dict) and "layers" in doc:
                    report.info(f".lottie 안에서 애니메이션을 찾았습니다: {name}")
                    return doc
        report.fail(".lottie 압축에서 애니메이션 JSON을 찾지 못했습니다.")
        return None
    except zipfile.BadZipFile:
        report.fail(".lottie 파일이 압축 형식이 아닙니다.")
        return None


# -- 기본 필드 ----------------------------------------------------------------


def check_basics(doc, report):
    """최상위 필드, 캔버스, 프레임 레이트를 검사한다."""
    for key in ("fr", "w", "h", "ip", "op", "layers"):
        if key not in doc:
            report.fail(f"필수 필드 '{key}'가 없습니다.")
            return False
    if not isinstance(doc["layers"], list) or not doc["layers"]:
        report.fail("layers가 비어 있습니다.")
        return False
    fr = doc["fr"]
    if not isinstance(fr, (int, float)) or fr <= 0:
        report.fail(f"프레이트(fr)가 잘못되었습니다: {fr}")
        return False
    if fr != FPS:
        report.warn(f"프레이트가 {fr} fps입니다. {FPS} fps를 권장합니다.")
    else:
        report.ok(f"프레이트 {fr} fps")
    w, h = doc["w"], doc["h"]
    if w != h:
        report.warn(f"캔버스가 정사각형이 아닙니다({w}x{h}). 앱은 정사각형으로 그립니다.")
    if (w, h) != (CANVAS, CANVAS):
        report.warn(f"캔버스가 {w}x{h}입니다. {CANVAS}x{CANVAS}를 권장합니다.")
    else:
        report.ok(f"캔버스 {w}x{h}")
    return True


# -- 마커 ---------------------------------------------------------------------


def check_markers(doc, report):
    """여덟 마커의 존재, 범위, 겹침을 검사하고 (이름, 시작, 끝) 목록을 반환."""
    markers = doc.get("markers")
    if not isinstance(markers, list) or not markers:
        report.fail(
            "markers 배열이 없습니다. 여덟 마커(" + ", ".join(REQUIRED_MARKERS) +
            ")가 있어야 하며, 없으면 앱이 스프라이트로 되돌아갑니다."
        )
        return []

    ip, op = doc.get("ip", 0), doc.get("op", 0)
    found = {}
    problems = []
    for marker in markers:
        if not isinstance(marker, dict):
            continue
        name = marker.get("cm")
        tm = marker.get("tm")
        dr = marker.get("dr")
        if not isinstance(name, str) or not isinstance(tm, (int, float)):
            problems.append(f"형식이 잘못된 마커: {marker}")
            continue
        if not isinstance(dr, (int, float)) or dr <= 0:
            problems.append(f"마커 '{name}'의 길이(dr)가 0보다 커야 합니다: {dr}")
            continue
        end = tm + dr
        if tm < ip or end > op:
            problems.append(
                f"마커 '{name}'의 구간({tm}..{end})이 컴포지션 범위({ip}..{op})를 벗어납니다."
            )
        if name in found:
            problems.append(f"마커 이름 '{name}'이(가) 두 번 나옵니다.")
        found[name] = (tm, end)

    for problem in problems:
        report.fail(problem)

    missing = [name for name in REQUIRED_MARKERS if name not in found]
    if missing:
        report.fail("빠진 마커: " + ", ".join(missing))
    else:
        report.ok("여덟 마커 모두 있음")

    extra = [name for name in found if name not in REQUIRED_MARKERS]
    if extra:
        report.info(f"여분 마커(앱이 무시함): {', '.join(sorted(extra))}")

    # 겹침 검사.
    ordered = sorted(found.items(), key=lambda item: item[1][0])
    for (name_a, (start_a, end_a)), (name_b, (start_b, _)) in zip(ordered, ordered[1:]):
        if start_b < end_a:
            report.warn(f"마커 구간이 겹칩니다: '{name_a}'({start_a}..{end_a})와 '{name_b}'({start_b}..)")

    return [(name, found[name][0], found[name][1]) for name in REQUIRED_MARKERS if name in found]


# -- 지원되지 않는 기능 --------------------------------------------------------


def walk(obj, path, visit):
    """JSON 트리를 재귀 순회하며 각 dict에 visit(path, obj)를 호출한다."""
    if isinstance(obj, dict):
        visit(path, obj)
        for key, value in obj.items():
            walk(value, path + [str(key)], visit)
    elif isinstance(obj, list):
        for index, value in enumerate(obj):
            walk(value, path + [str(index)], visit)


def check_features(doc, report):
    """런타임이 그리지 못하는 기능을 검사한다 (2026-12-18 실측 결과)."""
    gradients = []
    expressions = []
    inline_precomps = []
    text_layers = []
    image_layers = []
    effects = []
    three_d = []
    masks = []
    solids = []

    def visit(path, obj):
        ty = obj.get("ty")
        if ty in ("gf", "gs"):
            gradients.append(" / ".join(path) or str(ty))
        # 표현식: 프로퍼티의 "x" 필드가 문자열 (이징의 x는 목록이라 제외).
        if isinstance(obj.get("x"), str):
            expressions.append(" / ".join(path))
        if ty == 6:
            report.fail("오디오 레이어가 있습니다. 런타임에 오디오가 없어 재생되지 않습니다.")
        if ty == 5:
            text_layers.append(obj.get("nm", "?"))
        if ty == 2:
            image_layers.append(obj.get("nm", "?"))
        if "ef" in obj and isinstance(obj.get("ef"), list):
            effects.append(obj.get("nm", "?"))
        if obj.get("ddd") == 1:
            three_d.append(obj.get("nm", "?"))
        if "masksProperties" in obj:
            masks.append(obj.get("nm", "?"))
        if ty == 1:
            solids.append(obj.get("nm", "?"))

    walk(doc.get("layers", []), [], visit)

    # 인라인 프리컴프: 레이어 안에 layers를 직접 넣으면 무시된다.
    for layer in doc.get("layers", []):
        if isinstance(layer, dict) and "layers" in layer:
            inline_precomps.append(layer.get("nm", "?"))

    if gradients:
        report.fail(
            "그라데이션 채우기/선(gf/gs)이 있습니다: 이 런타임에서 그려지지 않습니다 "
            "(공백이 됩니다). 단색 채우기로 바꾸세요."
        )
    if expressions:
        report.fail(
            "표현식(x 필드)이 있습니다: 이 런타임에서 평가되지 않습니다. "
            "내보낼 때 구워지도록 하거나 표현식을 쓰지 마세요."
        )
    if inline_precomps:
        report.fail(
            "레이어 안에 layers를 직접 넣은 프리컴프가 있습니다: 무시됩니다. "
            "ty:0 + refId로 자산을 참조하는 방식을 쓰세요."
        )
    if text_layers:
        report.warn(
            "텍스트 레이어가 있습니다: 렌더링되지만 글꼴이 시스템/대체 글꼴에 의존합니다. "
            "외곽선(패스)으로 바꾸는 것을 권장합니다: " + ", ".join(text_layers)
        )
    if image_layers:
        report.warn(
            "이미지 레이어가 있습니다: 렌더링되지만 용량이 커집니다: "
            + ", ".join(image_layers)
        )
    if effects:
        report.warn(
            "레이어 효과(그림자/블러 등)가 있습니다: 효과가 확인되지 않았습니다: "
            + ", ".join(effects)
        )
    if three_d:
        report.warn(
            "3D 레이어(ddd:1)가 있습니다: 기본 변환만 확인되었습니다: "
            + ", ".join(three_d)
        )
    if masks:
        report.info(
            "마스크가 있습니다: 마스크 좌표는 캔버스가 아니라 레이어 기준입니다: "
            + ", ".join(masks)
        )
    if solids:
        report.info(
            "솔드 레이어가 있습니다: 캔버스 가운데가 아니라 레이어 원점에서 그려집니다: "
            + ", ".join(solids)
        )

    check_matte_order(doc, report)


def check_matte_order(doc, report):
    """알파 맷: 소스 레이어(td)가 대상 레이어(tt)보다 먼저 와야 한다."""
    layers = [layer for layer in doc.get("layers", []) if isinstance(layer, dict)]
    by_ind = {layer.get("ind"): layer for layer in layers}
    for index, layer in enumerate(layers):
        if layer.get("tt") is None:
            continue
        name = layer.get("nm", "?")
        tp = layer.get("tp")
        if isinstance(tp, int):
            source = by_ind.get(tp)
            if source is None or source.get("td") != 1:
                report.warn(
                    f"맷 대상 '{name}'의 tp가 가리키는 소스 레이어를 찾지 못했습니다 "
                    "(td:1 필요)."
                )
            continue
        # tp가 없으면 배열에서 바로 앞 레이어가 소스.
        if index == 0 or layers[index - 1].get("td") != 1:
            report.warn(
                f"맷 대상 '{name}'(tt) 바로 앞에 맷 소스 레이어(td:1)가 없습니다. "
                "순서가 틀리면 맷이 적용되지 않습니다."
            )


# -- 루프 닫힘 ----------------------------------------------------------------


def flatten(value):
    """키프레임 값을 floats 목록으로 편다. 패스 키프레임은 꼭짓점+닫힘."""
    if isinstance(value, dict):
        if "v" in value:
            out = []
            for point in value["v"]:
                out.extend(flatten(point))
            out.append(1.0 if value.get("c") else 0.0)
            return out
        out = []
        for item in value.values():
            out.extend(flatten(item))
        return out
    if isinstance(value, list):
        out = []
        for item in value:
            out.extend(flatten(item))
        return out
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        return [float(value)]
    return []


def collect_animated(obj, path, out):
    """{"a":1, "k":[키프레임]} 프로퍼티를 모두 모은다. 경로는 이름+프로퍼티 키."""
    if isinstance(obj, dict):
        name = obj.get("nm")
        here = path + [str(name)] if isinstance(name, str) else path
        for key, value in obj.items():
            if (
                isinstance(value, dict)
                and value.get("a") == 1
                and isinstance(value.get("k"), list)
            ):
                keyframes = value["k"]
                if keyframes and isinstance(keyframes[0], dict) and "t" in keyframes[0]:
                    out.append((here + [str(key)], keyframes))
                    continue
            collect_animated(value, here, out)
    elif isinstance(obj, list):
        for item in obj:
            collect_animated(item, path, out)


def eval_keyframes(keyframes, frame):
    """키프레임 목록을 frame에서 선형 보간한다. 이징은 무시(근사)."""
    points = []
    last = None
    for kf in keyframes:
        time = kf.get("t")
        if not isinstance(time, (int, float)):
            continue
        value = kf.get("s", last)
        if value is None:
            continue
        last = value
        points.append((float(time), value))
    if not points:
        return None
    if frame <= points[0][0]:
        return flatten(points[0][1])
    if frame >= points[-1][0]:
        return flatten(points[-1][1])
    for (t0, v0), (t1, v1) in zip(points, points[1:]):
        if t0 <= frame <= t1:
            a, b = flatten(v0), flatten(v1)
            if len(a) != len(b) or t1 == t0:
                return flatten(v1 if frame >= t1 else v0)
            u = (frame - t0) / (t1 - t0)
            return [x + (y - x) * u for x, y in zip(a, b)]
    return None


def pose_at(doc, frame, cache):
    """frame에서의 모든 애니메이션 프로퍼티 값. {경로: floats}."""
    if frame in cache:
        return cache[frame]
    props = []
    collect_animated(doc.get("layers", []), [], props)
    pose = {}
    for path, keyframes in props:
        value = eval_keyframes(keyframes, frame)
        if value is not None:
            pose[" / ".join(path) or "?"] = value
    cache[frame] = pose
    return pose


def compare(pos_a, pos_b):
    """두 자세의 차이를 반환한다. 허용 오차는 max(0.5, 값의 10%, 상한 2.0).

    키프레임 선형 보간은 클립 경계와 이징 때문에 작은 오차를 내므로(원샷의
    마지막 프레임는 아직 idle로 수렴 중인 값), 그 노이즈는 걸러내고 실제로
    눈에 띄는 자세 차이만 잡는다. 0.5는 위치 px/각도 도/크기 % 단위에서
    거의 지각되지 않는 차이의 하한이다.
    """
    worst = 0.0
    worst_path = None
    for path in sorted(set(pos_a) & set(pos_b)):
        a, b = pos_a[path], pos_b[path]
        if len(a) != len(b):
            continue
        for x, y in zip(a, b):
            limit = max(0.5, min(2.0, 0.1 * max(abs(x), abs(y))))
            if abs(x - y) > limit:
                diff = abs(x - y)
                if diff > worst:
                    worst, worst_path = diff, path
    return worst, worst_path


def check_loops(doc, markers, report):
    """루프는 시작=끝, 원샷은 시작=끝=idle 자세인지 검사한다.

    클립 [S, S+D]는 프레임 S..S+D-1을 그리고 S+D에서 S로 감싼다(S+D는 다음
    클립의 첫 프레임). 그래서 클립의 끝 자세는 S+D-1에서 평가한다 — 닫힌
    루프에서 curve((D-1)/D)는 curve(1)=curve(0)에 가깝다.
    """
    if not markers:
        return
    cache = {}
    idle_start = None
    for name, start, end in markers:
        if name == "idle":
            idle_start = pose_at(doc, start, cache)

    for name, start, end in markers:
        first = pose_at(doc, start, cache)
        last = pose_at(doc, end - 1, cache)
        if not first:
            report.warn(f"마커 '{name}' 구간에서 애니메이션 프로퍼티를 찾지 못했습니다.")
            continue
        diff, path = compare(first, last)
        if name in LOOP_MARKERS:
            if diff > 0:
                report.warn(
                    f"루프 '{name}'이(가) 닫히지 않습니다: 시작/끝 자세 차이 "
                    f"{diff:.2f} ('{path}'). 반복할 때 튀어 보입니다."
                )
            else:
                report.ok(f"루프 '{name}' 닫힘 (시작 = 끝)")
        else:
            if diff > 0:
                report.warn(
                    f"원샷 '{name}'이(가) 시작 자세로 돌아오지 않습니다: 차이 "
                    f"{diff:.2f} ('{path}')."
                )
            elif idle_start is not None:
                diff2, path2 = compare(first, idle_start)
                if diff2 > 0:
                    report.warn(
                        f"원샷 '{name}'의 시작 자세가 idle 시작 자세와 다릅니다: "
                        f"차이 {diff2:.2f} ('{path2}'). 앱은 150ms 크로스페이드로 "
                        "완충하지만 같게 두는 것이 좋습니다."
                    )
    report.info("루프 닫힘 검사는 키프레임 선형 보간 근사입니다(이징 무시).")


# --.main ----------------------------------------------------------------------


def main():
    if len(sys.argv) != 2:
        print("사용법: python3 scripts/check_draky_lottie.py <draky.json 또는 draky.lottie>")
        return 2
    path = sys.argv[1]
    report = Report()
    print(f"검사: {path}")

    doc = load_lottie(path, report)
    if doc is None:
        report.print_result()
        return 1
    if not isinstance(doc, dict):
        report.fail("문서 최상위가 객체가 아닙니다.")
        report.print_result()
        return 1

    if check_basics(doc, report):
        markers = check_markers(doc, report)
        check_features(doc, report)
        check_loops(doc, markers, report)

    return report.print_result()


if __name__ == "__main__":
    sys.exit(main())
