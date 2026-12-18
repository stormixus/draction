<!-- Parent: ../AGENTS.md -->
<!-- Generated: 2026-05-02 | Updated: 2026-12-18 -->

# draction-inbox

## Purpose
Filesystem ingest layer. Computes `<base>/Inbox/<YYYY-MM-DD>/` paths, moves (or copies) dropped files into the Inbox, computes `sha256` + size, and maintains the per-process undo stack so the user has the 10-second "oopsie" window described in `SPEC.md` §1.1 / §7.

## Key Files
| File | Description |
|------|-------------|
| `Cargo.toml` | Depends on `tokio`, `sha2`, `chrono`, `anyhow` |
| `src/lib.rs` | Module declarations (`ingest`, `file_ops`, `undo`) |
| `src/ingest.rs` | `resolve_inbox_dir(base, date_subfolders)`; `ingest_file(src, inbox, move_mode)` → moves/copies into `Inbox/<date>/` and returns the new path; `free_name` module: `reserve` (collision-free name via `create_new`) and `fit_name` (cuts the stem at a UTF-8 boundary so `_N`/timestamp suffixes stay under NAME_MAX) |
| `src/file_ops.rs` | `compute_sha256(path)`, `file_size(path)`, helpers for safe move with collision-rename |
| `src/undo.rs` | `UndoStack` — bounded LRU (capacity 5 per `SPEC.md` §7) with timestamped entries for rollback |
| `tests/robustness.rs` | Name-length bounds, concurrent ingests, zero-byte files, retry-after-move |

## For AI Agents

### Working In This Directory
- The default ingest mode is **move** (`ingest_file(.., true)`). Copy mode exists but the desktop app currently always moves.
- Collision handling: if `<inbox>/<date>/<name>` exists, the destination is rewritten as `<name> (n).<ext>` until free (via `free_name::reserve`). Names near NAME_MAX (255 bytes on APFS) are truncated at a UTF-8 character boundary first (`fit_name`), keeping the extension. Don't change this without checking the app-core ingest path.
- Undo entries are pushed by callers (`app-core`/Tauri commands) — this crate doesn't observe ingests automatically.
- SHA-256 is streamed (chunked read) to handle large drops without loading the whole file into memory.

### Testing Requirements
- `cargo test -p draction-inbox` — round-trip tests against `tempfile`-managed temp dirs, plus `tests/robustness.rs`.

### Common Patterns
- All async functions accept `&Path`/`PathBuf` — never `&str`.
- Return `anyhow::Result<PathBuf>` for the new resting location.
- Date partitioning uses local timezone (`chrono::Local::now()`).

## Dependencies

### External
- `tokio` (fs), `sha2`, `chrono`, `anyhow`

<!-- MANUAL: -->
