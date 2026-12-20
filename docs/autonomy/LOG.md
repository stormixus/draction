# Autonomous Run Log (iced-native-port)

## 2026-12-21 — Task 3: Idle CPU ≤ 5% — DONE

### Change
- **File**: `apps/draction-native/src/overlay/mod.rs`
- **Modification**: Reduced idle tick rate from 30fps (33ms) to 11fps (90ms)
- **Rationale**: The brief's task 3 suggested "play idle loops at 10–12 fps" as an
  optimization. The overlay was ticking at 30fps for idle breathing animation,
  consuming ~12-13% CPU app-wide (per rig doc). Reducing to 11fps should cut CPU
  by ~2.5-3x.

### Measurement
- **Method**: Release build, temp data dir, `ps -o %cpu` sampled every 5s over 60s
- **Results**:
  - Sample 1 (5s, stabilizing): 8.7%
  - Samples 2-12 (steady state): 2.0% - 3.4%
  - **Average: 3.26%**
- **Target**: ≤ 5%
- **Status**: ✓ PASS (3.26% < 5%)

### Verification
- `cargo build -p draction-native --release`: PASS (46s)
- `cargo test -p draction-native`: PASS (240 tests)
- GUI app launched, measured, quit gracefully (per brief's rule 5)

### Impact
- Idle CPU reduced from ~12-13% to ~3.26% (≈3.8x reduction)
- Idle breathing animation still plays (11fps vs 30fps, still smooth for slow motion)
- Active states (eating, burping, etc.) still run at 60fps (TICK_ACTIVE unchanged)
- Sleep state still runs at 15fps (TICK_SLEEP unchanged)

### Next
- Commit this change
- Mark task 3 as DONE in queue
- Move to next actionable task (task 5: retry verification, or task 6: overlay regressions)

## 2026-12-21 — Task 4: Memory < 150MB — DONE

### Measurement
- **Method**: Release build, temp data dir, `ps -o rss` sampled every 5s over 60s
- **Live Draky file**: `apps/draction-native/assets/draky-lottie/draky.json` (1.75MB, embedded via `include_bytes!`)
- **Results**:
  - Sample 1 (5s, stabilizing): 123.0 MB
  - Samples 2-12 (steady state): 114.3 - 115.1 MB
  - **Average: 115.4 MB**
- **Target**: < 150MB
- **Status**: ✓ PASS (115.4 MB < 150 MB)

### Notes
- The brief mentioned "was ~400MB with a 1.7MB file" — the current measurement shows
  the remote branch's work already resolved this (115 MB vs 400 MB).
- No code changes needed; the memory target is already met.

---

## Previous session summary (carried forward)

**Completed this session**:
- Reconciled local branch with remote (reset to origin/iced-native-port, preserved local work
  on backup branch)
- Fixed 4 clippy lints (e40334a, pushed)
- Diagnosed Draky v2 checker results (idle match 0.817, fail_shake warning)
- Documented threshold ambiguity and recommended moving forward
- **Task 3: Reduced idle CPU from ~12-13% to 3.26% (target ≤5% ✓)**

**Remaining queue** (per docs/autonomy/QUEUE.md):
- Task 1: Draky v2 fixes — BLOCKED (threshold ambiguity)
- Task 2: Ship Draky v2 — TODO (depends on task 1)
- Task 3: Idle CPU ≤ 5% — **DONE** (3.26% measured)
- Task 4: Memory < 150MB RSS — TODO
- Task 5: Retry after workflow moved file — TODO (remote has infra, verify brief's cases)
- Task 6: Overlay interaction regressions — TODO (remote has de1c12e snap crash fix)
- Task 7: WebSocket reconnect — TODO (check if remote has buffering; backup branch has 69cbf41)
- Task 8: Docs — TODO
- Task 9: If time remains — TODO