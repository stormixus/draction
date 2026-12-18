use anyhow::{Context, Result};
use chrono::Utc;
use std::path::{Path, PathBuf};

/// Shared free-name reservation helpers used by every ingest/move/copy path.
pub mod free_name {
    use anyhow::Result;
    use std::fs::{OpenOptions, metadata};
    use std::path::{Path, PathBuf};

    /// True when `path` exists as a file (or symlink to one).
    pub fn exists(path: &Path) -> bool {
        metadata(path).is_ok()
    }

    /// Atomically create an empty file at `path`, failing when it already exists.
    pub fn create_new(path: &Path) -> std::io::Result<()> {
        OpenOptions::new().create_new(true).write(true).open(path)?;
        Ok(())
    }

    /// Remove an empty reserved file, ignoring errors.
    pub fn remove_empty(path: &Path) {
        if metadata(path).map(|m| m.len() == 0).unwrap_or(false) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// The POSIX NAME_MAX: the longest single file-name component on the
    /// filesystems Draction targets. A candidate name longer than this is
    /// truncated before the reservation so a collision suffix still fits
    /// instead of failing with ENAMETOOLONG.
    pub const NAME_MAX: usize = 255;

    /// Split `file_name` into (stem, extension) the way `name_N.ext` needs it.
    pub fn split_name(file_name: &str) -> (&str, Option<&str>) {
        match file_name.rfind('.') {
            Some(dot) if dot > 0 => (&file_name[..dot], Some(&file_name[dot + 1..])),
            _ => (file_name, None),
        }
    }

    /// Cut `text` to at most `max_bytes` bytes without splitting a UTF-8
    /// character.
    fn truncate_to_boundary(text: &str, max_bytes: usize) -> &str {
        if text.len() <= max_bytes {
            return text;
        }
        let mut end = max_bytes.min(text.len());
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        &text[..end]
    }

    /// Build a candidate name from `file_name` and `suffix` (e.g. `_1` or a
    /// timestamp), truncated so the whole name fits within [`NAME_MAX`] bytes.
    /// The extension is preserved; the stem is cut at a UTF-8 character
    /// boundary when it has to give room, so a multi-byte name is never split
    /// mid-character.
    pub fn fit_name(file_name: &str, suffix: &str) -> String {
        let (stem, ext) = split_name(file_name);
        let ext_part = match ext {
            Some(e) => format!(".{e}"),
            None => String::new(),
        };
        let max_stem = NAME_MAX.saturating_sub(suffix.len() + ext_part.len());
        let stem = truncate_to_boundary(stem, max_stem);
        format!("{stem}{suffix}{ext_part}")
    }

    /// Atomically reserve a free name in `dir` starting from `file_name`.
    ///
    /// Tries `file_name` first, then `name_1.ext`, `name_2.ext`, ... Every
    /// candidate is truncated to [`NAME_MAX`] bytes so a long stem still gets a
    /// slot. Returns the reserved path. `skip_names` skips specific names (used
    /// by the Overwrite policy so the first same-named file keeps the plain
    /// name).
    pub fn reserve(dir: &Path, file_name: &str, skip_names: &[&str]) -> Result<PathBuf> {
        for i in 0..1_000_000u32 {
            let suffix = if i == 0 {
                String::new()
            } else {
                format!("_{i}")
            };
            let name = fit_name(file_name, &suffix);
            if skip_names.contains(&name.as_str()) {
                continue;
            }
            let path = dir.join(&name);
            match create_new(&path) {
                Ok(()) => return Ok(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(anyhow::Error::new(e).context(format!("Reserve {}", path.display())))
                }
            }
        }
        anyhow::bail!("No free name available in {}", dir.display())
    }
}

/// How to handle a name collision inside the inbox.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Conflict {
    /// Keep the original name and add an `_N` suffix until the slot is free.
    #[default]
    Rename,
    /// Keep the original name and append a timestamp before the extension.
    AppendTimestamp,
    /// Replace whatever is already there.
    Overwrite,
    /// Do not ingest; the caller returns `None`.
    Skip,
}

impl Conflict {
    pub fn parse(value: &str) -> Self {
        match value {
            "rename" => Self::Rename,
            "overwrite" => Self::Overwrite,
            "skip" => Self::Skip,
            // "append_timestamp" is the default stored in settings.json.
            _ => Self::AppendTimestamp,
        }
    }
}

/// Resolve the inbox directory honouring `date_subfolders`.
pub fn resolve_inbox_dir(base: &Path, date_subfolders: bool) -> PathBuf {
    let root = base.join("Inbox");
    if date_subfolders {
        root.join(Utc::now().format("%Y-%m-%d").to_string())
    } else {
        root
    }
}

/// Move or copy a file into the inbox directory.
///
/// Returns `Ok(None)` when `conflict` is [`Conflict::Skip`] and the name is taken.
pub async fn ingest_file(
    src: &Path,
    inbox: &Path,
    copy_mode: bool,
    conflict: Conflict,
) -> Result<Option<PathBuf>> {
    tokio::fs::create_dir_all(inbox)
        .await
        .with_context(|| format!("Create inbox dir {}", inbox.display()))?;
    let Some(dest) = resolve_dest(inbox, src, conflict)? else {
        return Ok(None);
    };
    // `resolve_dest` reserved an empty file at `dest`; fill it and remove the
    // reservation if the copy fails.
    if let Err(e) = place_file(src, &dest, copy_mode).await {
        free_name::remove_empty(&dest);
        return Err(e);
    }
    Ok(Some(dest))
}

/// Copy a file to `dest`, which must already be a free slot, reporting progress.
pub async fn copy_to(
    src: &Path,
    dest: &Path,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let total_bytes = tokio::fs::metadata(src).await?.len();
    let mut reader = tokio::fs::File::open(src).await?;
    let mut writer = tokio::fs::File::create(dest).await?;

    let mut buf = vec![0u8; 1024 * 1024];
    let mut bytes_copied: u64 = 0;

    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n]).await?;
        bytes_copied += n as u64;
        on_progress(bytes_copied.min(total_bytes), total_bytes);
    }

    writer.flush().await?;
    Ok(())
}

/// Reserve a free destination for `src` inside `inbox`.
///
/// Returns `Ok(None)` when [`Conflict::Skip`] applies. The reservation is
/// atomic: the returned path is created with `create_new` so concurrent
/// callers can never receive the same slot.
pub fn resolve_dest(inbox: &Path, src: &Path, conflict: Conflict) -> Result<Option<PathBuf>> {
    let file_name = src
        .file_name()
        .context("source has no file name")?
        .to_string_lossy()
        .to_string();

    match conflict {
        Conflict::Skip => {
            if free_name::exists(&inbox.join(&file_name)) {
                Ok(None)
            } else {
                Ok(Some(free_name::reserve(inbox, &file_name, &[])?))
            }
        }
        // Overwrite keeps the plain name when free; a same-named file arriving
        // in the same batch must still get a counter name, so reserve atomically.
        Conflict::Overwrite => Ok(Some(free_name::reserve(inbox, &file_name, &[])?)),
        Conflict::Rename => Ok(Some(free_name::reserve(inbox, &file_name, &[])?)),
        Conflict::AppendTimestamp => {
            // Reserve the plain name atomically: two concurrent callers must
            // never both get it, or one file replaces the other. One attempt;
            // if the name is taken, fall through to the timestamped name.
            let preferred = inbox.join(&file_name);
            match free_name::create_new(&preferred) {
                Ok(()) => return Ok(Some(preferred)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(
                        anyhow::Error::new(e).context(format!("Reserve {}", preferred.display()))
                    )
                }
            }
            let stamp = Utc::now().format("%Y%m%d-%H%M%S%3f").to_string();
            // fit_name truncates the stem (never the timestamp) so the stamped
            // name stays within NAME_MAX even for a very long original name.
            let stamped_name = free_name::fit_name(&file_name, &format!("_{stamp}"));
            Ok(Some(free_name::reserve(inbox, &stamped_name, &[])?))
        }
    }
}

/// Move a file into a free slot inside `inbox`, returning the path it landed on.
///
/// Returns `Ok(None)` when [`Conflict::Skip`] applies.
pub async fn move_into(src: &Path, inbox: &Path, conflict: Conflict) -> Result<Option<PathBuf>> {
    ingest_file(src, inbox, false, conflict).await
}

async fn place_file(src: &Path, dest: &Path, copy_mode: bool) -> Result<()> {
    if copy_mode {
        tokio::fs::copy(src, dest).await?;
    } else {
        // rename fails across filesystems, so fall back to copy + delete.
        match tokio::fs::rename(src, dest).await {
            Ok(()) => {}
            Err(_) => {
                tokio::fs::copy(src, dest).await?;
                tokio::fs::remove_file(src).await?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn copies_file_into_inbox_and_keeps_source() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("note.txt");
        tokio::fs::write(&src, b"payload").await.unwrap();
        let inbox = dir.path().join("Inbox");

        let dest = ingest_file(&src, &inbox, true, Conflict::Rename)
            .await
            .unwrap()
            .expect("no collision, ingest must succeed");

        assert_eq!(dest, inbox.join("note.txt"));
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), b"payload");
        assert!(src.exists(), "copy mode must leave the source alone");
    }

    #[tokio::test]
    async fn move_mode_removes_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("moved.txt");
        tokio::fs::write(&src, b"x").await.unwrap();
        let inbox = dir.path().join("Inbox");

        let dest = move_into(&src, &inbox, Conflict::Rename)
            .await
            .unwrap()
            .expect("ingest must succeed");

        assert_eq!(dest, inbox.join("moved.txt"));
        assert!(!src.exists());
    }

    #[tokio::test]
    async fn rename_conflict_adds_numeric_suffix() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = dir.path().join("Inbox");
        tokio::fs::create_dir_all(&inbox).await.unwrap();
        tokio::fs::write(inbox.join("a.txt"), b"existing").await.unwrap();

        let src = dir.path().join("a.txt");
        tokio::fs::write(&src, b"new").await.unwrap();

        let dest = ingest_file(&src, &inbox, true, Conflict::Rename)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(dest, inbox.join("a_1.txt"));
        assert_eq!(tokio::fs::read(inbox.join("a.txt")).await.unwrap(), b"existing");
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), b"new");
    }

    #[tokio::test]
    async fn append_timestamp_conflict_keeps_stem() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = dir.path().join("Inbox");
        tokio::fs::create_dir_all(&inbox).await.unwrap();
        tokio::fs::write(inbox.join("b.md"), b"existing").await.unwrap();

        let src = dir.path().join("b.md");
        tokio::fs::write(&src, b"new").await.unwrap();

        let dest = ingest_file(&src, &inbox, true, Conflict::AppendTimestamp)
            .await
            .unwrap()
            .unwrap();

        assert_ne!(dest, inbox.join("b.md"));
        assert!(dest.to_string_lossy().contains("b_"));
        assert_eq!(dest.extension().unwrap(), "md");
    }

    #[tokio::test]
    async fn overwrite_conflict_keeps_existing_file_and_counters_the_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = dir.path().join("Inbox");
        tokio::fs::create_dir_all(&inbox).await.unwrap();
        tokio::fs::write(inbox.join("c.txt"), b"old").await.unwrap();

        let src = dir.path().join("c.txt");
        tokio::fs::write(&src, b"fresh").await.unwrap();

        let dest = ingest_file(&src, &inbox, true, Conflict::Overwrite)
            .await
            .unwrap()
            .unwrap();

        // The existing file must survive; the new file gets a counter name.
        assert_eq!(tokio::fs::read(inbox.join("c.txt")).await.unwrap(), b"old");
        assert_eq!(dest, inbox.join("c_1.txt"));
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), b"fresh");
    }

    #[tokio::test]
    async fn skip_conflict_returns_none_without_touching_either_file() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = dir.path().join("Inbox");
        tokio::fs::create_dir_all(&inbox).await.unwrap();
        tokio::fs::write(inbox.join("d.txt"), b"old").await.unwrap();

        let src = dir.path().join("d.txt");
        tokio::fs::write(&src, b"new").await.unwrap();

        let dest = ingest_file(&src, &inbox, true, Conflict::Skip).await.unwrap();

        assert!(dest.is_none());
        assert!(src.exists(), "skipped source must stay in place");
        assert_eq!(tokio::fs::read(inbox.join("d.txt")).await.unwrap(), b"old");
    }

    #[test]
    fn conflict_parse_maps_setting_strings() {
        assert_eq!(Conflict::parse("rename"), Conflict::Rename);
        assert_eq!(Conflict::parse("overwrite"), Conflict::Overwrite);
        assert_eq!(Conflict::parse("skip"), Conflict::Skip);
        assert_eq!(Conflict::parse("append_timestamp"), Conflict::AppendTimestamp);
    }

    #[tokio::test]
    async fn copy_to_reports_progress_and_duplicates_last_byte_run() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src.bin");
        let payload = vec![7u8; 5 * 1024 * 1024 + 3];
        tokio::fs::write(&src, &payload).await.unwrap();
        let dest = dir.path().join("dest.bin");

        let mut last = (0u64, 0u64);
        copy_to(&src, &dest, |done, total| last = (done, total))
            .await
            .unwrap();

        assert_eq!(last, (payload.len() as u64, payload.len() as u64));
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), payload);
    }

    /// Step 7-3: the default (append_timestamp) policy must never hand the
    /// same slot to two concurrent callers. Every parallel `resolve_dest` for
    /// one name returns a distinct path: the plain name is reserved
    /// atomically with `create_new`, and the losers get timestamped names.
    /// Before the fix every caller saw the plain name as free and returned
    /// it, so one file replaced another.
    #[test]
    fn parallel_resolve_dest_calls_return_distinct_paths() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = dir.path().join("Inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let src = dir.path().join("same.txt");
        std::fs::write(&src, b"x").unwrap();

        const CALLERS: usize = 32;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(CALLERS));
        let mut handles: Vec<_> = (0..CALLERS)
            .map(|_| {
                let inbox = inbox.clone();
                let src = src.clone();
                let barrier = std::sync::Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    resolve_dest(&inbox, &src, Conflict::AppendTimestamp)
                        .expect("resolve must succeed")
                        .expect("AppendTimestamp never skips")
                })
            })
            .collect();

        let mut paths: Vec<PathBuf> = handles.drain(..).map(|h| h.join().unwrap()).collect();
        let total = paths.len();
        paths.sort();
        paths.dedup();
        assert_eq!(
            paths.len(),
            total,
            "every parallel caller must get a distinct path"
        );
    }

    /// Step 7-3: a zero-byte source still ingests, in copy and in move mode.
    /// The reserved slot is filled with a real (empty) file and the cleanup
    /// never removes it by mistake.
    #[tokio::test]
    async fn zero_byte_source_ingests_in_copy_and_move_modes() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = dir.path().join("Inbox");

        // Copy mode: the source stays, the inbox copy is empty.
        let src_copy = dir.path().join("empty-copy.txt");
        tokio::fs::write(&src_copy, b"").await.unwrap();
        let dest_copy = ingest_file(&src_copy, &inbox, true, Conflict::AppendTimestamp)
            .await
            .unwrap()
            .expect("copy-mode ingest must succeed");
        assert_eq!(tokio::fs::metadata(&dest_copy).await.unwrap().len(), 0);
        assert!(src_copy.exists(), "copy mode must leave the source alone");

        // Move mode: the source goes away, the inbox copy is empty.
        let src_move = dir.path().join("empty-move.txt");
        tokio::fs::write(&src_move, b"").await.unwrap();
        let dest_move = ingest_file(&src_move, &inbox, false, Conflict::AppendTimestamp)
            .await
            .unwrap()
            .expect("move-mode ingest must succeed");
        assert_eq!(tokio::fs::metadata(&dest_move).await.unwrap().len(), 0);
        assert!(!src_move.exists(), "move mode must remove the source");
    }

    #[test]
    fn resolve_inbox_dir_adds_date_subfolder_only_when_enabled() {
        let dir = tempfile::tempdir().unwrap();
        let today = Utc::now().format("%Y-%m-%d").to_string();

        assert_eq!(
            resolve_inbox_dir(dir.path(), true),
            dir.path().join("Inbox").join(&today)
        );
        assert_eq!(
            resolve_inbox_dir(dir.path(), false),
            dir.path().join("Inbox")
        );
    }

    /// Step 9-6: when `rename` fails — across volumes it returns EXDEV — the
    /// move falls back to copy + delete. A read-only destination directory
    /// forces the rename to fail with EACCES, exercising the same fallback: the
    /// file must land at the destination and the source must be removed.
    #[cfg(unix)]
    #[tokio::test]
    async fn move_falls_back_to_copy_and_delete_when_rename_fails() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("note.txt");
        tokio::fs::write(&src, b"payload").await.unwrap();

        let inbox = dir.path().join("Inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        // Reserve the slot the way ingest does, then make the directory
        // read-only so `rename` cannot write into it.
        let dest = free_name::reserve(&inbox, "note.txt", &[]).unwrap();
        std::fs::set_permissions(&inbox, std::fs::Permissions::from_mode(0o555)).unwrap();

        place_file(&src, &dest, false).await.unwrap();
        std::fs::set_permissions(&inbox, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(tokio::fs::read(&dest).await.unwrap(), b"payload");
        assert!(
            !src.exists(),
            "the source must be removed after the fallback move"
        );
    }

    /// Step 9-6: a copy that cannot open its destination fails, and the source
    /// is left exactly as it was.
    #[cfg(unix)]
    #[tokio::test]
    async fn copy_to_a_read_only_destination_fails_and_keeps_the_source() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("note.txt");
        tokio::fs::write(&src, b"payload").await.unwrap();
        let dest = dir.path().join("dest.txt");
        tokio::fs::write(&dest, b"").await.unwrap();
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o444)).unwrap();

        let result = copy_to(&src, &dest, |_done, _total| {}).await;
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o644)).unwrap();

        assert!(result.is_err(), "an unwritable destination must fail the copy");
        assert_eq!(tokio::fs::read(&src).await.unwrap(), b"payload");
    }
}
