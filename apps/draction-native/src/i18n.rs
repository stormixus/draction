//! Localization table ported from `apps/draction-desktop/src/lib/i18n/index.ts`.
//!
//! Every English string the React UI wraps in `t(...)` appears as a key here,
//! with its Korean translation. Unknown keys fall through to English, exactly
//! like `translate()` in the TypeScript source.
//!
//! The table lives in one `const` array so the key list and the translations
//! can never drift apart, and the parity test below can count them.

/// Two locales are supported, mirroring `SUPPORTED_LANGUAGES` in the React app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Locale {
    /// English.
    #[default]
    En,
    /// Korean.
    Ko,
}

impl Locale {
    /// Normalize a raw `settings.language` value into a supported locale.
    ///
    /// Anything unrecognized becomes English, matching `normalizeLocale`.
    pub fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ko" => Self::Ko,
            _ => Self::En,
        }
    }
}

/// English source string → Korean translation.
///
/// Ported entry-for-entry from the `KO` object in
/// `apps/draction-desktop/src/lib/i18n/index.ts`, followed by the strings the
/// iced app needs that the React app does not have yet.
const KO: [(&str, &str); 322] = [
    ("Runs", "실행"),
    ("Rules", "규칙"),
    ("General", "일반"),
    ("Inbox", "받은 파일함"),
    ("Rules behavior", "규칙 동작"),
    ("Connections", "연결"),
    ("Safety", "안전"),
    ("Advanced", "고급"),
    ("About", "정보"),
    ("API connected · 127.0.0.1", "API 연결됨 · 127.0.0.1"),
    ("Disconnected", "연결 끊김"),
    ("Initializing…", "초기화 중…"),
    ("App-wide preferences.", "앱 전체 설정입니다."),
    ("Startup", "시작"),
    ("Launch at login", "로그인 시 실행"),
    (
        "Draction starts when you sign in to your Mac.",
        "Mac에 로그인하면 Draction을 자동으로 시작합니다.",
    ),
    ("Show Draky on launch", "시작할 때 Draky 표시"),
    (
        "The desktop overlay appears immediately.",
        "데스크톱 오버레이를 바로 표시합니다.",
    ),
    ("Run minimized", "최소화로 실행"),
    (
        "Hide the dashboard window; only the overlay stays visible.",
        "대시보드 창을 숨기고 오버레이만 표시합니다.",
    ),
    ("Appearance", "모양"),
    ("Theme", "테마"),
    ("Soft-Pro light is in preview.", "Soft-Pro 라이트 테마는 미리보기 상태입니다."),
    ("System (Dark)", "시스템 (다크)"),
    ("Dark", "다크"),
    ("Light", "라이트"),
    ("Accent color", "강조 색상"),
    (
        "Used by buttons, switches and Draky's glow.",
        "버튼, 스위치, Draky 광원에 사용됩니다.",
    ),
    ("Emerald", "에메랄드"),
    ("Teal", "틸"),
    ("Violet", "바이올렛"),
    ("Pink", "핑크"),
    ("Amber", "앰버"),
    ("Reduce motion", "동작 줄이기"),
    (
        "Drops Draky's idle bobbing and most transitions.",
        "Draky의 대기 애니메이션과 대부분의 전환 효과를 줄입니다.",
    ),
    ("Language & region", "언어 및 지역"),
    ("Display language", "표시 언어"),
    ("Date format", "날짜 형식"),
    (
        "Where dropped files land before workflows pick them up.",
        "워크플로가 처리하기 전 드롭한 파일이 머무는 곳입니다.",
    ),
    ("Inbox folder", "받은 파일함 폴더"),
    ("Location", "위치"),
    (
        "Files are organized by date inside this folder.",
        "이 폴더 안에서 파일이 날짜별로 정리됩니다.",
    ),
    ("On drop", "드롭 시"),
    (
        "'Move' takes the original off your desktop. 'Copy' leaves it.",
        "'이동'은 원본을 옮기고, '복사'는 원본을 남깁니다.",
    ),
    ("Move", "이동"),
    ("Copy", "복사"),
    ("Conflict resolution", "이름 충돌 처리"),
    (
        "When a file with the same name already exists.",
        "같은 이름의 파일이 이미 있을 때의 처리 방식입니다.",
    ),
    ("Append timestamp", "시간 붙이기"),
    ("Rename with counter", "번호 붙여 이름 변경"),
    ("Overwrite", "덮어쓰기"),
    ("Skip", "건너뛰기"),
    ("Date subfolders", "날짜 하위 폴더"),
    (
        "Group ingested files into YYYY-MM-DD folders.",
        "수집한 파일을 YYYY-MM-DD 폴더로 묶습니다.",
    ),
    ("Capacity", "용량"),
    ("Inbox size limit", "받은 파일함 용량 제한"),
    (
        "Older files are flagged but not deleted.",
        "오래된 파일은 표시만 하고 삭제하지 않습니다.",
    ),
    ("Auto-archive", "자동 보관"),
    (
        "Move processed files into ~/Draction/Archive after…",
        "처리된 파일을 일정 기간 뒤 ~/Draction/Archive로 옮깁니다.",
    ),
    ("Off", "사용 안 함"),
    ("days", "일"),
    ("Undo", "되돌리기"),
    ("Undo window", "되돌리기 가능 시간"),
    (
        "Time to 'oops' and restore a dropped file.",
        "실수로 드롭한 파일을 복원할 수 있는 시간입니다.",
    ),
    ("seconds", "초"),
    ("minutes", "분"),
    ("Undo history depth", "되돌리기 기록 수"),
    (
        "Number of recent ingests Draky remembers.",
        "Draky가 기억하는 최근 수집 기록 수입니다.",
    ),
    ("events", "건"),
    (
        "How Draction picks and runs rules on incoming files.",
        "들어오는 파일에 어떤 규칙을 적용하고 실행할지 정합니다.",
    ),
    ("Matching", "매칭"),
    ("Match policy", "매칭 정책"),
    (
        "v0.1 runs the first matching rule only.",
        "v0.1에서는 처음 매칭된 규칙만 실행합니다.",
    ),
    ("First-match wins", "첫 매칭 우선"),
    ("All matches", "모든 매칭"),
    ("Concurrency", "동시 실행"),
    (
        "Files are processed one at a time in v0.1.",
        "v0.1에서는 파일을 하나씩 처리합니다.",
    ),
    ("Serial (1 worker)", "순차 (작업자 1개)"),
    ("Parallel (2 workers)", "병렬 (작업자 2개)"),
    ("Parallel (4 workers)", "병렬 (작업자 4개)"),
    ("Unmatched files", "매칭되지 않은 파일"),
    (
        "Files that don't match any rule.",
        "어떤 규칙에도 매칭되지 않은 파일입니다.",
    ),
    ("Keep in Inbox", "받은 파일함에 유지"),
    ("Flag only", "표시만 하기"),
    ("Archive", "보관"),
    ("Workflow execution", "워크플로 실행"),
    ("On node failure", "작업 실패 시"),
    (
        "Stop workflow at the first failed node.",
        "처음 실패한 작업에서 워크플로를 중단합니다.",
    ),
    ("Fail-fast (default)", "즉시 실패 (기본)"),
    ("Continue workflow", "워크플로 계속"),
    ("Auto retry", "자동 재시도"),
    (
        "Manually retry from the Runs panel.",
        "실행 패널에서 수동으로 다시 시도합니다.",
    ),
    ("Keep partial artifacts", "부분 산출물 보존"),
    (
        "Files produced before the failure are preserved.",
        "실패 전 생성된 파일을 보존합니다.",
    ),
    ("Notifications", "알림"),
    ("Toast on success", "성공 시 토스트"),
    ("Toast on failure", "실패 시 토스트"),
    ("Sound", "소리"),
    ("Soft chime", "부드러운 차임"),
    ("Draky chirp", "Draky 소리"),
    (
        "Your desktop fairy. Tune how she looks, where she lives and how chatty she is.",
        "데스크톱 요정 Draky의 모습, 위치, 말수를 조정합니다.",
    ),
    ("Idle · awake", "대기 · 깨어 있음"),
    (
        "A tiny teal dragon that lives at the corner of your screen. Drop files onto her — she eats them, sorts them, and burps a little log.",
        "화면 모서리에 사는 작은 틸색 드래곤입니다. 파일을 올려두면 먹고, 정리하고, 작은 로그를 남깁니다.",
    ),
    ("Wave hello", "인사하기"),
    ("Reset position", "위치 초기화"),
    ("Animation", "애니메이션"),
    ("Animation style", "애니메이션 스타일"),
    ("Smooth (Lottie)", "부드럽게 (Lottie)"),
    ("Classic (sprites)", "클래식 (스프라이트)"),
    ("Reload", "새로 고침"),
    (
        "Smooth plays the Lottie animation; Classic uses the sprite frames. Reload re-reads an override file.",
        "부드럽게는 Lottie 애니메이션을 재생하고, 클래식은 스프라이트 프레임을 사용합니다. 새로 고침은 오버라이드 파일을 다시 읽습니다.",
    ),
    ("Presence", "표시"),
    ("Show overlay", "오버레이 표시"),
    (
        "Hide Draky entirely; ingests still work via menu bar.",
        "Draky를 숨깁니다. 메뉴바를 통한 수집은 계속 동작합니다.",
    ),
    ("Always on top", "항상 위에 표시"),
    ("Snap to corner", "모서리에 붙이기"),
    (
        "Lock Draky to whichever corner you drag her to.",
        "드래그한 모서리에 Draky를 고정합니다.",
    ),
    ("Size", "크기"),
    (
        "Affects the overlay window only — not the dashboard preview.",
        "오버레이 창에만 적용되고 대시보드 미리보기에는 적용되지 않습니다.",
    ),
    ("Personality", "성격"),
    ("Voice", "말투"),
    (
        "How chatty Draky's toasts and tooltips are.",
        "Draky 토스트와 툴팁의 말수를 정합니다.",
    ),
    ("Friendly (default)", "친근함 (기본)"),
    ("Professional", "전문적"),
    ("Silent", "조용함"),
    ("Burp on success", "성공 시 효과"),
    (
        "The cute exhale animation after eating files.",
        "파일을 먹은 뒤 귀여운 숨 내쉬기 애니메이션입니다.",
    ),
    ("Idle behaviors", "대기 동작"),
    (
        "Yawn, stretch, look at the cursor when bored.",
        "심심할 때 하품, 스트레칭, 커서 바라보기를 합니다.",
    ),
    ("File reactions", "파일 반응"),
    ("Show file-type munch", "파일 유형별 먹기 표시"),
    (
        "Different chew animation per common type.",
        "일반 파일 유형마다 다른 먹기 애니메이션을 보여줍니다.",
    ),
    (
        "Local services that can talk to Draction.",
        "Draction과 통신할 수 있는 로컬 서비스입니다.",
    ),
    ("Local API", "로컬 API"),
    ("HTTP port", "HTTP 포트"),
    ("Bind address", "바인드 주소"),
    (
        "Localhost only — never exposed to the network.",
        "로컬호스트 전용이며 네트워크에 공개되지 않습니다.",
    ),
    ("Bearer token", "Bearer 토큰"),
    (
        "Required for OpenClaw and other clients.",
        "OpenClaw 및 기타 클라이언트에 필요합니다.",
    ),
    ("Rotate", "교체"),
    ("Bearer token rotated", "Bearer 토큰을 교체했습니다"),
    ("Could not rotate token", "토큰을 교체할 수 없습니다"),
    ("OpenClaw bridge", "OpenClaw 브리지"),
    (
        "The optional AI peer that suggests rules.",
        "규칙을 제안하는 선택형 AI 피어입니다.",
    ),
    ("Status", "상태"),
    ("Connected", "연결됨"),
    ("Not connected", "연결 안 됨"),
    ("Auto-suggest rules", "규칙 자동 제안"),
    (
        "Draky asks 'always do this?' after each ingest.",
        "각 수집 뒤 Draky가 '항상 이렇게 할까요?'라고 묻습니다.",
    ),
    ("Send file metadata", "파일 메타데이터 전송"),
    (
        "Filename, size, mime — never file contents.",
        "파일명, 크기, MIME만 전송하며 내용은 보내지 않습니다.",
    ),
    ("Pairing", "페어링"),
    ("Pair OpenClaw", "OpenClaw 페어링"),
    (
        "Scan from OpenClaw's \"Add bridge\" screen, or enter the code manually. Pairing approval is required from this device.",
        "OpenClaw의 \"브리지 추가\" 화면에서 스캔하거나 코드를 직접 입력하세요. 이 기기에서 페어링 승인이 필요합니다.",
    ),
    ("Approve incoming", "요청 승인"),
    (
        "Limits and confirmations that protect you from oopsies.",
        "실수를 막기 위한 제한과 확인 설정입니다.",
    ),
    ("Path scopes", "경로 범위"),
    (
        "Workflows can only read or write inside these roots.",
        "워크플로는 이 루트 안에서만 읽고 쓸 수 있습니다.",
    ),
    ("Allowed scope", "허용된 범위"),
    ("Remove", "제거"),
    ("Add", "추가"),
    ("Dangerous nodes", "위험한 작업"),
    (
        "Disabled by default. Each one needs a second confirmation.",
        "기본적으로 꺼져 있으며 각각 추가 확인이 필요합니다.",
    ),
    ("run shell commands", "셸 명령 실행"),
    ("remote shell", "원격 셸"),
    ("permanently remove files", "파일 영구 삭제"),
    ("Confirmations", "확인"),
    ("Confirm rules that touch system folders", "시스템 폴더를 건드리는 규칙 확인"),
    ("Confirm batch ingests over 100 files", "100개 초과 일괄 수집 확인"),
    (
        "For power users — most folks should leave these alone.",
        "고급 사용자를 위한 설정입니다. 대부분은 그대로 두면 됩니다.",
    ),
    ("Storage", "저장소"),
    ("Database", "데이터베이스"),
    ("Events, runs and audit trail.", "이벤트, 실행 기록, 감사 로그입니다."),
    ("Reveal", "보기"),
    ("Database revealed", "데이터베이스 위치를 열었습니다"),
    ("Rules file", "규칙 파일"),
    ("Workflows file", "워크플로 파일"),
    ("Logs", "로그"),
    ("Log level", "로그 레벨"),
    ("Persist logs", "로그 보관"),
    ("Open log folder", "로그 폴더 열기"),
    ("Open", "열기"),
    ("Log folder opened", "로그 폴더를 열었습니다"),
    ("Reset", "초기화"),
    ("Reset to defaults", "기본값으로 초기화"),
    (
        "Restores General, Inbox and Draky panes only.",
        "일반, 받은 파일함, Draky 패널만 복원합니다.",
    ),
    ("Settings reset", "설정을 초기화했습니다"),
    ("Reset failed", "초기화 실패"),
    ("Clear database", "데이터베이스 비우기"),
    (
        "Removes all events, runs and undo history.",
        "모든 이벤트, 실행 기록, 되돌리기 기록을 제거합니다.",
    ),
    (
        "Clear all events, runs and undo history?",
        "모든 이벤트, 실행 기록, 되돌리기 기록을 비울까요?",
    ),
    ("Database history cleared", "데이터베이스 기록을 비웠습니다"),
    ("Clear…", "비우기…"),
    ("Erase Draction", "Draction 삭제"),
    (
        "Deletes ~/Draction entirely. Cannot be undone.",
        "~/Draction 전체를 삭제합니다. 되돌릴 수 없습니다.",
    ),
    (
        "Erase settings, rules, workflows and runtime folders? This cannot be undone.",
        "설정, 규칙, 워크플로, 런타임 폴더를 삭제할까요? 되돌릴 수 없습니다.",
    ),
    ("Runtime data erased", "런타임 데이터를 삭제했습니다"),
    ("Erase…", "삭제…"),
    ("Command failed", "명령 실패"),
    (
        "A tiny, magical fairy living on your desktop. She happily munches your files and magically organizes them into folders. Made with love and a lot of caffeine.",
        "데스크톱에 사는 작고 마법 같은 요정입니다. 파일을 맛있게 먹고 폴더에 정리해 줍니다. 애정과 카페인으로 만들었습니다.",
    ),
    ("Check for updates", "업데이트 확인"),
    ("Draction is up to date", "Draction이 최신입니다"),
    ("v0.1.4 is the current local build.", "v0.1.4가 현재 로컬 빌드입니다."),
    ("Release notes", "릴리스 노트"),
    ("No bundled release notes yet.", "아직 포함된 릴리스 노트가 없습니다."),
    ("View on GitHub →", "GitHub에서 보기 →"),
    ("System", "시스템"),
    ("Engine", "엔진"),
    ("Database schema", "데이터베이스 스키마"),
    ("All", "전체"),
    ("Completed", "완료"),
    ("Failed", "실패"),
    ("Running", "실행 중"),
    ("Refresh", "새로고침"),
    ("Failed to load runs:", "실행 기록을 불러오지 못했습니다:"),
    ("Loading runs…", "실행 기록 로딩 중…"),
    ("No runs found.", "실행 기록이 없습니다."),
    ("Run Detail", "실행 상세"),
    ("Run ID", "실행 ID"),
    ("Event ID", "이벤트 ID"),
    ("Rule ID", "규칙 ID"),
    ("Workflow ID", "워크플로 ID"),
    ("Started", "시작"),
    ("Finished", "종료"),
    ("Duration", "소요 시간"),
    ("File", "파일"),
    ("Error", "오류"),
    ("Artifacts", "산출물"),
    ("Failed to load rules:", "규칙을 불러오지 못했습니다:"),
    ("Loading rules…", "규칙 로딩 중…"),
    ("No rules configured.", "설정된 규칙이 없습니다."),
    // Strings this app needs that the React table does not have yet.
    ("Retry", "다시 시도"),
    ("Retrying…", "다시 시도 중…"),
    ("Retry failed:", "다시 시도하지 못했습니다:"),
    ("Run retried", "다시 시도했습니다"),
    ("Undo failed:", "되돌리지 못했습니다:"),
    // The runs pane's "load more" button (step 9-8a): the React app loads a
    // fixed `?limit=50` and has no such button.
    ("Load more", "더 보기"),
    // The ingest success toast. The count is a `{count}` placeholder inside
    // the translated string, so Korean keeps its own word order ("파일 1개를
    // 받은 파일함에 추가했습니다") instead of a concatenated "1 <sentence>".
    // English pluralises; both numbers share the Korean sentence.
    (
        "{count} file added to Inbox",
        "파일 {count}개를 받은 파일함에 추가했습니다",
    ),
    (
        "{count} files added to Inbox",
        "파일 {count}개를 받은 파일함에 추가했습니다",
    ),
    ("Undo restored the file", "파일을 원래 위치로 되돌렸습니다"),
    ("Undo removed the Inbox copy", "받은 파일함 사본을 삭제했습니다"),
    ("Failed to toggle rule:", "규칙을 변경하지 못했습니다:"),
    ("Failed to save settings:", "설정을 저장하지 못했습니다:"),
    ("Drop files or folders here", "파일이나 폴더를 여기에 놓으세요"),
    ("Release to ingest", "놓으면 수집합니다"),
    ("Ingesting…", "수집 중…"),
    ("Coming in next step", "다음 단계에서 추가됩니다"),
    ("Close", "닫기"),
    ("Dismiss", "닫기"),
    ("Unknown error", "알 수 없는 오류"),
    ("Cancel", "취소"),
    // The confirm dialog's buttons drop the ellipsis the Advanced-pane
    // triggers ("Clear…", "Erase…") carry; inside the dialog the action is
    // already being confirmed.
    ("Clear", "비우기"),
    ("Erase", "삭제"),
    ("Pairing is not available yet", "페어링은 아직 사용할 수 없습니다."),
    // The update check (GitHub Releases).
    ("Checking…", "확인 중…"),
    ("A new version is available", "새 버전이 있습니다"),
    ("Open release page", "릴리스 페이지 열기"),
    ("No release has been published yet.", "아직 공개된 릴리스가 없습니다."),
    ("Could not check for updates", "업데이트를 확인하지 못했습니다"),
    ("Not active yet", "아직 적용 안 됨"),
    // Option labels the React table leaves in English: its `trOptions` only
    // knows the bare words "days", "seconds", "minutes" and "events", so
    // "7 days" and friends fall through. The iced app translates them.
    ("7 days", "7일"),
    ("14 days", "14일"),
    ("30 days", "30일"),
    ("90 days", "90일"),
    ("10 seconds", "10초"),
    ("30 seconds", "30초"),
    ("60 seconds", "60초"),
    ("2 minutes", "2분"),
    ("3 events", "3건"),
    ("5 events", "5건"),
    ("10 events", "10건"),
    ("25 events", "25건"),
    (
        "The original is deleted after the copy is verified.",
        "사본이 검증된 후 원본을 삭제합니다.",
    ),
    // Tray menu and macOS app menu labels (step 5).
    ("Open Draction", "Draction 열기"),
    ("Show Draky", "Draky 표시"),
    ("Hide Draky", "Draky 숨기기"),
    ("Undo last drop", "마지막 드롭 되돌리기"),
    ("Settings...", "설정…"),
    ("Quit", "종료"),
    ("Edit", "편집"),
    ("View", "보기"),
    ("Window", "창"),
    ("Help", "도움말"),
    ("Cut", "잘라내기"),
    ("Paste", "붙여넣기"),
    ("Select All", "모두 선택"),
    ("Redo", "다시 실행"),
    ("Minimize", "최소화"),
    ("Zoom", "확대"),
    ("Close Window", "창 닫기"),
    ("Enter Full Screen", "전체 화면 실행"),
    ("About Draction", "Draction 정보"),
    ("Hide Draction", "Draction 숨기기"),
    ("Hide Others", "다른 항목 숨기기"),
    ("Services", "서비스"),
    // Launch at login (step 5): the switch reverts and this error shows when
    // the platform login item could not be written or removed.
    (
        "Launch at login could not be changed",
        "로그인 시 실행을 변경할 수 없습니다.",
    ),
    // Run status labels (step 6): the React app renders `run.status` verbatim,
    // but the iced port translates the pill so a Korean locale reads naturally.
    ("completed", "완료"),
    ("failed", "실패"),
    ("running", "실행 중"),
    ("queued", "대기 중"),
    ("cancelled", "취소됨"),
    ("unknown", "알 수 없음"),
    // Rules behavior hints (step 6-2): the core ingest now applies
    // `match_policy`, `concurrency` and `auto_retry`, so the React hints that
    // said "v0.1 runs the first matching rule only" and friends are replaced
    // with hints that describe the real behaviour.
    (
        "Choose how many matching rules run for each file.",
        "파일마다 몇 개의 매칭 규칙을 실행할지 선택합니다.",
    ),
    (
        "How many files are processed at the same time.",
        "한 번에 몇 개의 파일을 처리할지 정합니다.",
    ),
    (
        "Retry a failed run once, automatically.",
        "실패한 실행을 자동으로 한 번 다시 시도합니다.",
    ),
    // Confirm-before-run and the safety/confirmation reasons (step 7-2).
    (
        "A rule would write to {subject}, outside the allowed folders. Add it in Settings > Safety.",
        "규칙이 허용된 폴더 밖인 {subject}에 쓰려고 합니다. 안전 설정에서 허용하세요.",
    ),
    (
        "The '{subject}' node is dangerous and is not allowed. Enable it in Settings > Safety.",
        "'{subject}' 작업은 위험해서 허용되지 않습니다. 안전 설정에서 활성화하세요.",
    ),
    (
        "The '{subject}' node is allowed, but this version cannot run it yet.",
        "'{subject}' 작업은 허용되었지만 이 버전에서는 아직 실행할 수 없습니다.",
    ),
    (
        "The confirmation was declined: the rule would have written to {subject}.",
        "확인이 거부되었습니다: 규칙이 {subject}에 쓰려고 했습니다.",
    ),
    (
        "The rule would write to {subject}, a system folder, but this client cannot ask. Turn off 'system_folders' in Settings > Safety.",
        "규칙이 시스템 폴더인 {subject}에 쓰려고 하지만 이 클라이언트는 확인을 요청할 수 없습니다. 안전 설정에서 'system_folders'를 끄세요.",
    ),
    ("Confirmation needed", "확인이 필요합니다"),
    (
        "A rule would write to a system folder. Nothing is written until you confirm.",
        "규칙이 시스템 폴더에 쓰려고 합니다. 확인하기 전에는 아무것도 쓰지 않습니다.",
    ),
    (
        "This drop has {count} files. Ingest all of them?",
        "이 드롭에 파일이 {count}개 있습니다. 모두 수집할까요?",
    ),
    ("Rule", "규칙"),
    ("Run", "실행"),
    ("Open Safety settings", "안전 설정 열기"),
    // The Dangerous-nodes hint is honest about this version (step 7-2); the
    // old React hint ("each one needs a second confirmation") stays for parity.
    (
        "Disabled by default. This version blocks these nodes and cannot run them even when allowed.",
        "기본적으로 비활성화됩니다. 이 버전은 이러한 작업을 차단하며 허용되더라도 실행할 수 없습니다.",
    ),
    // The batch-refusal toast (step 7-3): built from the structured
    // ConfirmationRefused fields, never the core's English message. A user
    // cancel is information; an unavailable confirmation is an error.
    (
        "Cancelled the ingest of {count} files. The originals are untouched.",
        "파일 {count}개 수집을 취소했습니다. 원본은 그대로 있습니다.",
    ),
    (
        "Batch ingest of {count} files needs confirmation, but this client cannot ask. Turn off 'batch_ingest' in Settings > Safety.",
        "파일 {count}개 일괄 수집에 확인이 필요하지만 이 클라이언트는 확인을 요청할 수 없습니다. 안전 설정에서 'batch_ingest'를 끄세요.",
    ),
    ("The confirmation was declined; nothing was written.", "확인이 거부되었습니다. 아무것도 쓰지 않았습니다."),
    (
        "A confirmation is needed, but this client cannot ask. Turn off the confirmation in Settings > Safety.",
        "확인이 필요하지만 이 클라이언트는 확인을 요청할 수 없습니다. 안전 설정에서 확인 설정을 끄세요.",
    ),
    // The Path-scopes hint (step 7-3): reading is not limited, only writing
    // and moving, and the Inbox is always allowed. The React key above it
    // ("…read or write inside these roots") stays for parity but is no longer
    // used by the iced Safety pane.
    (
        "Workflows can only write or move files inside these folders. The Inbox is always allowed.",
        "워크플로는 이 폴더 안에서만 파일을 쓰거나 옮길 수 있습니다. 받은 파일함은 항상 허용됩니다.",
    ),
];

/// Translate `key` for `locale`, falling back to the key itself.
///
/// This is the iced equivalent of the React `translate(text, locale)`.
pub fn tr(locale: Locale, key: &str) -> String {
    match locale {
        Locale::En => key.to_string(),
        Locale::Ko => KO
            .iter()
            .find(|(source, _)| *source == key)
            .map(|(_, korean)| (*korean).to_string())
            .unwrap_or_else(|| key.to_string()),
    }
}

/// The ingest success toast: "1 file added to Inbox" / "3 files added to
/// Inbox" in English, "파일 1개를 받은 파일함에 추가했습니다" in Korean.
///
/// The count is a `{count}` placeholder inside the translated string, never a
/// concatenated prefix, so each locale keeps its own word order.
pub fn files_added_to_inbox(locale: Locale, count: usize) -> String {
    let key = if count == 1 {
        "{count} file added to Inbox"
    } else {
        "{count} files added to Inbox"
    };
    tr(locale, key).replace("{count}", &count.to_string())
}

/// The localized toast for a refused confirmation, built from the structured
/// fields of the core's `ConfirmationRefused` (never its English message).
///
/// `kind` is the wire name ("batch_ingest" / "system_folders"), `code` is
/// `CONFIRMATION_DECLINED` or `CONFIRMATION_UNAVAILABLE`, and `file_count` is
/// the batch size for `batch_ingest`. A declined batch is information
/// ("Cancelled the ingest of N files…"); an unavailable one is an error naming
/// the Safety setting (step 7-3).
pub fn confirmation_refused_toast(
    locale: Locale,
    kind: &str,
    code: &str,
    file_count: Option<usize>,
) -> String {
    let declined = code == crate::safety_reason::CONFIRMATION_DECLINED;
    let key = match (kind, declined) {
        ("batch_ingest", true) => {
            "Cancelled the ingest of {count} files. The originals are untouched."
        }
        ("batch_ingest", false) => "Batch ingest of {count} files needs confirmation, but this client cannot ask. Turn off 'batch_ingest' in Settings > Safety.",
        ("system_folders", true) => "The confirmation was declined; nothing was written.",
        _ => "A confirmation is needed, but this client cannot ask. Turn off the confirmation in Settings > Safety.",
    };
    tr(locale, key).replace("{count}", &file_count.unwrap_or(0).to_string())
}

/// Every key the Korean dictionary covers.
///
/// Only the duplicate-key test needs it, so it stays out of the binary.
#[cfg(test)]
fn ko_keys() -> impl Iterator<Item = &'static str> {
    KO.iter().map(|(key, _)| *key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The English strings `apps/draction-desktop/src/lib/i18n/index.ts`
    /// wraps in `t(...)`. The parity test fails if any of them loses its
    /// Korean translation, so the port cannot silently drop an entry.
    const TS_TABLE: [&str; 225] = [
        "Runs",
        "Rules",
        "General",
        "Inbox",
        "Rules behavior",
        "Connections",
        "Safety",
        "Advanced",
        "About",
        "API connected · 127.0.0.1",
        "Disconnected",
        "Initializing…",
        "App-wide preferences.",
        "Startup",
        "Launch at login",
        "Draction starts when you sign in to your Mac.",
        "Show Draky on launch",
        "The desktop overlay appears immediately.",
        "Run minimized",
        "Hide the dashboard window; only the overlay stays visible.",
        "Appearance",
        "Theme",
        "Soft-Pro light is in preview.",
        "System (Dark)",
        "Dark",
        "Light",
        "Accent color",
        "Used by buttons, switches and Draky's glow.",
        "Emerald",
        "Teal",
        "Violet",
        "Pink",
        "Amber",
        "Reduce motion",
        "Drops Draky's idle bobbing and most transitions.",
        "Language & region",
        "Display language",
        "Date format",
        "Where dropped files land before workflows pick them up.",
        "Inbox folder",
        "Location",
        "Files are organized by date inside this folder.",
        "On drop",
        "'Move' takes the original off your desktop. 'Copy' leaves it.",
        "Move",
        "Copy",
        "Conflict resolution",
        "When a file with the same name already exists.",
        "Append timestamp",
        "Rename with counter",
        "Overwrite",
        "Skip",
        "Date subfolders",
        "Group ingested files into YYYY-MM-DD folders.",
        "Capacity",
        "Inbox size limit",
        "Older files are flagged but not deleted.",
        "Auto-archive",
        "Move processed files into ~/Draction/Archive after…",
        "Off",
        "days",
        "Undo",
        "Undo window",
        "Time to 'oops' and restore a dropped file.",
        "seconds",
        "minutes",
        "Undo history depth",
        "Number of recent ingests Draky remembers.",
        "events",
        "How Draction picks and runs rules on incoming files.",
        "Matching",
        "Match policy",
        "v0.1 runs the first matching rule only.",
        "First-match wins",
        "All matches",
        "Concurrency",
        "Files are processed one at a time in v0.1.",
        "Serial (1 worker)",
        "Parallel (2 workers)",
        "Parallel (4 workers)",
        "Unmatched files",
        "Files that don't match any rule.",
        "Keep in Inbox",
        "Flag only",
        "Archive",
        "Workflow execution",
        "On node failure",
        "Stop workflow at the first failed node.",
        "Fail-fast (default)",
        "Continue workflow",
        "Auto retry",
        "Manually retry from the Runs panel.",
        "Keep partial artifacts",
        "Files produced before the failure are preserved.",
        "Notifications",
        "Toast on success",
        "Toast on failure",
        "Sound",
        "Soft chime",
        "Draky chirp",
        "Your desktop fairy. Tune how she looks, where she lives and how chatty she is.",
        "Idle · awake",
        "A tiny teal dragon that lives at the corner of your screen. Drop files onto her — she eats them, sorts them, and burps a little log.",
        "Wave hello",
        "Reset position",
        "Presence",
        "Show overlay",
        "Hide Draky entirely; ingests still work via menu bar.",
        "Always on top",
        "Snap to corner",
        "Lock Draky to whichever corner you drag her to.",
        "Size",
        "Affects the overlay window only — not the dashboard preview.",
        "Personality",
        "Voice",
        "How chatty Draky's toasts and tooltips are.",
        "Friendly (default)",
        "Professional",
        "Silent",
        "Burp on success",
        "The cute exhale animation after eating files.",
        "Idle behaviors",
        "Yawn, stretch, look at the cursor when bored.",
        "File reactions",
        "Show file-type munch",
        "Different chew animation per common type.",
        "Local services that can talk to Draction.",
        "Local API",
        "HTTP port",
        "Bind address",
        "Localhost only — never exposed to the network.",
        "Bearer token",
        "Required for OpenClaw and other clients.",
        "Rotate",
        "Bearer token rotated",
        "Could not rotate token",
        "OpenClaw bridge",
        "The optional AI peer that suggests rules.",
        "Status",
        "Connected",
        "Not connected",
        "Auto-suggest rules",
        "Draky asks 'always do this?' after each ingest.",
        "Send file metadata",
        "Filename, size, mime — never file contents.",
        "Pairing",
        "Pair OpenClaw",
        "Scan from OpenClaw's \"Add bridge\" screen, or enter the code manually. Pairing approval is required from this device.",
        "Approve incoming",
        "Limits and confirmations that protect you from oopsies.",
        "Path scopes",
        "Workflows can only read or write inside these roots.",
        "Allowed scope",
        "Remove",
        "Add",
        "Dangerous nodes",
        "Disabled by default. Each one needs a second confirmation.",
        "run shell commands",
        "remote shell",
        "permanently remove files",
        "Confirmations",
        "Confirm rules that touch system folders",
        "Confirm batch ingests over 100 files",
        "For power users — most folks should leave these alone.",
        "Storage",
        "Database",
        "Events, runs and audit trail.",
        "Reveal",
        "Database revealed",
        "Rules file",
        "Workflows file",
        "Logs",
        "Log level",
        "Persist logs",
        "Open log folder",
        "Open",
        "Log folder opened",
        "Reset",
        "Reset to defaults",
        "Restores General, Inbox and Draky panes only.",
        "Settings reset",
        "Reset failed",
        "Clear database",
        "Removes all events, runs and undo history.",
        "Clear all events, runs and undo history?",
        "Database history cleared",
        "Clear…",
        "Erase Draction",
        "Deletes ~/Draction entirely. Cannot be undone.",
        "Erase settings, rules, workflows and runtime folders? This cannot be undone.",
        "Runtime data erased",
        "Erase…",
        "Command failed",
        "A tiny, magical fairy living on your desktop. She happily munches your files and magically organizes them into folders. Made with love and a lot of caffeine.",
        "Check for updates",
        "Draction is up to date",
        "v0.1.4 is the current local build.",
        "Release notes",
        "No bundled release notes yet.",
        "View on GitHub →",
        "System",
        "Engine",
        "Database schema",
        "All",
        "Completed",
        "Failed",
        "Running",
        "Refresh",
        "Failed to load runs:",
        "Loading runs…",
        "No runs found.",
        "Run Detail",
        "Run ID",
        "Event ID",
        "Rule ID",
        "Workflow ID",
        "Started",
        "Finished",
        "Duration",
        "File",
        "Error",
        "Artifacts",
        "Failed to load rules:",
        "Loading rules…",
        "No rules configured.",
    ];

    #[test]
    fn table_size_matches_the_typescript_source() {
        // 225 entries in index.ts, plus the 97 iced-only additions.
        assert_eq!(TS_TABLE.len(), 225);
        assert_eq!(KO.len(), TS_TABLE.len() + 97);
    }

    #[test]
    fn every_react_key_is_translated() {
        for key in TS_TABLE {
            assert_ne!(
                tr(Locale::Ko, key),
                key,
                "{key} is missing from the Korean dictionary"
            );
        }
    }

    #[test]
    fn dictionary_has_no_duplicate_keys() {
        let mut keys: Vec<&str> = ko_keys().collect();
        let before = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), before, "the Korean table has duplicate keys");
    }

    /// Every key in the table carries real Korean text: never empty, and never
    /// just the English key passed through. A key with no Korean translation is
    /// a wording bug, so this fails the build.
    #[test]
    fn every_key_has_korean_text() {
        for (key, korean) in KO {
            assert!(
                !korean.trim().is_empty(),
                "{key} has no Korean text"
            );
            assert_ne!(
                korean, key,
                "{key} is untranslated: the Korean entry repeats the English key"
            );
        }
    }

    #[test]
    fn iced_only_strings_are_translated_too() {
        for key in [
            "Retry",
            "Retrying…",
            "Run retried",
            "Undo restored the file",
            "Close",
            "Dismiss",
            "Unknown error",
            "Coming in next step",
            "Failed to save settings:",
            "Cancel",
            "Pairing is not available yet",
            "Checking…",
            "A new version is available",
            "Open release page",
            "No release has been published yet.",
            "Could not check for updates",
            "Not active yet",
            "7 days",
            "14 days",
            "30 days",
            "90 days",
            "10 seconds",
            "30 seconds",
            "60 seconds",
            "2 minutes",
            "3 events",
            "5 events",
            "10 events",
            "Open Draction",
            "Show Draky",
            "Hide Draky",
            "Undo last drop",
            "Settings...",
            "Quit",
            "Edit",
            "View",
            "Window",
            "Help",
            "Cut",
            "Paste",
            "Select All",
            "Redo",
            "Minimize",
            "Zoom",
            "Close Window",
            "Enter Full Screen",
            "About Draction",
            "Hide Draction",
            "Hide Others",
            "Services",
            "25 events",
            "The original is deleted after the copy is verified.",
            "Launch at login could not be changed",
            "Choose how many matching rules run for each file.",
            "How many files are processed at the same time.",
            "Retry a failed run once, automatically.",
            // Confirm-before-run and the safety/confirmation reasons (7-2).
            "A rule would write to {subject}, outside the allowed folders. Add it in Settings > Safety.",
            "The '{subject}' node is dangerous and is not allowed. Enable it in Settings > Safety.",
            "The '{subject}' node is allowed, but this version cannot run it yet.",
            "The confirmation was declined: the rule would have written to {subject}.",
            "The rule would write to {subject}, a system folder, but this client cannot ask. Turn off 'system_folders' in Settings > Safety.",
            "Confirmation needed",
            "A rule would write to a system folder. Nothing is written until you confirm.",
            "This drop has {count} files. Ingest all of them?",
            "Rule",
            "Run",
            "Open Safety settings",
            "Disabled by default. This version blocks these nodes and cannot run them even when allowed.",
            // The batch-refusal toast and the honest Path-scopes hint (7-3).
            "Cancelled the ingest of {count} files. The originals are untouched.",
            "Batch ingest of {count} files needs confirmation, but this client cannot ask. Turn off 'batch_ingest' in Settings > Safety.",
            "The confirmation was declined; nothing was written.",
            "A confirmation is needed, but this client cannot ask. Turn off the confirmation in Settings > Safety.",
            "Workflows can only write or move files inside these folders. The Inbox is always allowed.",
        ] {
            assert_ne!(
                tr(Locale::Ko, key),
                key,
                "{key} must be translated, not passed through"
            );
        }
    }

    #[test]
    fn english_locale_returns_the_key_verbatim() {
        assert_eq!(tr(Locale::En, "Runs"), "Runs");
        assert_eq!(tr(Locale::En, "아무것도 없음"), "아무것도 없음");
    }

    /// The ingest toast keeps the count inside the translated string: English
    /// pluralises, Korean keeps its own word order.
    #[test]
    fn files_added_to_inbox_places_the_count_per_locale() {
        assert_eq!(
            files_added_to_inbox(Locale::En, 1),
            "1 file added to Inbox"
        );
        assert_eq!(
            files_added_to_inbox(Locale::En, 3),
            "3 files added to Inbox"
        );
        assert_eq!(
            files_added_to_inbox(Locale::Ko, 1),
            "파일 1개를 받은 파일함에 추가했습니다"
        );
        assert_eq!(
            files_added_to_inbox(Locale::Ko, 3),
            "파일 3개를 받은 파일함에 추가했습니다"
        );
    }

    #[test]
    fn unknown_keys_fall_back_to_english() {
        assert_eq!(tr(Locale::Ko, "Run retried again"), "Run retried again");
        assert_eq!(tr(Locale::Ko, ""), "");
    }

    /// The batch-refusal toast is built from the structured fields: the count
    /// sits inside the translated sentence, a decline reads as information and
    /// an unavailable confirmation as an error (step 7-3).
    #[test]
    fn confirmation_refused_toast_places_the_count_per_locale() {
        assert_eq!(
            confirmation_refused_toast(
                Locale::Ko,
                "batch_ingest",
                crate::safety_reason::CONFIRMATION_DECLINED,
                Some(101)
            ),
            "파일 101개 수집을 취소했습니다. 원본은 그대로 있습니다."
        );
        assert_eq!(
            confirmation_refused_toast(
                Locale::En,
                "batch_ingest",
                crate::safety_reason::CONFIRMATION_DECLINED,
                Some(101)
            ),
            "Cancelled the ingest of 101 files. The originals are untouched."
        );
        // An unavailable batch names the Safety setting.
        assert!(confirmation_refused_toast(
            Locale::Ko,
            "batch_ingest",
            crate::safety_reason::CONFIRMATION_UNAVAILABLE,
            Some(101)
        )
        .contains("안전 설정"));
        // A declined system-folder run is information too.
        assert_eq!(
            confirmation_refused_toast(
                Locale::Ko,
                "system_folders",
                crate::safety_reason::CONFIRMATION_DECLINED,
                None
            ),
            "확인이 거부되었습니다. 아무것도 쓰지 않았습니다."
        );
    }

    #[test]
    fn locale_normalization_is_case_and_space_insensitive() {
        assert_eq!(Locale::from_setting("KO"), Locale::Ko);
        assert_eq!(Locale::from_setting(" ko "), Locale::Ko);
        assert_eq!(Locale::from_setting("en"), Locale::En);
        assert_eq!(Locale::from_setting("fr"), Locale::En);
        assert_eq!(Locale::default(), Locale::En);
    }

    /// Every string literal passed to `tr(locale, ...)` in the UI code has a
    /// Korean entry, so a new label cannot ship untranslated.
    ///
    /// The scan covers every `.rs` file under `src/` except this one: the
    /// `tr` calls in this file are test fixtures, including deliberate
    /// fall-throughs. Option labels such as "5 GB" reach `tr` through
    /// variables from the option arrays, not as literals at the call site;
    /// they fall through to English exactly like the React `trOptions`.
    #[test]
    fn every_tr_literal_has_a_korean_entry() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = 0;
        let mut missing: Vec<String> = Vec::new();
        collect_tr_literals(&src, &mut |literal| {
            found += 1;
            if !KO.iter().any(|(key, _)| *key == literal) {
                missing.push(literal.to_string());
            }
        });
        // The scan must actually find the UI strings, not pass vacuously.
        assert!(found >= 100, "the scan found only {found} tr() literals");
        assert!(
            missing.is_empty(),
            "these tr() literals have no Korean entry: {missing:?}"
        );
    }

    /// User-visible literals that are legitimately not translated: brand and
    /// character names plus single-glyph decorations. Anything else a text
    /// constructor receives must go through `tr`, or the Korean UI shows an
    /// English fragment.
    const BYPASS_ALLOWLIST: &[(&str, &str)] = &[
        ("Draction", "brand name"),
        ("Draky", "character name"),
        ("×", "close-button glyph"),
        ("›", "chevron glyph"),
        ("z Z", "sleep-bubble decoration"),
        ("S", "small-size glyph on the Draky slider"),
        ("L", "large-size glyph on the Draky slider"),
    ];

    /// The UI surfaces whose visible text must go through `tr`: the panes, the
    /// shared widgets, the shell, the tray/macOS menu and the overlay bubble.
    /// Snapshot tools and test modules are not user-visible and are skipped.
    fn ui_scan_targets() -> Vec<std::path::PathBuf> {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        vec![
            src.join("views"),
            src.join("widgets"),
            src.join("shell"),
            src.join("shell.rs"),
            src.join("tray.rs"),
            src.join("overlay/view.rs"),
        ]
    }

    /// No user-visible string literal reaches a text constructor without going
    /// through `tr`. A literal outside the allowlist is a wording bypass.
    #[test]
    fn no_user_visible_literal_bypasses_tr() {
        let mut literals: Vec<String> = Vec::new();
        for target in ui_scan_targets() {
            collect_bypass_literals(&target, &mut |literal| literals.push(literal.to_string()));
        }
        // The scan must actually find the UI's text() calls, not pass vacuously.
        assert!(
            literals.len() >= 10,
            "the scan found only {} text-constructor literals",
            literals.len()
        );
        let unexpected: Vec<String> = literals
            .iter()
            .filter(|lit| !BYPASS_ALLOWLIST.iter().any(|(allowed, _)| allowed == lit))
            .cloned()
            .collect();
        assert!(
            unexpected.is_empty(),
            "these user-visible literals bypass tr(): {unexpected:?}"
        );
    }

    /// Walk `path` (file or directory) and call `visit` with every string
    /// literal passed directly to a text constructor. Test modules are skipped.
    fn collect_bypass_literals(path: &std::path::Path, visit: &mut dyn FnMut(&str)) {
        if path.is_dir() {
            let Ok(entries) = std::fs::read_dir(path) else {
                return;
            };
            for entry in entries.flatten() {
                collect_bypass_literals(&entry.path(), visit);
            }
            return;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            return;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.ends_with("_tests.rs") || name == "tests.rs" {
            return;
        }
        let Ok(source) = std::fs::read_to_string(path) else {
            return;
        };
        for literal in bypass_literals(&source) {
            visit(&literal);
        }
    }

    /// Every string literal given directly to `text`, `Text::new`,
    /// `Button::new`, `tooltip` or `with_tooltip` instead of through `tr`.
    ///
    /// A constructor whose first argument is `tr(...)`, `format!(...)` or a
    /// variable is not a bypass, so only a literal opening quote counts.
    fn bypass_literals(source: &str) -> Vec<String> {
        let mut out = Vec::new();
        for signature in ["text(", "Text::new(", "Button::new(", "tooltip(", "with_tooltip("] {
            let mut cursor = 0;
            while let Some(rel) = source[cursor..].find(signature) {
                let start = cursor + rel;
                cursor = start + signature.len();
                // The signature must be a whole identifier, not the tail of a
                // longer one (`context(` for `text(`, `my_tooltip(` for
                // `tooltip(`). `with_tooltip(` is matched by its own signature.
                if start > 0
                    && source[..start]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                {
                    continue;
                }
                let arg = skip_whitespace(source, cursor);
                if let Some(literal) = extract_string_literal(source, arg) {
                    out.push(literal);
                }
            }
        }
        out
    }

    /// The string literal whose opening quote is at `from`, escapes resolved.
    fn extract_string_literal(source: &str, from: usize) -> Option<String> {
        let bytes = source.as_bytes();
        if from >= bytes.len() || bytes[from] != b'"' {
            return None;
        }
        let mut cursor = from + 1;
        let mut literal = String::new();
        while cursor < bytes.len() {
            match bytes[cursor] {
                b'\\' => {
                    cursor += 1;
                    let escaped = source[cursor..].chars().next()?;
                    literal.push(escaped);
                    cursor += escaped.len_utf8();
                }
                b'"' => return Some(literal),
                _ => {
                    let ch = source[cursor..].chars().next()?;
                    literal.push(ch);
                    cursor += ch.len_utf8();
                }
            }
        }
        None
    }

    /// Walk `dir` and call `visit` with every string literal that appears as
    /// the second argument of a `tr(...)` call.
    fn collect_tr_literals(dir: &std::path::Path, visit: &mut dyn FnMut(&str)) {
        for entry in std::fs::read_dir(dir).expect("the src directory exists") {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                collect_tr_literals(&path, visit);
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            if path.file_name().and_then(|name| name.to_str()) == Some("i18n.rs") {
                continue;
            }
            let Ok(source) = std::fs::read_to_string(&path) else {
                continue;
            };
            for literal in tr_literals(&source) {
                visit(&literal);
            }
        }
    }

    /// Every string literal after a `tr(` call's comma, with escapes resolved.
    ///
    /// The first argument (the locale) may be any expression; only the second
    /// argument's literal matters. Multi-line calls are handled because the
    /// scan skips whitespace.
    fn tr_literals(source: &str) -> Vec<String> {
        let bytes = source.as_bytes();
        let mut out = Vec::new();
        let mut cursor = 0;

        while let Some(rel) = source[cursor..].find("tr(") {
            let start = cursor + rel;
            cursor = start + "tr(".len();

            // `tr(` must be the whole function name, not the tail of a longer
            // identifier such as `counter(`.
            if source[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                continue;
            }

            // Skip whitespace, then the first argument up to its comma.
            cursor = skip_whitespace(source, cursor);
            while cursor < bytes.len() && bytes[cursor] != b',' {
                cursor += 1;
            }
            if cursor >= bytes.len() {
                break;
            }
            cursor = skip_whitespace(source, cursor + 1);

            // The second argument must be a string literal.
            if cursor >= bytes.len() || bytes[cursor] != b'"' {
                continue;
            }
            cursor += 1;

            let mut literal = String::new();
            while cursor < bytes.len() {
                match bytes[cursor] {
                    b'\\' => {
                        cursor += 1;
                        if cursor < bytes.len() {
                            let escaped = source[cursor..].chars().next().expect("a char");
                            literal.push(escaped);
                            cursor += escaped.len_utf8();
                        }
                    }
                    b'"' => break,
                    _ => {
                        let ch = source[cursor..].chars().next().expect("a char");
                        literal.push(ch);
                        cursor += ch.len_utf8();
                    }
                }
            }
            out.push(literal);
        }

        out
    }

    /// The index of the first non-whitespace byte at or after `from`.
    ///
    /// Source whitespace between tokens is always ASCII.
    fn skip_whitespace(source: &str, from: usize) -> usize {
        let mut cursor = from;
        while cursor < source.len() && source.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        cursor
    }
}
