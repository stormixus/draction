<!-- Parent: ../AGENTS.md -->
<!-- Generated: 2026-05-02 | Updated: 2026-12-18 -->

# draction-app-core

## Purpose
The embeddable façade. `DractionRuntime` owns the bootstrap sequence (lock → DB → token → event bus → API server → default rules/workflows), then exposes the high-level operations that frontends actually call: `ingest_paths`, `list_runs`, `list_rules`, settings read/write, undo and retry. Both the legacy Tauri desktop crate and the iced native shell consume this crate so the same runtime logic lives in one place.

## Key Files
| File | Description |
|------|-------------|
| `Cargo.toml` | Depends on every other Draction crate plus `dirs`, `chrono`, `anyhow`, `tracing`, `serde`, `serde_json`, `notify` |
| `src/lib.rs` | `DractionRuntime` struct + `bootstrap()` + default-rules/workflows seeding; resolves the base dir via `single_instance::resolve_base_dir` (`DRACTION_BASE_DIR` or `~/Draction`) |
| `src/ingest.rs` | Settings-driven ingest: inbox location, concurrency clamp, match policy, one-shot automatic retry |
| `src/safety.rs`, `src/safety/paths.rs` | The safety gate: path scopes + dangerous-node opt-in, checked before any workflow node runs; blocked runs carry `SAFETY_BLOCKED` |
| `src/confirm.rs` | Confirm-before-run: `system_folders` and `batch_ingest` (>100 files) keys from `require_confirmation_for` |
| `src/settings_ops.rs`, `src/store.rs` | Settings/rules/workflows JSON persistence (atomic writes, broken-file fallback to defaults) |
| `src/single_instance.rs` | Base-dir resolution + second-instance hand-over (`POST /api/v1/app/show`) |
| `src/runs.rs`, `src/rules.rs`, `src/undo.rs` | Run execution/retry, rules read-modify-write (serialised), undo |
| `src/watcher.rs` | `notify`-based inbox watcher |

## For AI Agents

### Working In This Directory
- `bootstrap()` is the **only** sanctioned bring-up path — it acquires the lock, opens the DB, marks orphaned runs as failed, loads/creates the auth token, starts the API server, and seeds defaults. Don't call those steps individually from another crate.
- `ingest_paths()` walks the dropped paths recursively (skipping symlinks), ingests each file into the Inbox, emits `EVENT_INGESTED`, runs the first matching rule's workflow, and emits `RUN_STARTED`/`RUN_FINISHED`/`RUN_FAILED`. It writes everything to the DB along the way.
- The safety gate runs **before** any node executes: every write target must be inside `allowed_path_scopes` (plus the active Inbox root), and `exec`/`ssh`/`delete` need `dangerous_nodes_enabled` + `allowed_dangerous_nodes`. A blocked run is a normal failed run row with a `SAFETY_BLOCKED` payload; it is never auto-retried.
- Default rules + workflows are written to **`<base>/rules.json`** and **`<base>/workflows.json`** on first run. They cover the obvious "Pictures → Photos / Videos → Videos / Documents → Documents" buckets. After first run, those files are user-editable and **never overwritten**; a broken/empty file falls back to the defaults without touching the file.
- The runtime is `Clone` (cheap — wraps `Arc`s). Pass clones into async tasks rather than holding the original.

### Testing Requirements
- `cargo test -p draction-app-core` — bootstrap smoke tests, safety-gate tests (`safety_test.rs`), confirmation tests (`confirm_test.rs`), API integration, data-loss and robustness suites (`robustness.rs`: concurrency, zero-byte move, symlink loops, broken settings, undo edge cases). All use temp dirs, never `~/Draction`.

### Common Patterns
- All public methods return `anyhow::Result<T>` and log via `tracing` on entry/exit when useful.
- `RunSummary` / `RuleSummary` / `IngestResult` are the cross-language friendly shapes (also serialized to JSON for Tauri events).
- Workflow execution failures are caught and recorded — the function returns `Ok` with the failure embedded in `IngestResult.action`. It does not bubble per-file errors.

## Dependencies

### Internal
- All other crates: `draction-domain`, `draction-db`, `draction-events`, `draction-inbox`, `draction-engine`, `draction-api`, `draction-lifecycle`

### External
- `dirs`, `chrono`, `anyhow`, `tracing`, `serde`, `serde_json`, `notify`

<!-- MANUAL: -->
