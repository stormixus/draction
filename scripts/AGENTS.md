<!-- Parent: ../AGENTS.md -->
<!-- Generated: 2026-05-02 | Updated: 2026-12-18 -->

# scripts

## Purpose
Author tools for the Draky character assets and the macOS bundle. Not part of any runtime; run manually when regenerating assets or building the `.app`.

## Key Files
| File | Description |
|------|-------------|
| `build_macos_app.sh` | Builds the release binary and assembles the unsigned `Draction.app` at `target/bundle/` (plain shell + `sips`/`iconutil`/`plutil`; see `docs/build-macos-app.md`) |
| `check_draky_lottie.py` | Validates a Draky Lottie file (markers, size, fps, unsupported features, loop closure); stdlib only, Korean output |
| `build_placeholder_draky.py` | Generates the built-in placeholder `apps/draction-native/assets/draky-lottie/draky.json`; stdlib only |
| `build_native_sprites.py` | Cuts the 64 native Draky frames from the desktop sprite sheet into `apps/draction-native/assets/draky/` |
| `build_tray_icon.py` | Builds the monochrome tray-icon silhouette from a sprite frame (numpy) |
| `analyze.py` | Inspect a sprite sheet's geometry / channel histograms |
| `flood_transparent.py` | Flood-fill background pixels to alpha=0 for clean edges |
| `remove_white.py` | Strip near-white backgrounds, replacing with transparency |

## For AI Agents

### Working In This Directory
- These scripts are **author tools**, not part of the build pipeline — except `build_macos_app.sh`, which `apps/draction-native/tests/macos_bundle_test.rs` runs with `--skip-build`. CI does not invoke the Python scripts.
- The Python scripts run against the project's `.venv/` (top-level). Activate it (or use `uv`/`pip`) before invoking — there is no requirements file checked in. `check_draky_lottie.py` and `build_placeholder_draky.py` are stdlib-only and run on any Python 3.
- `build_native_sprites.py` reads `apps/draction-desktop/public/sprites/draky-sheet.png` (read-only) and writes into `apps/draction-native/assets/draky/`; the original sheet is never modified.
- `build_macos_app.sh` never signs, never installs into `/Applications` and never touches login items; the bundle id is `com.draction.native` (checked against the Tauri app's id for collisions).

### Common Patterns
- Pillow (PIL) and numpy are the third-party dependencies; the rest is stdlib.
- Stand-alone CLI scripts — no shared module structure.

## Dependencies

### External
- Python 3 + Pillow + numpy (installed in `.venv/`); `build_macos_app.sh` needs only macOS system tools

<!-- MANUAL: -->
