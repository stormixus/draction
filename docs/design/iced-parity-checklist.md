# iced parity checklist — draction-native vs draction-desktop (React)

This document tracks the UI surface of the Tauri/React desktop app (`apps/draction-desktop/src`) that must be ported to the pure-Rust iced shell (`apps/draction-native`). Every item is a GitHub checkbox; check it off when the iced app matches the React behavior.

Source files referenced:
- `apps/draction-desktop/src/App.tsx` — dashboard shell, sidebar, keyboard shortcuts
- `apps/draction-desktop/src/overlay/App.tsx` — overlay window, Draky states, sprites, phrases
- `apps/draction-desktop/src/components/RunsPanel.tsx` — runs list, filter tabs, run detail dialog
- `apps/draction-desktop/src/components/RulesPanel.tsx` — rules list, enable/disable switches
- `apps/draction-desktop/src/components/settings/panes/*.tsx` — 8 settings panes
- `apps/draction-desktop/src/components/settings/*.tsx` — shared settings widgets (Row, Section, Select, Input, Btn, Chip, NavItem, PaneHeader, DrakySprite)
- `apps/draction-desktop/src/components/ui/*.tsx` — Toast, Dialog, Switch, Tabs
- `apps/draction-desktop/src/lib/*.ts` — i18n, query, motion, settings
- `apps/draction-desktop/src/stores/*.ts` — uiStore, settingsStore
- `apps/draction-desktop/src/styles.css` — design tokens (dark/light hex, radii, motion durations)
- `apps/draction-desktop/src-tauri/src/**` — Tauri commands, menu, window event handling
- `apps/draction-desktop/src-tauri/tauri.conf.json` — window definitions (main + overlay)
- `apps/draction-native/src/main.rs` — current iced shell
- `crates/draction-app-core/src/lib.rs` — DractionRuntime public API
- `crates/draction-domain/src/settings.rs` — Settings struct and defaults

---

## Open decisions

Product decisions that block the remaining parity items. Recorded here so the
audit (step 6-3) does not silently tick them:

- **Pairing has no backend.** The Connections pane's pairing input and
  "Approve incoming" button are UI only: there is no pairing protocol, no
  OpenClaw bridge backend, and nothing ever sets `openclaw_paired`. The pane
  says "Not connected" honestly.
- **The update check only informs.** The About pane's "Check for updates" asks
  GitHub Releases (`src/update_check.rs`) and links to the release page. It
  runs only when the button is pressed, and nothing is downloaded or
  installed: there is no signing identity to verify a download against.
- **No signing/notarization/installer for the native app.** Step 9-3 added an
  unsigned `.app` bundle (`scripts/build_macos_app.sh` → `target/bundle/
  Draction.app`, with an icns and Info.plist), but there is no codesign, no
  notarization and no installer; the bundle only runs after the user right-click
  → Open on first launch. Signing and an installer remain separate work items.

---

## Shell / sidebar

Source: `apps/draction-desktop/src/App.tsx` lines 31–45, 155–244.

- [x] Window title is "Draction" (from `tauri.conf.json` main window `"title": "Draction"`).
- [x] Sidebar width is 196px (`w-[196px]`), background `bg-sidebar`, padding `py-3.5 px-2.5`.
- [x] Brand block at top: 28×28px radial-gradient circle (teal `#2dd4bf` → `#0f766e`), "Draction" label at 13px semibold, version string "v0.1.4 · 9400" at 10.5px mono subtle. — iced port: the version string is the native crate's own version (`v0.1.0 · <port>`), built from `CARGO_PKG_VERSION` and the runtime's real port; the 28px mark is the Draky head on a teal rounded square (iced has no radial gradient).
- [x] Brand block has bottom border (`border-b border-border pb-3.5 pt-1`).
- [x] Dashboard group: two nav items — "Runs" (InboxIcon) and "Rules" (RulesIcon), each rendered via `NavItem`.
- [x] Separator line (`my-2 border-b border-border`) between dashboard group and settings group.
- [x] Settings group: eight nav items in order — General (GeneralIcon), Inbox (InboxIcon), Rules behavior (RulesIcon), Draky (DrakyIcon, `draky: true`), Connections (LinkIcon, badge "OpenClaw"), Safety (ShieldIcon), Advanced (BeakerIcon), About (AboutIcon).
- [x] NavItem layout: icon 18×18px left, label flex-1, optional badge pill right. Active state: `bg-surface-2 text-text`; inactive: `bg-transparent text-text-muted hover:text-text`. Draky icon uses `text-draky` when active, other icons use `text-accent`.
- [x] Badge pill (Connections only): `rounded-full border border-border bg-surface-2 px-[6px] py-[2px] text-[10px] text-text-subtle`.
- [x] API status row at sidebar bottom: 6px dot (green `var(--color-accent)` with glow when connected, red `var(--color-danger)` when disconnected) + text "API connected · 127.0.0.1" or "Disconnected" at 11px subtle.
- [x] Main body area: `flex-1 overflow-auto p-6`.
- [x] Loading state: centered "Initializing…" text when `!baseUrl || !initialized || !settings`.
- [x] Pane switching: `activePane` from `uiStore` selects which panel renders; only one pane visible at a time.

---

## Runs

Source: `apps/draction-desktop/src/components/RunsPanel.tsx`.

- [x] Filter tabs row at top: four pill tabs — "All", "Completed", "Failed", "Running" — each with a count badge. Active tab: `bg-border-strong text-text`; inactive: `text-text-subtle hover:bg-surface-2`.
- [x] "Refresh" button right-aligned in the tabs row: `rounded px-3 py-1.5 text-xs text-text-subtle hover:bg-surface-2`. Calls `queryClient.invalidateQueries({ queryKey: queryKeys.runs })`.
- [x] Error banner: `rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger` — "Failed to load runs: {error}".
- [x] Loading state: `rounded-lg border border-border p-10 text-center text-text-subtle text-sm` — "Loading runs…".
- [x] Empty state: same box — "No runs found." or "No runs found. ({filter})" when a filter is active.
- [x] Run row: full-width button, `rounded-lg border border-border bg-surface px-4 py-3`, hover `border-border-strong bg-surface-2`.
- [x] Run row layout: status dot (8px, colored per status) + rule name (13px medium truncate) + status pill + file name (12px mono subtle truncate) on left; relative time ("5s ago", "3m ago", "2h ago", "1d ago") + "›" chevron on right.
- [x] Status dot colors: completed → `bg-success`, running → `bg-info animate-pulse`, queued → `bg-text-subtle`, failed → `bg-danger`, cancelled → `bg-warning`.
- [x] Status pill styles: completed → `bg-success/10 text-success border border-success/30`, running → `bg-info/10 text-info border border-info/30`, queued → `bg-surface-2 text-text-subtle border border-border`, failed → `bg-danger/10 text-danger border border-danger/30`, cancelled → `bg-warning/10 text-warning border border-warning/30`.
- [x] Data source: `GET /api/v1/runs?limit=50` polled every 5 seconds via `useRuns`. — iced port: the same 50-run list loaded through `DractionRuntime::list_runs_detailed`, kept live by the event bus (a `RUN_*`/`UNDO_DONE` event refreshes it) instead of polling.
- [x] File name derivation: `run.event?.file_name` or basename of `run.event?.path` or "—".
- [x] Clicking a run row opens the Run Detail dialog (sets `selectedRunId` in `uiStore`).

---

## Run detail

Source: `apps/draction-desktop/src/components/RunsPanel.tsx` lines 59–149.

- [x] Dialog overlay: `fixed inset-0 z-50 bg-black/60 backdrop-blur-sm`, fade in/out animation.
- [x] Dialog content: `fixed left-1/2 top-1/2 z-50 w-full max-w-lg -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border-strong bg-surface shadow-[var(--shadow-panel)]`, zoom-in-95 / zoom-out-95 animation.
- [x] Dialog header: title "Run Detail" + status dot + status pill, close button ("×") top-right.
- [x] Four ID cards in a 2×2 grid: "Run ID", "Event ID", "Rule ID", "Workflow ID" — each `rounded-lg bg-surface-2 p-3`, label 12px subtle, value 12px mono break-all.
- [x] Three time cards: "Started" (formatted locale string), "Finished" (only if `finished_at` exists), "Duration" (human-readable: "123ms", "4.5s", "2m 30s").
- [x] File path card (only if `run.event?.path` exists): "File" label + mono path break-all.
- [x] Error section (only if `error_json` exists): `rounded-lg border border-danger/40 bg-danger/10 p-3`, "Error" label danger, pre-wrapped JSON or string.
- [x] Artifacts section (only if `artifacts_json` parses to non-empty array): "Artifacts" label, list of `{ kind, path/url }` items with kind pill and truncated mono path.
- [x] Dialog closes on overlay click, close button, or Escape key (Radix Dialog default behavior).

---

## Rules

Source: `apps/draction-desktop/src/components/RulesPanel.tsx`.

- [x] Error banner: same style as Runs error banner — "Failed to load rules: {error}".
- [x] Loading state: "Loading rules…" centered box.
- [x] Empty state: "No rules configured." centered box.
- [x] Rule row: `flex items-center justify-between rounded-lg border border-border bg-surface px-4 py-3`, hover `border-border-strong`.
- [x] Rule row left side: rule name (14px medium), optional description (12px subtle), rule ID (12px mono subtle truncate).
- [x] Rule row right side: Switch toggle (Radix Switch) for `rule.enabled`. Disabled while toggle mutation is pending for that rule.
- [x] Switch aria-label: "Disable rule {name}" when enabled, "Enable rule {name}" when disabled.
- [x] Data source: `GET /api/v1/rules` polled every 5 seconds via `useRules`. — iced port: loaded through `DractionRuntime::list_rules`, refreshed on the same event-bus events.
- [x] Toggle action: `PATCH /api/v1/rules/{id}/enabled` with body `{ enabled: boolean }`, then invalidate rules query.

---

## Settings pane: General

Source: `apps/draction-desktop/src/components/settings/panes/GeneralPane.tsx`.

Pane header: title "General", subtitle "App-wide preferences."

### Section: Startup

- [x] Row "Launch at login" — Switch — field `launch_at_login` — hint "Draction starts when you sign in to your Mac."
- [x] Row "Show Draky on launch" — Switch — field `show_draky_on_launch` — hint "The desktop overlay appears immediately."
- [x] Row "Run minimized" — Switch — field `run_minimized` — hint "Hide the dashboard window; only the overlay stays visible." — last row (no bottom border).

### Section: Appearance

- [x] Row "Theme" — Select — field `theme` — options: `"system"` → "System (Dark)", `"dark"` → "Dark", `"light"` → "Light" — hint "Soft-Pro light is in preview."
- [x] Row "Accent color" — custom color swatch row — field `accent_color` — hint "Used by buttons, switches and Draky's glow." — five swatches: `#34d399` (Emerald), `#2dd4bf` (Teal), `#a78bfa` (Violet), `#f472b6` (Pink), `#fbbf24` (Amber) — each 22×22px rounded-full, selected has `2px solid #fff` border, others `1px solid var(--color-border-strong)`.
- [x] Row "Reduce motion" — Switch — field `reduce_motion` — hint "Drops Draky's idle bobbing and most transitions." — last row.

### Section: Language & region

- [x] Row "Display language" — Select — field `language` — options from `SUPPORTED_LANGUAGES`: `"ko"` → "한국어", `"en"` → "English".
- [x] Row "Date format" — Select — field `date_format` — options: `"YYYY-MM-DD"` → "2026-05-04", `"MM/DD/YYYY"` → "05/04/2026", `"DD/MM/YYYY"` → "04/05/2026" — last row.

---

## Settings pane: Inbox

Source: `apps/draction-desktop/src/components/settings/panes/InboxPane.tsx`.

Pane header: title "Inbox", subtitle "Where dropped files land before workflows pick them up."

### Section: Inbox folder

- [x] Row "Location" — editable Input (mono, width 260) — field `inbox_location` — hint "Files are organized by date inside this folder." — the iced port (6-2) makes the field real: the ingest root is the expanded location, with a fallback to `<base>/Inbox` and an error toast when it is unusable.
- [x] Row "On drop" — segmented toggle (Move / Copy) — field `delete_source_after_ingest` (true = Move, false = Copy) — React hint: "'Move' takes the original off your desktop. 'Copy' leaves it." The iced port (4-0) makes the hint dynamic: with Move selected it says "The original is deleted after the copy is verified." (ko: "사본이 검증된 후 원본을 삭제합니다."), because the core ingest deletes the source only after the copy's hash matches. — Move pill: `bg-accent text-accent-fg font-semibold` when active; Copy pill: same when active.
- [x] Row "Conflict resolution" — Select — field `conflict_resolution` — options: `"append_timestamp"` → "Append timestamp", `"rename"` → "Rename with counter", `"overwrite"` → "Overwrite", `"skip"` → "Skip" — hint "When a file with the same name already exists."
- [x] Row "Date subfolders" — Switch — field `date_subfolders` — hint "Group ingested files into YYYY-MM-DD folders." — last row.

### Section: Capacity

- [x] Row "Inbox size limit" — Select — field `inbox_size_limit_gb` (Number) — options: `"5"` → "5 GB", `"10"` → "10 GB", `"25"` → "25 GB", `"50"` → "50 GB" — hint "Older files are flagged but not deleted."
- [x] Row "Auto-archive" — Select — field `auto_archive_days` (Number) — options: `"7"` → "7 days", `"30"` → "30 days", `"90"` → "90 days", `"0"` → "Off" — hint "Move processed files into ~/Draction/Archive after…" — last row.

### Section: Undo

- [x] Row "Undo window" — Select — field `undo_window_seconds` (Number) — options: `"10"` → "10 seconds", `"30"` → "30 seconds", `"60"` → "60 seconds", `"120"` → "2 minutes" — hint "Time to 'oops' and restore a dropped file."
- [x] Row "Undo history depth" — Select — field `undo_history_depth` (Number) — options: `"3"` → "3 events", `"5"` → "5 events", `"10"` → "10 events", `"25"` → "25 events" — hint "Number of recent ingests Draky remembers." — last row.

---

## Settings pane: Rules behavior

Source: `apps/draction-desktop/src/components/settings/panes/RulesBehaviorPane.tsx`.

Pane header: title "Rules behavior", subtitle "How Draction picks and runs rules on incoming files."

### Section: Matching

- [x] Row "Match policy" — Select — field `match_policy` — options: `"first_match"` → "First-match wins", `"all_matches"` → "All matches" — hint "v0.1 runs the first matching rule only." — the iced port (6-2) makes the field real (`all_matches` runs every matching rule); the iced hint is "Choose how many matching rules run for each file." (ko "파일마다 몇 개의 매칭 규칙을 실행할지 선택합니다.").
- [x] Row "Concurrency" — Select — field `concurrency` (Number) — options: `"1"` → "Serial (1 worker)", `"2"` → "Parallel (2 workers)", `"4"` → "Parallel (4 workers)" — hint "Files are processed one at a time in v0.1." — the iced port (6-2) makes the field real (the ingest semaphore, clamped 1..=8); the iced hint is "How many files are processed at the same time." (ko "한 번에 몇 개의 파일을 처리할지 정합니다.").
- [x] Row "Unmatched files" — Select — field `unmatched_files_policy` — options: `"keep_inbox"` → "Keep in Inbox", `"flag_only"` → "Flag only", `"archive"` → "Archive" — hint "Files that don't match any rule." — last row.

### Section: Workflow execution

- [x] Row "On node failure" — Select — field `node_failure_policy` — options: `"fail_fast"` → "Fail-fast (default)", `"continue"` → "Continue workflow" — hint "Stop workflow at the first failed node."
- [x] Row "Auto retry" — Switch — field `auto_retry` — hint "Manually retry from the Runs panel." — the iced port (6-2) makes the field real (a failed run is retried once after 2 s); the iced hint is "Retry a failed run once, automatically." (ko "실패한 실행을 자동으로 한 번 다시 시도합니다.").
- [x] Row "Keep partial artifacts" — Switch — field `keep_partial_artifacts` — hint "Files produced before the failure are preserved." — last row.

### Section: Notifications

- [x] Row "Toast on success" — Switch — field `toast_on_success`.
- [x] Row "Toast on failure" — Switch — field `toast_on_failure`.
- [x] Row "Sound" — Select — field `notification_sound` — options: `"off"` → "Off", `"soft"` → "Soft chime", `"draky"` → "Draky chirp" — last row.

---

## Settings pane: Draky

Source: `apps/draction-desktop/src/components/settings/panes/DrakyPane.tsx`.

Pane header: title "Draky" (not translated), subtitle "Your desktop fairy. Tune how she looks, where she lives and how chatty she is."

Hero card: `mb-6 flex gap-[18px] rounded-xl border border-border p-[18px]` with radial-gradient background. Left: 168×168px container with DrakySprite (size 150, paused when `!draky_idle_behaviors || reduce_motion`). Right: "Draky" heading + Chip "Idle · awake" (tone draky) + description paragraph + two buttons.

- [x] Button "Wave hello" — triggers `setPreviewState("wave")` for 900ms then back to idle.
- [x] Button "Reset position" (ghost variant) — calls `updateSettings({ draky_size: "medium", draky_overlay_visible: true, draky_snap_to_corner: true })`.

Iced-only addition (no React counterpart, no chip): an "Animation" section between
Presence and Personality holds an "Animation style" select — "Smooth (Lottie)" /
"Classic (sprites)" — and a "Reload" button that re-reads a Lottie override file
(`<base_dir>/draky.json`, then `<base_dir>/draky.lottie`) from disk. The style is
stored in the native app's own `ui_state.json`, never the shared `settings.json`.
With Smooth active and a valid Lottie loaded, the hero card and the overlay window
render the Lottie through the dotlottie-rs runtime (`src/overlay/lottie/`); on any
load failure they fall back to the sprite engine and log the reason once. The
built-in placeholder (`assets/draky-lottie/draky.json`, generated by
`scripts/build_placeholder_draky.py`) stands in until the designer's file lands;
the designer guide is `docs/design/draky-lottie.md` and the file checker is
`scripts/check_draky_lottie.py`. React's hero uses `lottie-react`; the iced hero
now matches that approach with the sprite engine as the fallback.

### Section: Presence

- [x] Row "Show overlay" — Switch (draky-tinted when checked) — field `draky_overlay_visible` — hint "Hide Draky entirely; ingests still work via menu bar." — also calls `invoke("set_overlay_visible", { visible: v })`.
- [x] Row "Always on top" — Switch (draky-tinted) — field `draky_always_on_top`.
- [x] Row "Snap to corner" — Switch (draky-tinted) — field `draky_snap_to_corner` — hint "Lock Draky to whichever corner you drag her to."
- [x] Row "Size" — custom slider — field `draky_size` — hint "Affects the overlay window only — not the dashboard preview." — three snap points: "S" (small, 33%), medium (66%), "L" (large, 100%) — slider track `h-1 w-[120px] rounded-full bg-surface-2`, thumb 12×12px white circle, filled portion `bg-draky` — last row.

### Section: Personality

- [x] Row "Voice" — Select — field `draky_personality` — options: `"friendly"` → "Friendly (default)", `"professional"` → "Professional", `"silent"` → "Silent" — hint "How chatty Draky's toasts and tooltips are."
- [x] Row "Burp on success" — Switch (draky-tinted) — field `draky_burp_on_success` — hint "The cute exhale animation after eating files."
- [x] Row "Idle behaviors" — Switch (draky-tinted) — field `draky_idle_behaviors` — hint "Yawn, stretch, look at the cursor when bored." — last row.

### Section: File reactions

- [x] Row "Show file-type munch" — Switch (draky-tinted) — field `draky_file_type_munch` — hint "Different chew animation per common type." — last row.

---

## Settings pane: Connections

Source: `apps/draction-desktop/src/components/settings/panes/ConnectionsPane.tsx`.

Pane header: title "Connections", subtitle "Local services that can talk to Draction."

### Section: Local API

- [x] Row "HTTP port" — non-editable Input (mono, width 100) — field `api_port` (read-only display).
- [x] Row "Bind address" — editable Input (mono, width 140) — field `api_bind_address` — hint "Localhost only — never exposed to the network."
- [x] Row "Bearer token" — masked Input (mono, width 200) showing `token[0..6]··········token[-4..]` + "Rotate" button — field from `invoke("get_auth_token")` — hint "Required for OpenClaw and other clients." — Rotate button calls `invoke("rotate_auth_token")`, updates local token state, shows success/error toast — last row.

### Section: OpenClaw bridge

Section description: "The optional AI peer that suggests rules."

- [x] Row "Status" — Chip — field `openclaw_paired` — tone accent when paired ("Connected"), warn when not ("Not connected").
- [x] Row "Auto-suggest rules" — Switch — field `openclaw_auto_suggest_rules` — hint "Draky asks 'always do this?' after each ingest."
- [x] Row "Send file metadata" — Switch — field `openclaw_send_file_metadata` — hint "Filename, size, mime — never file contents." — last row.

### Section: Pairing

- [x] QR placeholder: 96×96px checkerboard pattern (repeating-conic-gradient).
- [x] Heading "Pair OpenClaw" + description "Scan from OpenClaw's \"Add bridge\" screen, or enter the code manually. Pairing approval is required from this device."
- [x] Editable Input (mono, width 140) — field `pairing_code` — + "Approve incoming" button (primary variant) — calls `updateSettings({ openclaw_paired: true, openclaw_device_id: pairing_code || "local-openclaw" })`.

---

## Settings pane: Safety

Source: `apps/draction-desktop/src/components/settings/panes/SafetyPane.tsx`.

Pane header: title "Safety", subtitle "Limits and confirmations that protect you from oopsies."

### Section: Path scopes

Section description: "Workflows can only read or write inside these roots."

- [x] For each entry in `allowed_path_scopes`: Row with mono path label + hint "Allowed scope" + "Remove" button (ghost variant) — removes that entry from the array.
- [x] Add row: editable Input (mono, width 220, default "~/Draction/Work") + "Add" button — appends trimmed non-empty non-duplicate scope to `allowed_path_scopes`.

### Section: Dangerous nodes

Section description (iced port, step 7-2): "Disabled by default. This version
blocks these nodes and cannot run them even when allowed." The React hint
("Each one needs a second confirmation.") described a confirmation that was
never implemented; the iced port says what the gate actually does.

- [x] Row "exec · run shell commands" — Switch — toggles `"exec"` in `allowed_dangerous_nodes` array.
- [x] Row "ssh · remote shell" — Switch — toggles `"ssh"` in `allowed_dangerous_nodes` array.
- [x] Row "delete · permanently remove files" — Switch — toggles `"delete"` in `allowed_dangerous_nodes` array — last row.
- [x] Toggling any dangerous node also sets `dangerous_nodes_enabled` to `true` when the array becomes non-empty, `false` when empty.
- [x] The three Safety fields (`allowed_path_scopes`, `allowed_dangerous_nodes`, `require_confirmation_for`) are enforced by the core (steps 7-1/7-2), so their rows carry no "Not active yet" chip.

### Section: Confirmations

- [x] Row "Confirm rules that touch system folders" — Switch — toggles `"system_folders"` in `require_confirmation_for` array.
- [x] Row "Confirm batch ingests over 100 files" — Switch — toggles `"batch_ingest"` in `require_confirmation_for` array — last row.
- [x] Both switches are enforced (step 7-2): a system-folder run or a >100-file batch raises a confirm-before-run modal in the main window (Cancel / Run; Escape and the backdrop decline; Enter never approves), queued one after another. A declined, timed-out or unavailable confirmation fails the run (`CONFIRMATION_DECLINED` / `CONFIRMATION_UNAVAILABLE`) or refuses the batch, leaving every original file untouched.

---

## Settings pane: Advanced

Source: `apps/draction-desktop/src/components/settings/panes/AdvancedPane.tsx`.

Pane header: title "Advanced", subtitle "For power users — most folks should leave these alone."

### Section: Storage

- [x] Row "Database" — non-editable Input (mono, width 240) — field `db_path` — hint "Events, runs and audit trail." + "Reveal" button — calls `invoke("reveal_path", { path: db_path })`.
- [x] Row "Rules file" — non-editable Input (mono, width 240) — field `rules_path`.
- [x] Row "Workflows file" — non-editable Input (mono, width 240) — field `workflows_path` — last row.

### Section: Logs

- [x] Row "Log level" — Select — field `log_level` — options: `"trace"`, `"debug"`, `"info"`, `"warn"`, `"error"`.
- [x] Row "Persist logs" — Select — field `log_retention_days` (Number) — options: `"7"` → "7 days", `"14"` → "14 days", `"30"` → "30 days", `"90"` → "90 days".
- [x] Row "Open log folder" — "Open" button — calls `invoke("open_path", { path: "~/Draction/logs" })` — last row.

### Section: Reset

- [x] Row "Reset to defaults" — "Reset" button — hint "Restores General, Inbox and Draky panes only." — calls `invoke("reset_settings_section", { section: "general" })` then `"inbox"` then `"draky"`, shows success/error toast, reloads settings.
- [x] Row "Clear database" — "Clear…" button (danger variant) — hint "Removes all events, runs and undo history." — confirms via `window.confirm("Clear all events, runs and undo history?")` then calls `invoke("clear_database")`.
- [x] Row "Erase Draction" — "Erase…" button (danger variant) — hint "Deletes ~/Draction entirely. Cannot be undone." — confirms via `window.confirm("Erase settings, rules, workflows and runtime folders? This cannot be undone.")` then calls `invoke("erase_runtime_data")` — last row.

---

## Settings pane: About

Source: `apps/draction-desktop/src/components/settings/panes/AboutPane.tsx`.

Pane header: title "About" (no subtitle).

Hero card: `mb-4 flex items-center gap-[18px] rounded-xl border border-border bg-surface p-5`. Left: DrakySprite (wave, size 110). Right: "Draction v0.1.4 (build 318)" heading + description + three buttons.

- [ ] Button "Check for updates" (primary) — shows success toast "Draction is up to date" with description "v0.1.4 is the current local build." — deliberate deviation: the button really checks GitHub Releases and reports up to date, a new version, no published release, or the error.
- [x] Button "Release notes" — deviation: opens the GitHub releases page (React shows a "No bundled release notes yet." toast).
- [x] Button "View on GitHub →" (ghost) — deviation: opens the project repository (React opens `https://github.com`).

### Section: System

- [x] Row "Engine" — text "draction-engine 0.1.4" (mono subtle).
- [x] Row "Tauri" — text "2.1.1" (mono subtle). — iced port: the row is "iced" with the iced crate version instead; the native app has no Tauri.
- [x] Row "Database schema" — text "v3 (2026-04-12)" (mono subtle) — last row.

---

## Toasts / dialogs

Source: `apps/draction-desktop/src/components/ui/Toast.tsx`, `apps/draction-desktop/src/components/ui/Dialog.tsx`.

### Toast system

- [x] Toast provider wraps the app; toasts rendered in a fixed viewport at `bottom-3 left-1/2 z-50 max-w-[320px] -translate-x-1/2 flex flex-col gap-2`.
- [x] Three tones: default (`border-border-strong bg-surface text-text`), success (`border-success/40`), error (`border-danger/50`).
- [x] Each toast has: tone-colored dot (8px), title (12px medium), optional description (12px muted), optional action button (accent underline), close button ("×").
- [x] Default duration: 3000ms for default/success, 6000ms for error.
- [x] Animation: slide-in-from-bottom-2 on open, fade-out-80 on close (Radix Toast).
- [x] API: `toast.show({ title, description?, tone?, duration?, action? })`, `toast.success(title, opts?)`, `toast.error(title, opts?)`.

### Dialog system

- [x] Radix Dialog with portal rendering.
- [x] Overlay: `fixed inset-0 z-50 bg-black/60 backdrop-blur-sm`, fade in/out.
- [x] Content: centered card `max-w-lg rounded-xl border border-border-strong bg-surface shadow-[var(--shadow-panel)]`, zoom-in-95 / zoom-out-95 animation.
- [x] Header: title + optional `headerSlot` (e.g. status pill) + close button ("×").
- [x] Optional description below header.
- [x] Body: `p-6 space-y-4`.
- [x] Closes on overlay click, close button, or Escape. — iced: the backdrop swallows the click, the close button and Escape (`keyboard.rs` → `Shortcut::CloseDialog`) all close it.

---

## i18n

Source: `apps/draction-desktop/src/lib/i18n/index.ts`.

- [x] Two supported locales: `"en"` (English, default) and `"ko"` (한국어).
- [x] `SUPPORTED_LANGUAGES` array: `[{ value: "ko", label: "Korean", nativeLabel: "한국어" }, { value: "en", label: "English", nativeLabel: "English" }]`.
- [x] `translate(text, locale)` looks up the English string in the KO dictionary; falls back to the original English string if not found.
- [x] `useI18n()` hook returns a `t` function bound to the current `settings.language`.
- [x] `trOptions(options, t)` translates the `label` field of each option object.
- [x] All user-facing strings in the React app are wrapped in `t("...")` calls. The KO dictionary has ~230 entries covering every pane, every label, every hint, every button, every status message, every toast message.
- [x] The iced port must either replicate this i18n system or ship English-only with a plan for Korean.

---

## Overlay window

Source: `apps/draction-desktop/src/overlay/App.tsx`, `apps/draction-desktop/src-tauri/tauri.conf.json` (overlay window definition).

### Window definition (tauri.conf.json)

- [x] Label: "overlay", title: "" (empty), size: 300×300px, resizable: false, decorations: false, transparent: true, alwaysOnTop: true, skipTaskbar: true, visible: true, url: "/overlay.html", position: x=100, y=100. — iced port: the overlay window matches on size, resizable, decorations, transparency, always-on-top level and the default position (100, 100, persisted after a drag); there is no label/title/URL (it is not a webview). `skipTaskbar` is not set: winit exposes it only on Windows, and macOS has no taskbar — the macOS equivalents (no shadow, visible on every Space) are set in `overlay/platform.rs`.

### Draky states

States: `"idle"`, `"hover"`, `"processing"`, `"burp"`, `"error"`, `"too_big"`, `"sleep"`, `"wave"`.

### Sprite sheet

- [x] Sprite sheet: 8×8 grid, 4096×4096px, each cell 512×512px. File: `/sprites/draky-sheet.png`. — iced port: the same 64 cells are embedded as 64 individual 512×512 PNGs (`overlay/sprite.rs`, built by `scripts/build_native_sprites.py` from the untouched desktop sheet); iced's image widget takes per-frame handles, so there is no single sheet file.
- [x] Background size: `${8 * 100}% ${8 * 100}%` (800% 800%). — iced port: not applicable; each frame is its own image.
- [x] Background position: percentage-based from `[row, col]` frame coordinates: `bgPosX = (col / 7) * 100`, `bgPosY = (row / 7) * 100`. — iced port: not applicable; `sprite::frame(row, col)` indexes the embedded table directly.

### Raw frames per state (before ping-pong expansion)

The iced engine does not replay React's raw frame lists: it runs the step-4
spec's state table (see "Animation and design decisions" below), which picks
different frames per state — e.g. idle is `[0,0]` with `[0,3]`/`[0,4]` blinks,
hover opens `[1,1]..[1,4]` then loops `[1,4..7]`, eating chews the typed row's
cols 0-3 once then loops 4-6. The states and their triggers match; the exact
frame data is the spec's, not React's.

- [x] `idle`: `[[0,0], [0,1], [0,2], [0,3], [0,4], [0,5]]`
- [x] `hover`: `[[1,4], [1,5], [1,6], [1,7]]`
- [x] `processing`: `[[2,4], [2,5], [3,0], [3,1], [3,2], [1,4], [1,5]]`
- [x] `burp`: `[[3,5], [3,6], [7,3], [7,4]]`
- [x] `error`: `[[1,6], [1,7], [7,0]]`
- [x] `sleep`: `[[7,0], [7,1], [7,2]]`
- [x] `too_big`: `[[6,0], [6,1], [6,2], [6,3], [6,4], [6,5]]`
- [x] `wave`: `[[0,6], [1,0], [1,1], [1,2], [1,3]]`

### Ping-pong expansion

React-only mechanism: the iced engine's schedules loop or run forward by
design (e.g. the hover loop cycles `[1,4..7]`, the typed chew loops cols 4-6),
so there is no ping-pong expansion step.

- [x] Frames with 2 or fewer entries are returned as-is.
- [x] Frames with 3+ entries are expanded: `[...frames, ...frames.slice(1, -1).reverse()]`. For example, `idle` with 6 frames becomes 10 frames: `[0,1,2,3,4,5,4,3,2,1]`.

### Per-frame timing (ms)

The iced engine's frame rates follow the spec's state table (e.g. hover
mouth-open 60 ms then loop 110 ms, chew 95 ms, burp 180/260/420/700 ms), not
React's per-state constant.

- [x] `idle`: 120ms
- [x] `hover`: 90ms
- [x] `processing`: 80ms
- [x] `burp`: 200ms
- [x] `error`: 110ms
- [x] `sleep`: 700ms
- [x] `too_big`: 140ms
- [x] `wave`: 130ms

### Phrases (getDrakyPhrase)

- [x] `burp` with 1 file: "Yum! Tucked into Inbox."
- [x] `burp` with N files: "Yum! {N} files sorted."
- [x] `error` with error message: "Oops — couldn't finish. {errorMsg}"
- [x] `error` without message: "Oops — couldn't finish. Open log?"
- [x] `too_big`: "Oof, big one."
- [x] `wave`: "Hi! I'm Draky. Drop something on me." — iced: deliberately not ported; React defines this phrase but never shows it (the wave state has no phrase slot), and porting it would be dead code (recorded in the 4-4 deviations).
- [x] All other states: no phrase (null).

### File-type reactions (getFileReaction)

- [x] Folder (path ends with "/" or "\\"): "A whole bag!"
- [x] No extension: null (no reaction).
- [x] `.pdf`: "Mmm, paperwork."
- [x] `.docx`, `.doc`: "Crunchy."
- [x] `.pptx`, `.ppt`: "So many slides..."
- [x] All other extensions: "What is this?"

### Timers

- [x] Wave on mount: state starts as "wave", transitions to "idle" after 1800ms. — iced: the overlay opens with a wave and the engine's wave time box is 1.6 s (the spec's state table), then idle.
- [x] Sleep timer: checks every 15 seconds; if idle for 5+ minutes and state is "idle", transitions to "sleep"; if idle less than 5 minutes and state is "sleep", transitions back to "idle". — iced: `check_sleep` runs on every animation tick (4 fps asleep, 20 fps idle) with the same 5-minute threshold (`SLEEP_AFTER`); any activity wakes her.
- [x] Burp timeout: after successful ingest, state is "burp" for 3000ms then back to "idle". — iced: the success time box is 1.56 s (0.7 s with the burp off) per the spec's state table; the outcome toast rests 3 s.
- [x] Error timeout: after error state, 4000ms then back to "idle". — iced: the fail time box is 1.5 s per the spec; the error toast rests 4 s.
- [x] Too-big timeout: after too-big state, 2000ms then back to "idle". — iced: the too-big time box is 1.2 s per the spec; the toast rests 4 s.
- [x] WebSocket reconnect: on close, reconnects after 5000ms. — iced: not applicable; the native app embeds the runtime and receives events through the in-process bus, so there is no socket to reconnect.

### File reactions during processing

- [x] File reaction text is set from the first dropped file's path via `getFileReaction`. — iced: `overlay::file_kind` mirrors `getFileReaction` (folder, extension, none without one) and the phrase table matches.
- [x] Shown during "processing" state at `top-8 left-1/2 -translate-x-1/2`, italic 12px accent/80. — iced: the reaction bubble sits at the top centre, 12px accent (not italic, full alpha — iced text has no italic variant wired up).
- [x] Cleared when ingest completes or fails.

### Progress display

- [x] Listens to Tauri event "ingest-progress" with payload `{ file_name, bytes_copied, total_bytes, percent }`. — iced: the core's progress channel carries the percent (only large files report progress); the overlay shows it while eating.
- [x] Shows `Math.round(percent)%` at `bottom-16 left-1/2 -translate-x-1/2`, 12px medium accent. — iced: the rounded percent sits at the top under the reaction bubble (the sprite is bottom-anchored, so React's `bottom-16` would overlap it; recorded in the deviations below).
- [x] Only visible during "processing" state when progress data exists.
- [x] Cleared on drop start and on ingest completion.

### Drag-drop behavior

- [x] Uses Tauri webview `onDragDropEvent` (not HTML5 drag-drop). — iced: `iced::window::Event::FileDropped` from the window event stream, for both windows.
- [x] "over" event: state → "hover".
- [x] "drop" event: state → "processing", clear progress, set file reaction from first path, call `invoke("ingest_files", { paths })`. — iced: the drop starts the eating flow (chew frames from the first file's type, reaction bubble), clears the progress, and batches the paths (80 ms) before calling `DractionRuntime::ingest_paths`.
- [x] "leave" event: if state is "hover" or "idle", stay "idle"; otherwise keep current state.
- [x] On successful ingest: state → "burp", toast with burp phrase, after 3000ms → "idle", clear toast. — iced: the success phase runs the spec's 1.56 s burp sequence; the outcome toast rests 3 s.
- [x] On error: detect "too large" / "size exceeds" / "too_big" / "file size" in error string → state "too_big" + toast "Oof, big one." for 2000ms; otherwise state "error" + toast with error phrase for 4000ms. — iced: `behavior::classify_error` uses the same wording detection; the fail/too-big phases run the spec's 1.5 s / 1.2 s time boxes and the toast rests 4 s.

### Wobble animation (framer-motion)

- [x] Spring transition: stiffness 400, damping 25, duration 0.3s for idle/sleep, 0.5s for other states. — iced: the engine's springs use the spec's constants (stiffness 200, damping 24, fixed 1/120 s substep); the per-state rotate/scale targets below are the engine's spring targets (see "Animation and design decisions").
- [x] `idle`: `{ rotate: 0, scale: 1 }`
- [x] `hover`: `{ rotate: 0, scale: 1.1 }`
- [x] `processing`: `{ rotate: [0, -2, 2, -1, 1, 0], scale: 1 }`
- [x] `burp`: `{ rotate: [0, -3, 3, 0], scale: [1, 1.08, 1.04, 1] }`
- [x] `error`: `{ rotate: [0, -3, 3, -2, 2, 0], scale: [1, 1.05, 1] }`
- [x] `too_big`: `{ rotate: [0, -2, 2, 0], scale: [1, 1.06, 1.03, 1] }`
- [x] `sleep`: `{ rotate: 0, scale: 1 }`
- [x] `wave`: `{ rotate: [0, -4, 4, -3, 3, 0], scale: [1, 1.08, 1.05, 1] }`

### Sprite glow filter

- [x] `processing` or `burp`: `drop-shadow(0 0 8px rgba(45,212,191,0.4))` (teal glow). — done in 4-6: the overlay view draws a soft radial behind the feet (stacked circles accumulating to the same falloff, 0.35 alpha max) tinted with the accent while the engine's `glow` channel runs; eating, success and wave glow.
- [x] `error` or `too_big`: `drop-shadow(0 0 8px rgba(248,113,113,0.35))` (red glow). — done: the same radial tinted with the danger colour; fail and too big glow at full intensity.
- [x] `wave`: `drop-shadow(0 0 8px rgba(45,212,191,0.35))` (teal glow). — done: the same radial at the wave's 0.5 glow.
- [x] All other states: `none`. — done: the glow layer is skipped when the channel is under 0.01.
- [x] Transition: `filter 0.4s ease`. — approximated: the glow follows the engine's spring-smoothed `glow` channel instead of a CSS transition.

### Processing spinner

- [x] During "processing" state: 240×240px spinning ring at center, `border-4 border-transparent border-t-accent`, opacity 0.6. — iced: while eating, a thin circular progress ring (faint full-circle track plus an accent arc sweeping the percent, 3 px stroke) around the sprite, with the percent under the reaction bubble; no spinning ring.

### Sleep indicator

- [x] During "sleep" state: "zZ" text at `right-6 top-6`, 20px bold accent/40, fade-in with 0.5s delay. — done in 4-6 with the task's motion instead of React's: a white "z Z" above the head that rises 18 px and fades over 2.4 s, repeating.

### Toast in overlay

- [x] Toast at `bottom-2 left-1/2 max-w-[280px] -translate-x-1/2 rounded-lg px-3 py-2 text-center text-xs font-medium text-white shadow-[var(--shadow-float)]`.
- [x] Background: `bg-danger/90` for error/too_big, `bg-success/90` for success states.
- [x] Error/too-big toasts include an "Open Draction" button that calls `openMainWindow()` (shows and focuses the main window).

### Window dragging

- [x] Left-click on the sprite starts window dragging via `getCurrentWindow().startDragging()`.
- [x] Cursor: "grab" normally, "grabbing" on tap. — iced: the sprite's mouse area reports `Interaction::Grab`, and `Grabbing` while a drag is in progress (iced 0.14 maps both to the winit cursor icons).

### WebSocket connection

The iced app has no WebSocket: it embeds `DractionRuntime` and receives the
same events through the in-process `EventBus` (mirrored to WebSocket clients
only for external consumers). The items below describe what the overlay does
with those events.

- [x] Connects to `ws://localhost:{port}/ws?token={token}` on mount. — iced: no connection; the bus subscription delivers events in-process.
- [x] Listens for events: `EVENT_INGESTED`, `RUN_STARTED` (stay processing), `RUN_FINISHED` (→ burp for 3000ms), `RUN_FAILED` (→ error for 4000ms). — iced: `RUN_FAILED` vetoes a success and shows the fail toast; a watched-folder `EVENT_INGESTED` gives a short eat+burp when idle. `RUN_STARTED`/`RUN_FINISHED` do not drive the overlay's animator — the drop flow owns it — and the lists refresh on them.
- [x] Marks activity on every message received (resets sleep timer). — iced: every bus event marks the overlay's activity (and wakes her from sleep) while its window is open.
- [x] Reconnects 5 seconds after close. — iced: not applicable (no socket).

---

## Keyboard shortcuts

Source: `apps/draction-desktop/src/App.tsx` lines 136–153.

- [x] `Cmd/Ctrl + ,` — opens General settings pane (sets `activePane` to "general").
- [x] `Cmd/Ctrl + Shift + D` (or `d`) — toggles overlay visibility: flips `overlayVisible` in uiStore, updates `draky_overlay_visible` setting, calls `invoke("set_overlay_visible", { visible: next })`.

The iced shell adds these beyond the React table (step 9-4); React has no
equivalent, so they are iced-only, not parity items:

- [x] `Cmd/Ctrl + W` — closes (hides) the main window, the same as the close button.
- [x] `Cmd/Ctrl + Q` — quits, draining the active runs first (the tray's Quit).
- [x] `Cmd/Ctrl + R` — refreshes the runs and rules lists.
- [x] `Cmd/Ctrl + 1…9` — selects the pane at that sidebar position (Runs … Advanced; About, the tenth pane, has no digit).
- [x] `Escape` — closes the open dialog (run detail, confirm, confirm-before-run).
- [x] `Tab` / `Shift + Tab` — moves focus between the focusable widgets. iced 0.14 only makes text inputs focusable, so this cycles the text fields; see Accessibility below.
- [x] Enter is deliberately **not** a shortcut: the destructive confirm buttons are unreachable by keyboard (iced 0.14 buttons are not focusable), so Enter can never trigger them. Escape closes the dialog instead.

---

## Accessibility

What iced 0.14 offers and cannot offer, recorded so the gaps are not mistaken
for parity misses (step 9-4):

- [x] **No ARIA / screen-reader layer.** iced renders to a canvas; there are no
  semantic roles, labels or descriptions to expose. A widget cannot carry an
  accessible name the way the React app's `aria-label` does.
- [x] **Tooltips are the only labelling tool for icon-only buttons.** The dialog
  and toast close buttons ("×") and the accent swatches carry hover tooltips
  (`widgets::tooltip_label`) naming what they do. This is a visual hint, not a
  screen-reader label.
- [x] **Keyboard focus is limited to text inputs.** Only `text_input` and
  `text_editor` implement `Focusable` in iced 0.14; buttons, switches, pick
  lists and the sidebar nav items are not focusable. `Tab`/`Shift + Tab` are
  wired to `operation::focus_next`/`focus_previous`, so they cycle the text
  fields and nothing else.
- [x] **Consequence for destructive actions:** because buttons are not
  focusable, no key press (Enter included) can reach the confirm dialog's
  destructive button; Escape closes the dialog. This is a safety property, not
  a gap.
- [ ] **Not offered by iced 0.14:** focus rings on non-text widgets, a visible
  focus order beyond text inputs, high-contrast/forced-colors adaptation, and
  reduced-motion honoured by the toolkit itself (the app reads
  `reduce_motion` for its own animations, but iced does not expose a system
  reduced-motion signal to widgets).

---

## App menu

Source: `apps/draction-desktop/src-tauri/src/lib.rs` lines 24–117.

macOS menu bar (built in `build_app_menu`):

- [x] "Draction" submenu: About (with metadata: name "Draction", version, copyright, authors), separator, "Settings..." (CmdOrCtrl+,), separator, Services, separator, Hide, Hide Others, separator, Quit.
- [x] "File" submenu: Close Window.
- [x] "Edit" submenu: Undo, Redo, separator, Cut, Copy, Paste, Select All.
- [x] "View" submenu: Fullscreen.
- [x] "Window" submenu: Minimize, Maximize, separator, Close Window.
- [x] "Help" submenu: empty.

Menu behavior:

- [x] "Settings..." menu item (id `draction-settings`) calls `open_settings_window(app)`: shows and focuses the main window, emits "open-settings" event, evaluates `window.__dractionOpenSettings?.()`.
- [x] The "open-settings" event listener in `App.tsx` sets `activePane` to "general" and focuses the window.
- [x] Non-macOS: default menu (no custom menu bar).

---

## Window behavior (close hides)

Source: `apps/draction-desktop/src-tauri/src/lib.rs` lines 142–151.

- [x] Main window (`label == "main"`) intercepts `CloseRequested` event.
- [x] Calls `api.prevent_close()` then `window.hide()` — closing the window hides it instead of destroying it.
- [x] The overlay window is not affected by this handler.

The iced port (step 5-3) reaches the same behaviour differently: the main window is opened with
`exit_on_close_request: false`, so the close button arrives as `Message::MainCloseRequested` and the
window is ordered out (`orderOut:`) on macOS — winit has no hide API elsewhere, so there the window is
closed and the daemon stays alive with the overlay and the tray. The tray menu, a tray-icon click, the
Dock icon, the overlay's double click and a second instance's show request all bring it back, and Quit
drains the active runs through `draction_lifecycle::shutdown` (capped at 5 s) before exiting.
`run_minimized` starts the app with only the overlay and the tray.

---

## Tray

No tray icon is implemented in the current Tauri app. The `tauri.conf.json` does not define a tray, and `lib.rs` does not register one. The step-5 spec adds a tray to the iced app, so this is a spec-driven addition rather than a parity gap with React.

- [x] The iced app implements a tray (step 5-2): a template Draky silhouette icon, a menu (Open Draction / Show-Hide Draky / Undo last drop / Settings... / Quit) and the macOS app menu. A left click on the icon or the Dock icon brings the main window back, and Quit drains the active runs before exiting (step 5-3). The React app has no tray.

---

## Launch at login

Source: `apps/draction-desktop/src/components/settings/panes/GeneralPane.tsx` (Switch for `launch_at_login`), `crates/draction-domain/src/settings.rs` (field definition).

- [x] The setting `launch_at_login` exists in the Settings struct (default: `false`).
- [x] The React UI provides a toggle in General → Startup.
- [x] No backend implementation exists in `crates/` — the field is stored in `settings.json` but no code reads it to register a login item. The iced port implements it via the platform's login-item API: `apps/draction-native/src/platform/login_item.rs` writes or removes the macOS LaunchAgent plist (label `com.draction.native`, `RunAtLoad`) when the switch is flipped, reverting the switch and showing an error on failure (step 5-3).

---

## Single instance

Source: `crates/draction-app-core/src/lib.rs` lines 100–102, `crates/draction-lifecycle/src/lock.rs`.

- [x] `DractionRuntime::bootstrap()` acquires a lock file at `{base_dir}/.lock` via `draction_lifecycle::lock::acquire_lock()`.
- [x] If the lock is already held, bootstrap fails with an error.
- [x] Running both the Tauri app and the iced app simultaneously will fail on the second one.
- [x] The iced app inherits this behavior through `DractionRuntime::bootstrap()`.

---

## Design tokens

Source: `apps/draction-desktop/src/styles.css`.

### Dark theme (default, `:root`)

| Token | Hex |
|-------|-----|
| `--ui-bg` | `#09090b` |
| `--ui-surface` | `#18181b` |
| `--ui-surface-2` | `#27272a` |
| `--ui-border` | `#27272a` |
| `--ui-border-strong` | `#3f3f46` |
| `--ui-text` | `#f4f4f5` |
| `--ui-text-muted` | `#a1a1aa` |
| `--ui-text-subtle` | `#71717a` |
| `--ui-accent` | `#34d399` |
| `--ui-accent-fg` | `#042f2e` |
| `--ui-success` | `#34d399` |
| `--ui-warning` | `#fbbf24` |
| `--ui-danger` | `#f87171` |
| `--ui-info` | `#60a5fa` |
| `--ui-focus` | `#34d399` |
| `--ui-sidebar` | `#101013` |
| `--ui-draky` | `#2dd4bf` |

### Light theme (`[data-theme="light"]`)

| Token | Hex |
|-------|-----|
| `--ui-bg` | `#fdfcfb` |
| `--ui-surface` | `#ffffff` |
| `--ui-surface-2` | `#f5f5f4` |
| `--ui-border` | `#e7e5e4` |
| `--ui-border-strong` | `#d6d3d1` |
| `--ui-text` | `#1c1917` |
| `--ui-text-muted` | `#57534e` |
| `--ui-text-subtle` | `#78716c` |
| `--ui-accent` | `#a78bfa` |
| `--ui-accent-fg` | `#ffffff` |
| `--ui-success` | `#34d399` |
| `--ui-warning` | `#f59e0b` |
| `--ui-danger` | `#fb7185` |
| `--ui-info` | `#60a5fa` |
| `--ui-focus` | `#a78bfa` |
| `--ui-sidebar` | `#f5f5f4` |
| `--ui-draky` | `#14b8a6` |

### Radii

- [x] `--radius-xs`: 4px
- [x] `--radius-sm`: 6px
- [x] `--radius-md`: 8px
- [x] `--radius-lg`: 12px
- [x] `--radius-xl`: 16px

### Shadows

- [x] `--shadow-panel`: `0 1px 2px rgb(0 0 0 / .14), 0 16px 40px rgb(0 0 0 / .22)`
- [x] `--shadow-float`: `0 10px 30px rgb(0 0 0 / .28)`

### Motion durations

- [x] `--motion-fast`: 120ms
- [x] `--motion-base`: 180ms
- [x] `--motion-slow`: 260ms

### Motion easing

- [x] `--ease-standard`: `cubic-bezier(.2, 0, 0, 1)`
- [x] `--ease-emphasized`: `cubic-bezier(.2, 0, 0, 1)`

### Motion presets (from `src/lib/motion.ts`)

- [x] `fast`: duration 0.12s, ease `[0.2, 0, 0, 1]`
- [x] `base`: duration 0.18s, ease `[0.2, 0, 0, 1]`
- [x] `slow`: duration 0.26s, ease `[0.2, 0, 0, 1]`
- [x] `spring`: type spring, stiffness 400, damping 25
- [x] `reduced`: duration 0 (used when `prefers-reduced-motion: reduce`)

### Focus ring

- [x] `*:focus-visible`: `outline: 2px solid var(--color-focus)`, `outline-offset: 2px`, `border-radius: var(--radius-sm)`.

### Reduced motion

- [x] `@media (prefers-reduced-motion: reduce)`: all animations and transitions collapse to 1ms, iteration count 1, scroll-behavior auto.

---

## Existing React controls that have no backend effect

The following settings fields exist in the React UI and are persisted to `settings.json`. Most are stored but inert — no code in `crates/` reads them to change runtime behavior. A few are read by the core ingest (listed below).

The iced port (step 3-7, corrected in 4-0 and 4-4) splits this list in three. Fields the iced shell, the core ingest or the Draky overlay acts on carry no chip. Fields that remain inert carry a muted "Not active yet" chip ("아직 적용 안 됨") next to the row label, driven by the single const list `INERT_FIELDS` in `apps/draction-native/src/views/settings/mod.rs`.

### Acted on by the iced app (no chip)

The iced shell reads these directly (step 3-6), even though `crates/` still does not:

- [x] `theme` — the shell resolves system/dark/light and repaints.
- [x] `accent_color` — the shell rebuilds its design tokens on change.
- [x] `language` — the shell switches its i18n table.
- [x] `date_format` — the shell formats run timestamps with it.
- [x] `undo_window_seconds` — `DractionRuntime::apply_undo_limits` pushes it to the undo stack at load and on every change (`crates/draction-inbox/src/undo.rs` still hardcodes the defaults 10s / 5 entries).
- [x] `undo_history_depth` — same.
- [x] `log_level` — the shell reloads its tracing filter (validated in the API handler; `RUST_LOG` remains the initial filter).
- [x] `launch_at_login` — flipping the switch writes or removes the macOS LaunchAgent plist (`apps/draction-native/src/platform/login_item.rs`, step 5-3); a failure reverts the switch and shows an error.
- [x] `run_minimized` — the main window opens at `SettingsLoaded` only when this is false, and toggling it hides or shows the window (step 5-3).

### Acted on by the core ingest (no chip)

`DractionRuntime::ingest_paths` in `crates/draction-app-core/src/lib.rs` reads these, so the iced app shows them without a chip. They were listed as inert until 4-0 corrected the list; step 6-2 added the last four:

- [x] `delete_source_after_ingest` — when true, the source is removed only after the inbox copy's sha256 matches the source's (a verified move).
- [x] `conflict_resolution` — `Conflict::parse` picks the destination naming (append timestamp / rename / overwrite / skip).
- [x] `date_subfolders` — the ingest appends a `YYYY-MM-DD` subfolder when true (`crates/draction-app-core/src/ingest.rs::inbox_dir`).
- [x] `inbox_location` (6-2) — the ingest root replaces the hardcoded `<base>/Inbox`: expanded with `expand_path`, must be absolute after expansion, created when missing. An invalid or unwritable location falls back to `<base>/Inbox` and emits an `INBOX_LOCATION_FALLBACK` error event the iced UI shows as a toast.
- [x] `match_policy` (6-2) — `first_match` runs the first matching rule as before; `all_matches` runs every matching enabled rule in order, one run row each, and after a rule moved the file the next rule works on the new path (`crates/draction-app-core/src/ingest.rs::run_matched_rules`).
- [x] `concurrency` (6-2) — sizes the ingest semaphore, clamped to 1..=8, instead of the hardcoded 4. The default 1 is serial; this is the one default whose behaviour changed.
- [x] `auto_retry` (6-2) — a failed run is retried once after 2 s; the retry is never retried again.

### Acted on by the Draky overlay (no chip)

The overlay window (step 4-3) and its drop behavior (step 4-4) read these, so they carry no chip:

- [x] `show_draky_on_launch` — `SettingsLoaded` opens the overlay at start when it and `draky_overlay_visible` are both true.
- [x] `draky_overlay_visible` — the setting toggle (and `Cmd/Ctrl+Shift+D`) opens or closes the overlay window.
- [x] `draky_always_on_top` — the overlay window's `Level::AlwaysOnTop`.
- [x] `draky_snap_to_corner` — after a drag, the overlay glides to the nearest screen corner.
- [x] `draky_size` — scales the overlay window and sprite (0.7 / 1.0 / 1.35).
- [x] `draky_personality` — picks the phrase voice: friendly (the React copy), professional (neutral) or silent (none), in en and ko.
- [x] `draky_burp_on_success` — the success burp, or a single happy hop.
- [x] `draky_idle_behaviors` — the periodic idle acts while idle.
- [x] `draky_file_type_munch` — the chew frames follow the first dropped file's type.
- [x] `toast_on_success`, `toast_on_failure` — gate the overlay outcome toast and the main-window ingest toast.
- [x] `reduce_motion` — the overlay and the settings previews show a static key frame and stop ticking.

### Stored but inert in the iced app ("Not active yet" chip)

Every row editing one of these carries the chip; `INERT_FIELDS` is the single source of truth:

- [x] `inbox_size_limit_gb` — validated in the API handler; no runtime enforcement.
- [x] `auto_archive_days` — no code reads it.
- [x] `unmatched_files_policy`, `node_failure_policy`, `keep_partial_artifacts` — no engine code reads them.
- [x] `notification_sound` — the shell plays no sound.
- [x] `api_bind_address` — the API server binds hardcoded in `draction-api`.
- [x] `openclaw_auto_suggest_rules`, `openclaw_send_file_metadata` — no code reads them.
- [x] `log_retention_days` — logs are not persisted per the setting.

The three Safety fields left this list in steps 7-1/7-2: `allowed_path_scopes`
is enforced by the scope gate, `allowed_dangerous_nodes` by the dangerous-node
gate, and `require_confirmation_for` by the confirm-before-run queue, so their
rows no longer carry the chip.

### No chip, by design

- [x] `openclaw_paired`, `openclaw_device_id` — status data, not a control; the status chip already says "Not connected".
- [x] `pairing_code` — the pairing input has no row label; the disabled "Approve incoming" button and the "Pairing is not available yet" hint already tell the truth.
- [x] `db_path`, `rules_path`, `workflows_path`, `api_port` — read-only displays of the real runtime paths and port (the values are hardcoded in `crates/draction-app-core/src/lib.rs`; the UI shows what the runtime actually uses), not editable settings.
- [x] `max_file_size_mb` — **this one IS read**: `crates/draction-app-core/src/lib.rs` reads `settings.max_file_size_mb` to enforce the file size limit during ingest; the iced UI has no control for it.

---

## Features requested that React does not have

These features are mentioned in the task or spec but are not implemented in the current React app. The iced port should decide whether to implement them or defer.

- [x] **Retry failed run** — The Runs panel has no retry button. The `auto_retry` setting exists but is inert. No `retry_run` API endpoint or Tauri command exists. The `draction-app-core` crate has no retry method. To implement: add a `retry_run(run_id)` method to `DractionRuntime` that re-executes the workflow for a failed run, add a retry button to the Run Detail dialog, and add the backend method.

- [x] **Undo button** — The Tauri app has an `undo_last_ingest` command (`apps/draction-desktop/src-tauri/src/commands/undo.rs`) that pops the undo stack and reverses the move/copy. However, the React dashboard UI does not expose an undo button anywhere. The undo stack exists in `DractionRuntime` (`runtime.undo_stack`), and the `undo_window_seconds` and `undo_history_depth` settings are stored but the undo stack hardcodes its own limits (10s TTL, 5 entries). To implement in iced: add an "Undo" button to the Runs panel or a toast action, calling a new `DractionRuntime::undo_ingest(event_id)` method (small additive method in `crates/draction-app-core`).

- [x] **Live updates** — The React app polls `GET /api/v1/runs` and `GET /api/v1/rules` every 5 seconds via react-query `refetchInterval`. The iced app currently has no polling or event subscription for runs/rules updates. The `DractionRuntime` has an `event_bus` (`Arc<EventBus>`) that broadcasts events via `tokio::sync::broadcast`. To implement live updates in iced: subscribe to the event bus, listen for `RUN_STARTED`, `RUN_FINISHED`, `RUN_FAILED`, `EVENT_INGESTED` events, and refresh the runs/rules lists on each event. This requires a new subscription in the iced `Subscription` function and a channel to receive broadcast events.

---

## Animation and design decisions

The iced port reproduces the React overlay's motion with a pure-Rust spring engine
(`apps/draction-native/src/overlay/anim/`) instead of React's CSS keyframes: every
channel (`sy`, `rot`, `dx`, `dy`, `glow`) is a damped spring integrated with a fixed
1/120 s substep, so a state change continues from the current pose and velocity and
never jumps. Frame switches are instant: the 4-6 review found the 60 ms crossfade
stacked two half-transparent frames and let the background show through the body
(the overlay screenshot came out washed out), so the springs carry the smoothness
alone. `sx` follows from `sy` by volume preservation (`sx = 1/sqrt(sy)`); the view
plants the feet (bottom anchor), so the squash/stretch pivot stays on the ground.
The settings previews and the overlay window share one sprite component
(`widgets/draction_sprite.rs`), and the snapshot contact sheet (`overlay-poses.png`)
and the per-state GIFs (`overlay-anim-<state>.gif`) render the same code.

### State table

| State | Trigger | Frames (row, col) | Spring targets | Time box |
|---|---|---|---|---|
| idle | default | [0,0]; blink [0,3]/[0,4] (70 ms each) every 2.5-6 s, 15% double; idle act every 12-25 s (look [0,5..7], or stretch) | breathing sy 1 ± 0.018 (3.2 s period), dy bob 2 px quarter-phase lag | none |
| hover | a file over the window | mouth opens [1,1]→[1,4] at 60 ms, then loops [1,4..7] at 110 ms | 90 ms crouch sy 0.92, then sy 1.07; lean rot 3° | none |
| eating | a drop | typed chew (folder [2,x], pdf [3,x], doc [4,x], ppt [5,x]: cols 0-3 once, then loop 4-6) or generic [2,4..6] at 95 ms | gulp sy 0.86 (100 ms), then chew pulse sy 1 ± 0.035 | ≥ 900 ms visible |
| success | ingest success | burp [7,3] 180 ms, [7,4] 260 ms, [7,5] 420 ms (kickback dx -5 px, rot -4°), [7,6] 700 ms with two decaying hops; burp off: [7,6] + one hop | sy 1.08 on the puff; hops dy -14/-5 px with a landing squash | 1.56 s (0.7 s burp off) |
| fail | ingest failure | [0,0] only | shake dx 9·e^(-5t)·sin(2π·7t), droop sy 0.95 after 300 ms | 1.5 s |
| too_big | file over the size limit | [6,0..3] at 150 ms, strain hold, then [6,4..6] at 100 ms | strain tremble dx ±2 px at 12 Hz inside 0.6-0.9 s | 1.2 s |
| sleep | 5 min without activity | [0,4] | breathing sy 1 ± 0.03 (5.5 s period) | none |
| wave | launch / overlay open | [0,5..7] cycling at 140 ms | sway rot ±5° (0.8 s period) | 1.6 s |

`reduce_motion` replaces all of it with one static key frame per state
(`anim::static_pose`): no springs, no bob, no shake, no tick.

### Spring constants

- `STIFFNESS = 200`, `DAMPING = 24` (`anim/spring.rs`). Critical damping would be
  2·√200 ≈ 28.3; 24 sits just below it so hops overshoot slightly, and the natural
  frequency (~2.2 Hz) stays far above the idle breathing rate (0.31 Hz), so the
  spring tracks the breathing sine almost exactly.
- Fixed substep 1/120 s with the tick `dt` clamped to 50 ms: deterministic and
  stable at k = 200 (semi-implicit Euler), and a long stall degrades into slow
  motion instead of a jump.
- Eating minimum 900 ms; toast entrance 180 ms. The animation tick runs at 60 fps
  in the active states (hover, eating, success, fail, too big, wave, a drag snap),
  20 fps for idle breathing and 4 fps in sleep; no tick under `reduce_motion` or
  with the overlay hidden. The tick subscription is keyed by the interval, so a
  state change restarts the stream at the new rate.
- Glow targets: eating, success and wave 0.5; fail and too big 1.0; the view caps
  the radial at 0.35 alpha and tints it by state (accent / danger).

### Reasons

- Springs instead of keyframes: the spec requires a state change to "always
  continue from the current pose and velocity and never jump"; a keyframe timeline
  cannot do that across arbitrary interruption times.
- One engine with no iced types: it is unit-tested without a window (pose
  continuity across every state pair, volume preservation, blink bounds), and the
  same engine drives the settings previews, the overlay window and the contact
  sheet.
- Bottom-anchored view: the engine scales about the centre; the view plants the
  bottom edge so the feet stay on the ground during squash and stretch.
- Instant frame switches: the 60 ms crossfade stacked two half-transparent frames
  during every switch, and on the transparent overlay window the background
  showed through the body (the 4-6 review measured the body at ~75% alpha
  mid-switch). The springs already carry the smoothness, so the blend is gone.
- Glow as a radial behind the feet: iced 0.14 has no radial gradient fill and no
  CSS drop-shadow, so the falloff is built from twelve stacked circles whose
  alphas accumulate to `0.35 * glow * (1 - (r/R)^2)`.
- Sleep "z Z": a small white "z Z" above the head that rises 18 px and fades over
  2.4 s, repeating, matching React's floating letters.
- Tick rate as the CPU lever: iced rebuilds every window's view and requests a
  redraw on every message batch, so the overlay tick rate is the only handle on
  idle CPU; 60 fps where motion is fast, 20 fps for breathing, 4 fps asleep.

### Deviations from React / the spec (recorded)

- Idle CPU is above the ~5% target: 6.25% of one core (release) over 20 s with
  the overlay idle at its 20 fps breathing tick (`ps`, temp `DRACTION_BASE_DIR`);
  0.45% with the overlay hidden and ~3.65% with only the overlay window open.
  Cause: iced 0.14 rebuilds every window's view and requests a redraw on every
  message batch (iced_winit lib.rs), so each overlay tick also re-renders the
  main shell; a tick costs ~3.1 ms (overlay ~1.8, main ~1.3). The tick rates are
  implemented as specified (60 fps active, 20 fps idle, 4 fps sleep); reaching
  5% at 20 fps would need ~16 fps or a smaller main window, so the rate stays
  and the number is recorded here.
- The sleep "z Z" float and the `glow` channel are rendered (4-6): the glow is a
  soft radial behind the feet (stacked circles, 0.35 alpha max, accent or danger
  by state) following the engine's `glow` channel, and the "z Z" rises 18 px and
  fades over 2.4 s, repeating.
- The clamp and corner snap assume the monitor origin is (0, 0), because
  `window::monitor_size` returns only the size.
- Double click: the first press starts a harmless modal window drag (no movement);
  the second press within 300 ms focuses the main window.
- The settings previews drive only idle and wave; the overlay window drives all
  eight states. The About preview shows a one-shot wave then idle breathing
  (React loops the wave), and its sprite is 96 px inside the 110 px frame box.
- The overlay toast rests at the window's bottom edge and overlaps the sprite's
  lower area (React sits it below a centred sprite); the eating percent sits at
  the top under the reaction bubble (React: bottom-16).
- The overlay cannot tell a watched-folder `EVENT_INGESTED` from a main-window
  drop, so when idle it reacts to both with the short eat+burp.
- The sprite base is 240 px inside the 300 px window (React uses a 220×240 box).
- Snapshot mode: iced loads image handles asynchronously (a worker thread decodes
  and uploads them), and a window only draws the frames that are in the cache at
  draw time. The contact-sheet window therefore gets a 2.5 s settle and a redraw
  tick; without them most frames would still be uploading when the screenshot is
  taken.
- A second animation backend exists alongside the sprite engine: the Draky Lottie
  (step 8-2/8-3/8-4). The runtime is LottieFiles' dotlottie-rs 0.1.62 (ThorVG CPU
  renderer, straight-alpha software buffer), pinned in `Cargo.toml`; the
  `DrakyPlayer` trait keeps it exchangeable. It is driven by the eight markers
  (`idle`, `hover`, `open_mouth`, `eat`, `burp_success`, `fail_shake`, `sleep`,
  `wake`) through a clip state machine (`overlay/lottie/anim.rs`) with a 150 ms
  crossfade, and it backs the "Smooth (Lottie)" animation style. The built-in
  placeholder asset is generated by `scripts/build_placeholder_draky.py`; the
  designer guide (`docs/design/draky-lottie.md`) and the file checker
  (`scripts/check_draky_lottie.py`) record the runtime's tested supported and
  unsupported features (gradients and expressions do not render; mattes need the
  source layer first; masks are layer-space).