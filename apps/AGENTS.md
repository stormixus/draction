<!-- Parent: ../AGENTS.md -->
<!-- Generated: 2026-05-02 | Updated: 2026-12-18 -->

# apps

## Purpose
End-user deliverables. Each subdirectory is a distinct application — two desktop shells over the same Rust core, a public marketing site, and a placeholder for the future OpenClaw bridge. They share types and clients via `packages/` and Rust core via `crates/`.

## Subdirectories
| Directory | Purpose |
|-----------|---------|
| `draction-native/` | **Current desktop app**: pure-Rust iced 0.14 shell embedding `draction-app-core` directly — overlay, tray, settings, snapshot mode, macOS bundle (see `draction-native/AGENTS.md`) |
| `draction-desktop/` | **Legacy**: Tauri 2 + React 19 desktop app with overlay + dashboard windows. Kept building, no new features (see `draction-desktop/AGENTS.md`) |
| `landing/` | Astro 5 + React marketing site for draction.app (see `landing/AGENTS.md`) |
| `openclaw-bridge/` | Placeholder workspace for the future OpenClaw AI integration described in `SPEC.md` §3 (see `openclaw-bridge/AGENTS.md`) |

## For AI Agents

### Working In This Directory
- Both desktop apps depend on `draction-app-core` (and the Tauri app additionally on `draction-api`, `draction-events`, `draction-inbox`). Changes to the runtime's public API ripple here — update both call sites in lockstep, but put new features in the native app.
- Both shells bootstrap through `DractionRuntime::bootstrap()`, which takes the **same `~/Draction/.lock`**. A second instance (of either app) asks the running one to show its window via the local API and exits — single-instance policy from SPEC §A.
- Only `draction-desktop`, `landing`, and `openclaw-bridge` are pnpm workspaces. `draction-native` is Rust-only — invoke it with `cargo run -p draction-native` (or `pnpm native` from the root).

### Testing Requirements
- Run `cargo test` from the repo root for any Rust changes.
- For the native app: `cargo test -p draction-native`; the headless visual check is `DRACTION_SNAPSHOT_DIR=<dir> cargo run -p draction-native`.
- For the legacy Tauri app: `pnpm -F draction-desktop dev` for live development; `pnpm build` to verify the production bundle compiles.
- Manual smoke test: drop a file onto the running app's overlay → confirm it lands in `~/Draction/Inbox/<date>/` and a `RUN_FINISHED` event appears.

### Common Patterns
- Each app owns its `bootstrap()` flow but reuses `DractionRuntime::bootstrap()` (or its components) — do not re-implement lock acquisition, DB open, or token loading at the app layer.

## Dependencies

### Internal
- `crates/draction-app-core` — used by both desktop shells
- `crates/draction-api` + `crates/draction-events` + `crates/draction-inbox` + `crates/draction-lifecycle` — used directly by `draction-desktop`'s Tauri layer
- `packages/shared-types` + `packages/api-client` — TS-side mirror of the API/domain (currently consumed only by the landing site / future bridge)

<!-- MANUAL: -->
