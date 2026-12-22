<!-- Parent: ../AGENTS.md -->
<!-- Generated: 2026-05-02 | Updated: 2026-12-18 -->

# draction-native

## Purpose
The **current desktop app**: a pure-Rust shell built on **iced 0.14** that embeds `draction-app-core` directly (no Tauri, no web tooling). Drag-drop comes from the iced window event stream; everything else (DB, API, ingest, workflow execution) is delegated to `DractionRuntime`. It carries the full ported React UI (runs, rules, undo, the 8 settings panes) plus the desktop integration: the transparent always-on-top Draky overlay window (Lottie animation with sprite fallback), the system tray and macOS app menu, window behavior (close hides, graceful quit, run minimized), launch at login, the Safety settings gate, snapshot mode and the unsigned macOS `.app` bundle script.

## Key Files
| File | Description |
|------|-------------|
| `Cargo.toml` | Workspace member; `draction-app-core` + `draction-lifecycle` + `iced` + `dotlottie-rs` + `tray-icon` + (macOS) `objc2`/`objc2-app-kit` |
| `src/main.rs` | `iced::daemon` entry: `boot`/`update`/`view`/`subscription`/`theme`/`style`; the main window opens at `SettingsLoaded`, not at boot |
| `src/app.rs` | `App` state, the `Message` enum and `SettingsField` |
| `src/app_update/` | Every message handler, split by area: `ingest`, `overlay`, `settings`, `window`, `tray`, `bus`, `system` |
| `src/app_subscription.rs` | Window events, drop batch, ticks, the event bus and the tray channel |
| `src/overlay/` | The Draky overlay window: animation engine, drop behavior, phrases, position, macOS platform tweaks |
| `src/overlay/lottie/` | The Draky Lottie runtime (dotlottie-rs/ThorVG): state mapping, idle variations, transitions, `reduce_motion` |
| `src/platform/` | `login_item` (LaunchAgent plist), `dock` (Dock-icon reopen), `window` (macOS hide/show) |
| `src/tray.rs` | Tray icon, tray menu and the macOS app menu (muda via `tray-icon`) |
| `src/views/`, `src/widgets/`, `src/shell.rs` | The ported React UI: panes (`views/settings/` incl. Safety), runs/rules, sidebar, shared widgets |
| `src/i18n.rs` | Korean/English strings; every user-facing string goes through `tr(locale, key)` |
| `src/safety_reason.rs` | Localized reasons for safety-gate blocks and confirmation refusals |
| `src/snapshot*.rs` | `DRACTION_SNAPSHOT_DIR` screenshot mode: panes, contact sheet, overlay window, GIFs, flicker checks, seeding |
| `src/theme.rs`, `src/format.rs`, `src/keyboard.rs`, `src/logging.rs` | Theme resolution, date/size formatting, shortcuts, tracing setup |
| `examples/lottie_sheet.rs` | Dev tool: renders the built-in (or `DRACTION_LOTTIE_JSON`) Lottie to a contact-sheet PNG |
| `tests/macos_bundle_test.rs` | Runs `scripts/build_macos_app.sh --skip-build` and validates the bundle |

## Environment variables
| Variable | Meaning |
|----------|---------|
| `DRACTION_BASE_DIR` | Runtime base dir (db, lock, config, Inbox); default `~/Draction` |
| `DRACTION_SNAPSHOT_DIR` | Screenshot mode: render panes + Draky contact sheet + overlay window to PNGs, then exit 0 |
| `DRACTION_SNAPSHOT_ONLY` | Narrow a snapshot run to `panes`, `overlay`, `flicker` or `flicker-lottie` |
| `DRACTION_LOTTIE_JSON` | Lottie candidate file for the `lottie_sheet` example (default: the built-in asset) |

## For AI Agents

### Working In This Directory
- This crate **does not** depend on `draction-api`, `draction-events`, etc. directly. All access is through `DractionRuntime` — keep it that way to avoid duplicate bootstrap logic. (`draction-lifecycle` is the one exception: the graceful quit on Quit calls `draction_lifecycle::shutdown`.)
- Drag-drop arrives via `iced::window::Event::FileDropped(path)` in the window event subscription, for both the main and the overlay window. Multi-file drops produce one event per path; the app batches them (80 ms) before ingesting.
- The HTTP API still starts on port 9400 (delegated by `bootstrap()`); running this app while the Tauri app is running hits the same `~/Draction/.lock` — the second instance asks the first to show its window and exits 0.
- `ingest_paths` is called on the tokio runtime spawned by iced; do not block on it from `update`.
- The main window is opened with `exit_on_close_request: false`: its close button hides the window (macOS `orderOut:`) instead of destroying it. winit has no hide API elsewhere, so there the window is closed and reopened on demand.
- The tray and the macOS app menu need the main thread with the event loop running; they are installed from the `DesktopIntegration` message, not from `boot`.
- The overlay draws the Lottie when it loads and falls back to the 64 sprite frames on any error; both paths are tested (`overlay/lottie/tests.rs`, `overlay/sprite.rs`).
- Keep modules under ~400 lines; no `unwrap()` in UI paths; no dead code; no fake success messages.

### Testing Requirements
- `cargo run -p draction-native` (or `pnpm native` from repo root) — manual smoke test by dropping files on the window or the overlay.
- `cargo test -p draction-native` — state transitions, the animation engine, the Lottie state mapping, the overlay behavior, i18n, the tray menu ids, the login-item plist, the view trees and the macOS bundle. Runtime-bootstrapping tests use a `tempfile` directory.
- `DRACTION_SNAPSHOT_DIR=<dir> cargo run -p draction-native` renders every pane plus the Draky contact sheet and the overlay window to PNGs and exits 0 — the headless visual check. Add `DRACTION_BASE_DIR=<temp dir>` to seed realistic runs.
- `cargo run -p draction-native --example lottie_sheet` renders the Lottie contact sheet for asset review.
- Never register a launch-at-login item on the dev machine: the plist tests run against a `TempDir` only, and `launchctl` is never run.

### Common Patterns
- iced 0.14 **daemon** API (`iced::daemon(boot, update, view)`), not `iced::application`: the overlay window arrives later and a daemon keeps running with all windows closed.
- All Tasks return `Message` variants; never `unwrap` inside async closures — convert errors to strings with `.map_err(|e| e.to_string())` to keep `Message` `Clone`-able.
- The theme follows the settings (`theme`/`style` in `main.rs` resolve system/dark/light and the accent); the overlay window gets a transparent theme.
- i18n: every user-facing string goes through `crate::i18n::tr(locale, key)`; a test fails if a `tr` literal has no Korean entry. The glossary is `docs/design/i18n-glossary.md`.

## Dependencies

### Internal
- `crates/draction-app-core` (the runtime façade)
- `crates/draction-lifecycle` (graceful shutdown on Quit)
- `crates/draction-domain`, `crates/draction-events` (settings types, event-bus envelope)

### External
- `iced` 0.14 with `tokio`, `canvas`, `svg`, `image` features
- `dotlottie-rs` 0.1.62 (the Draky Lottie runtime, ThorVG CPU renderer)
- `tray-icon` 0.21 (its re-exported muda serves the tray and app menus)
- macOS only: `objc2`, `objc2-app-kit`, `objc2-foundation`, `raw-window-handle` (window tweaks, hide/show, Dock reopen)
- `dirs` (the LaunchAgents path), `png` (snapshot mode), `image` (GIF encoding), `chrono`, `serde`/`serde_json`, `futures`, `tokio`

<!-- MANUAL: -->
