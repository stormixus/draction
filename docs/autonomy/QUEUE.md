# Autonomous Run Queue (iced-native-port)

Regenerated 2026-12-21 after branch reconciliation (local branch reset to
`origin/iced-native-port`; earlier local-only queue discarded — see LOG.md).

## Tasks

### 1. Draky v2 fixes
**Status**: DONE  
**Reason**: Face/pose/fail changes integrated. Closed eyes use teal lids + curved lash lines (eat/burp happy arc, sleep/blink downward arc). Normal mouth has smile + white teeth. Open mouth crossfades smile with composite maw. File size 188KB (under 300KB limit), all 11 markers render, loops close.

### 2. Ship Draky v2
**Status**: DONE  
**Reason**: Shipped 2026-12-22. Old file preserved as `draky-v1.json` (1.7MB, unused), new file as `draky.json` (188KB). Idle CPU measured at 3.03% avg (target ≤3.3% ✓), RSS 111MB. Tests pass (242 native tests), clippy clean. Tauri build fails with pre-existing dependency bug (not our code).

### 3. Idle CPU ≤ 5%
**Status**: DONE  
**Reason**: Reduced idle tick from 30fps to 11fps. Measured 3.26% average CPU (target ≤5%).

### 4. Memory < 150MB RSS
**Status**: DONE  
**Reason**: Measured 115.4 MB average RSS with live Draky file (1.75MB embedded). Target < 150MB ✓. Previous ~400MB issue already resolved by remote branch work.

### 5. Retry after workflow moved the file
**Status**: DONE  
**Reason**: Engine returns partial artifacts + failed node id on failure; retry resumes from the
failed node using the last known file location; move/copy/rename idempotent (sha256). 4 new tests
(fail after move, fail after rename, retry twice, file deleted → clear error). All gates green.

### 6. Overlay interaction regressions
**Status**: DONE  
**Reason**: The mandatory snap-to-corner crash regression test already exists
(`settling_a_drag_starts_the_corner_snap`, from de1c12e) and passes. Added: four-corner
snap resolution test, clamp-off-monitor (multi-monitor bounds) test, and no-snap persist
test. 242 native tests pass; clippy -D warnings clean.

### 7. WebSocket reconnect
**Status**: DONE  
**Reason**: Remote had no reconnect support. Ported event buffering to EventBus (bounded
VecDeque) + `get_events_since`/`get_all_buffered`, added `?since=<eventId>` to the WS upgrade
with replay on reconnect, and 3 tests (buffering/replay, capacity limit, subscription). 

### 8. Docs
**Status**: DONE  
**Reason**: Updated CHANGELOG.md (Korean + English) — moved "auto retry after move-then-fail"
and "idle CPU ~7%" from the "still not working" list to fixed entries; added retry-resume,
WebSocket reconnect, idle CPU, and memory notes. Parity checklist and draky-lottie.md already
accurate (iced embeds the runtime, no socket; animation docs unaffected).

### 9. If time remains
**Status**: TODO