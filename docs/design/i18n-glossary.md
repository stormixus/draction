# i18n glossary — draction-native

One Korean term per concept, used consistently across every pane, toast, dialog,
tray item and overlay bubble. English is the source key; Korean is the fixed
translation. When a new string is added, reuse these terms instead of inventing
a new word for the same thing.

| English | Korean | Notes |
|---------|--------|-------|
| run | 실행 | One execution of a workflow against a file. The Runs pane is 실행; status `running` is 실행 중, `completed` 완료, `failed` 실패. |
| rule | 규칙 | A Hazel-style matcher. Never 매칭 규칙으로 바꾸지 않는다 — 매칭은 the *matching* action, 규칙은 the rule itself. |
| workflow | 워크플로 | The n8n-lite action chain. Loanword 워크플로, not 워크플로우. |
| inbox | 받은 파일함 | The managed drop folder. Always the full phrase 받은 파일함, never 함 alone or 인박스. |
| undo | 되돌리기 | Restoring a dropped file. 되돌리기 기록 (history), 마지막 드롭 되돌리기 (tray). |
| scope | 범위 | Allowed write roots. 경로 범위 (Path scopes), 허용된 범위 (Allowed scope). |
| node | 작업 | One operation inside a workflow. **작업**, not 노드 — 노드 reads as jargon. 위험한 작업 (Dangerous nodes), 작업 실패 시 (On node failure). |
| overlay | 오버레이 | The transparent Draky window above the desktop. Loanword 오버레이. |

## Style rules

- Polite `-습니다/ㅂ니다` form for messages and hints; short noun phrases for
  buttons, labels and menu items (닫기, 취소, 새로고침).
- No literal translation. Prefer the natural Korean word order; keep the
  `{count}` / `{subject}` placeholder inside the translated sentence so each
  locale keeps its own grammar.
- Particles (을/를, 이/가, 은/는) attach to the fixed Korean word, never to a
  placeholder, so any file name or node type drops in correctly
  (`파일 {count}개를`, `'{subject}' 작업은`).
- Counts, sizes and dates are formatted per locale in `format.rs` and the
  `{count}` strings; they are never concatenated as a bare number prefix.
