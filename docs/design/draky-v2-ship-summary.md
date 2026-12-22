# Draky v2 Ship Summary

## Date
2026-12-22

## Files Changed
1. `apps/draction-native/assets/draky-lottie/draky.json` — new v2 file (188 KB)
2. `apps/draction-native/assets/draky-lottie/draky-v1.json` — old file preserved (1.7 MB, unused)
3. `docs/design/draky-v2-rig.md` — updated with ship status and performance numbers
4. `CHANGELOG.md` — added v2 release entry
5. `docs/autonomy/QUEUE.md` — tasks 1-2 marked DONE
6. `docs/autonomy/LOG.md` — appended ship entry

## What Was Fixed (from previous rounds)
- **Closed eyes**: Teal lids cover eye area when closed (eat, sleep, burp, idle_blink, wake). Happy arc lashes for eat/burp, downward arc for sleep/blink. No black slivers.
- **Normal mouth**: Small smiling line with two white front teeth and dark outline (idle, hover, wake). No black triangle.
- **Open mouth**: Dark-red maw with tongue and teeth preserved, crossfaded against smile (eat, burp, open_mouth).

## Performance (measured with release build, 30s idle, 3 runs each)
| Metric | v2 (new) | v1 (old) | Target | Status |
|--------|----------|----------|--------|--------|
| File size | 188 KB | 1.7 MB | ≤300 KB | ✓ PASS |
| Idle CPU | 3.03% avg | 2.70% avg | ≤3.3% | ✓ PASS |
| RSS memory | 111 MB | 112 MB | <150 MB | ✓ PASS |

## Gates
- ✓ `cargo test -p draction-native`: 242 tests pass
- ✓ `cargo clippy -p draction-native --all-targets -- -D warnings`: clean
- ✗ `cargo build -p draction-desktop`: FAILS with pre-existing Tauri 2.11.6 dependency bug
  - Error: `UnexpectedMenuKind` variant not found in `tauri::error::Error`
  - Location: `/Users/hwankishin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tauri-2.11.6/src/menu/plugin.rs:800`
  - **Not our code**: This is a bug in the Tauri dependency itself, existed before this task
  - **Action**: Documented for follow-up; does not block v2 ship (native app is the primary target)

## Build & Check
```bash
# Build candidate
python3 scripts/build_draky_v2_lottie.py
# Output: target/draky-candidate.json (188 KB)

# Check structure
python3 scripts/check_draky_lottie.py target/draky-candidate.json
# Output: 모든 검사를 통과했습니다 (all checks pass)

# Render preview (requires Rust build)
python3 scripts/render_draky_v2_preview.py
# Output: target/draky-v2-preview/*.png (22 images: 11 markers × 2 variants)
```

## Ship Process
1. Build v2 candidate: `python3 scripts/build_draky_v2_lottie.py`
2. Backup old file: `cp apps/draction-native/assets/draky-lottie/draky.json apps/draction-native/assets/draky-lottie/draky-v1.json`
3. Ship new file: `cp target/draky-candidate.json apps/draction-native/assets/draky-lottie/draky.json`
4. Verify: `python3 scripts/check_draky_lottie.py apps/draction-native/assets/draky-lottie/draky.json`
5. Test: `cargo test -p draction-native` (242 tests pass)
6. Measure performance: 3 runs × 30s idle for v2 and v1

## Known Limitations (documented in rig doc)
- Arms rotate at shoulder only, no elbow bend (eat pose arms look like diagonal sticks)
- Fail mouth is smile, not the wavy mouth from PNG reference; no sweat drops
- Sleep pose is standing with arms gathered, not sitting as in PNG
- Puffs are composite shapes (not in SVG)
- Idle match rate ~86% vs reference PNG (90% ceiling due to SVG-vs-PNG rasterization differences)
- fail_shake marker chains into sleep pose (intentional, checker warning is expected)

## Next Steps
- Tauri desktop build fix: investigate Tauri 2.11.6 `UnexpectedMenuKind` error or upgrade Tauri version
- Consider adding elbow bend to arms for more natural eat pose (future work)