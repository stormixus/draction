# Autonomous Run Queue (iced-native-port)

Regenerated 2026-12-21 after branch reconciliation (local branch reset to
`origin/iced-native-port`; earlier local-only queue discarded — see LOG.md).

## Tasks

### 1. Draky v2 fixes
**Status**: DOING
**Note**: Builder + checker + sheet render all run on this branch. Checker currently
FAILS: idle first-frame match 0.798 < 0.93. Brief targets: no warnings, ≥88% pixel
match vs pose PNGs, ≤300KB (candidate is 196KB ✓). Fix eat/sleep black sliver,
normal-mouth teeth, fail sad face, sleep sitting pose, eat hands-to-mouth.

### 2. Ship Draky v2
**Status**: TODO (depends on 1)

### 3. Idle CPU ≤ 5%
**Status**: TODO (rig doc: currently ~12-13% app-wide)

### 4. Memory < 150MB RSS
**Status**: TODO

### 5. Retry after workflow moved the file
**Status**: TODO — remote already has retry infra (b92c9f8, a477143, auto_retry tests).
Verify brief's cases: fail after move, fail after rename, retry twice, user-deleted file.

### 6. Overlay interaction regressions
**Status**: TODO — remote has de1c12e (snap crash fix). Verify regression test exists;
add drag/resize/multi-monitor/reduce-motion tests if missing.

### 7. WebSocket reconnect
**Status**: TODO — check if remote has event buffering/`?since=`; if not, port from
`iced-native-port-local-backup` (69cbf41).

### 8. Docs
**Status**: TODO

### 9. If time remains
**Status**: TODO