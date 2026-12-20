# Autonomous Run Log (iced-native-port)

## 2026-12-21 — session continuation (server restart)

### What happened before this point (verified)
- Earlier today a session created `docs/autonomy/{QUEUE,LOG}.md` + 3 commits on a local
  `iced-native-port` branch cut from `master` (19d924f retry infra, 69cbf41 WS reconnect,
  3c52abf docs). Push was rejected: the remote `origin/iced-native-port` already existed
  with 39 commits of prior work (Draky Lottie runtime, v2 art, native app parity, retry,
  safety, i18n, tray, snapshots...).
- Decision: reset local branch to `origin/iced-native-port` (0517210). The 3 local commits
  are preserved on branch `iced-native-port-local-backup` (not pushed; superseded — remote
  already has retry work in b92c9f8/a477143, its own docs, and the whole native app).
- The task queue's "missing" Draky v2 files were never missing — they live on the remote
  branch, which is now checked out.

### Current state (verified this session)
- Branch `iced-native-port` @ 0517210, clean except untracked `mockup/` (user data, leave).
- `scripts/build_draky_v2_lottie.py` runs: emits `target/draky-candidate.json` (196,617 B ≤ 300 KB).
- `cargo run -p draction-native --example lottie_sheet` with `DRACTION_LOTTIE_JSON=target/draky-candidate.json`
  renders `target/draky-candidate-sheet.png` (1024x1408, 11 rows x 8 cols, cell 128).
- `scripts/check_draky_v2_look.py`: black-ratio/hole checks PASS for all 11 markers, but
  **idle first-frame match 0.798 < 0.93 target → FAIL (1 failure)**.
  Known context from docs/design/draky-v2-rig.md: SVG-vs-PNG rasterization ceiling ~90%,
  and the rig doc's last revision noted idle match ~86% vs 93% target. 0.798 suggests the
  current candidate regressed vs that note (or the sheet/preview comparison shifted).
- Gates on this branch (all measured this session):
  - `cargo build -p draction-native --release`: PASS (2m48s)
  - `cargo test --workspace`: PASS — 29 "ok" result lines, 0 failures (392 tests total incl.
    native 239 + 21 + 17 + 22 + 12 + 7 + 6 + 57 engine + 4 + 2 + 1 app)
  - `cargo clippy -p draction-native --all-targets -- -D warnings`: was FAIL on remote HEAD;
    fixed 3 pre-existing lints (see below) → PASS
  - `cargo build -p draction-desktop`: PASS (2 warnings, pre-existing dead_code)

### Lint fixes (uncommitted at time of writing)
1. `crates/draction-domain/src/workflow.rs`: `impl Default for EdgeType` → `#[derive(Default)]`
   with `#[default]` on `Sequential` (clippy::derivable_impls).
2. `crates/draction-db/src/db.rs`: `#[allow(clippy::too_many_arguments)]` on `insert_rule`
   (8 args; signature is API-stable, allow rather than restructure).
3. `crates/draction-api/src/handlers/watcher.rs`: collapsed nested `if let`/`if matches!`
   into let-chain (clippy::collapsible_if).
4. `crates/draction-engine/src/workflow_engine.rs`: `.zip(exec_results.into_iter())` →
   `.zip(exec_results)` (clippy::useless_conversion).
All four verified: clippy -D warnings clean, workspace tests green, desktop builds.

### Next action (queue order)
- Task 1 (Draky v2): diagnose idle match 0.798. Likely suspects: preview PNG vs sheet
  frame-0 pose mismatch, or the eat/sleep black-sliver + mouth fixes from the task brief
  not yet applied in the v2 builder. Per rig doc the target may need re-baselining, but
  the brief says ≥88% pixel match vs pose PNGs and "no warnings" from the checker —
  investigate before touching thresholds (brief rule: don't weaken gates).
- Then: task 2 (ship candidate to assets/draky-lottie/draky.json + v1 backup + PNG fallback),
  task 3 (idle CPU; rig doc says ~12-13% app-wide currently), 4 (RSS), 5 (retry — remote
  already has auto_retry tests, verify coverage vs brief), 6 (overlay regressions — remote
  has de1c12e snap crash fix; verify a regression test exists), 7 (WS reconnect — check if
  remote has buffering; backup branch commit 69cbf41 is the source if not), 8 (docs), 9.

### Facts learned (so nobody re-searches)
- Sheet render: `DRACTION_LOTTIE_JSON=target/draky-candidate.json cargo run -p draction-native --example lottie_sheet -- target/draky-candidate-sheet.png`
- Checker expects that exact sheet path; preview is `assets/draky-recraft/draky-v2-preview.png`.
- Marker order (11): idle, hover, open_mouth, eat, burp_success, fail_shake, sleep, wake,
  idle_blink, idle_look, idle_tail.
- Remote branch history: 0e91500 Lottie runtime → ... → 0517210 v2 art WIP (latest).
- Native app tests live in `apps/draction-native/src/app_tests.rs` (+ modules) — 239 tests.