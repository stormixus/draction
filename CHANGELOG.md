# 변경 로그 (Change Log)

`iced-native-port` 브랜치의 변경 사항입니다 (`master` 이후, 2026-12-18).

## 새로 추가된 것

- **네이티브 데스크톱 앱**: 순수 Rust iced 기반 앱이 기존 Tauri/React UI를
  대체합니다. 메인 창(실행 기록, 규칙, 되돌리기, 설정 8개 패널), 항상 최상단에
  떠 있는 투명 Draky 오버레이 창, 시스템 트레이, macOS 앱 메뉴를 지원합니다.
- **Draky Lottie 애니메이션**: Smooth(Lottie) 모드가 기본입니다. 설정 > Draky에서
  기존 스프라이트 방식(Classic)으로 바꿀 수 있고, 데이터 디렉터리에
  `draky.json`을 넣으면 컴파일 없이 애니메이션을 교체할 수 있습니다.
- **실행 다시 시도 / 되돌리기 / 규칙 켜기·끄기**: 실패한 실행은 다시 시도하고,
  가장 최근 받기는 되돌릴 수 있으며, 규칙은 메인 창에서 켜고 끌 수 있습니다.
- **안전 설정 실반영**: 허용 폴더, 위험 노드, 실행 전 확인이 코어에서
  실제로 강제됩니다.
- **로그인 시 실행, 단일 인스턴스, 트레이로 숨기기**: 닫기 버튼은 창을 숨기고,
  두 번째 실행은 실행 중인 인스턴스를 데운 뒤 끝납니다.
- **한국어/영어 UI**: 모든 문구가 번역표를 거치며, 시간은 컴퓨터 시간대로
  표시됩니다.

## 동작 변경

- **옮김(Move) 모드는 원본을 실제로 삭제합니다**: 사본의 해시 검증이 맞으면
  원본 파일이 삭제됩니다. 설정 화면의 안내 문구가 이를 명시합니다
  ("사본이 검증된 후 원본을 삭제합니다").
- **허용 폴더가 강제됩니다**: 워크플로는 허용된 폴더 안에서만 파일을 쓰거나
  옮길 수 있고(받은 파일함은 항상 허용), 밖으로 쓰려는 실행은 차단되고
  실패 기록으로 남습니다.
- **실행 전 확인**: 워크플로가 시스템 폴더(예: `~/Library`)에 쓰거나 파일을
  한 번에 100개 이상 받으면 확인 창이 뜹니다. 거부하면 원본은 그대로
  남습니다.
- **동시 실행 1**: 받기 작업은 기본적으로 파일을 하나씩 처리합니다(설정은
  1~8). 이전에는 4로 고정되어 있었습니다.
- **자동 재시도 실반영**: 실패한 실행은 2초 뒤 한 번 자동 재시도됩니다.
  이 설정은 그동안 저장만 되고 무시되었는데 이제 실제로 동작합니다
  (기본은 꺼짐).
## 아직 동작하지 않는 것

- 파일이 이미 옮겨진 뒤 실패한 실행의 자동 재시도는 파일을 못 찾습니다
  (옮겨진 파일은 남아 있지만 재시도가 옛 경로를 사용합니다).
- 유휴 CPU 사용률이 코어 하나당 약 7%로, 5% 목표를 채우지 못합니다.
- Smooth(Lottie) 모드에서도 스프라이트 표(~64 MB)가 시작 때 디코딩됩니다.
- 동작 감소(reduce_motion)에서 설정 미리보기는 Lottie 정지 프레임 대신
  스프라이트 프레임을 보여줍니다.
- 업데이트 채널이 없습니다("업데이트 확인" 버튼이 사실대로 알립니다).
  페어링은 백엔드가 없습니다.
- 위험 노드(exec/ssh/delete)는 이 버전에서 차단되며 허용해도 실행할 수
  없습니다.

---

## English summary

- **New native desktop app** (pure Rust iced) replaces the Tauri/React UI:
  main window (runs, rules, undo, 8 settings panes), transparent
  always-on-top Draky overlay, system tray, macOS app menu, launch at
  login, single instance, close-to-tray.
- **Draky Lottie animation** (Smooth mode, default) with a Classic sprite
  fallback and an "Animation style" option; a `draky.json` in the data
  dir overrides the animation without compiling.
- **Run retry, undo and rule toggles** in the main window; **Safety
  settings** (allowed folders, dangerous nodes, confirmations) are
  enforced in the core.
- **Behaviour changes**: move mode really removes the original (after the
  copy's hash verifies); allowed folders are enforced (writes outside are
  blocked as failed runs); confirmations before system-folder writes and
  >100-file batches; ingest concurrency defaults to 1 (serial, was
  hardcoded 4); the auto-retry setting now works (off by default).
- **Korean/English UI** throughout; times in the local timezone.
- **Still not working**: auto retry after a move-then-fail (stale path);
  idle CPU ~7% of one core (target <5%); the sprite table is decoded at
  boot even in Smooth mode; previews show sprite frames under
  reduce_motion; no update channel; pairing has no backend; dangerous
  nodes cannot run in this version.
