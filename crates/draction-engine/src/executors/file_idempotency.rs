//! Shared idempotency helper for the file-moving executors (move / copy).
//!
//! When a workflow is retried after a node already relocated the file, the
//! destination folder may already hold a file with the same content. These
//! helpers let a node detect that case (by sha256) and report the existing
//! destination instead of moving or copying a second time, so a repeated run
//! is a safe no-op rather than a duplicate.

use anyhow::Result;
use std::path::Path;

/// Find a file in `dir` whose sha256 matches `src`'s, skipping `src` itself.
/// Returns `Ok(None)` when no such file exists (or `dir` is unreadable).
pub(crate) async fn same_content_in_dir(
    src: &Path,
    dir: &Path,
) -> Result<Option<std::path::PathBuf>> {
    let src_hash = draction_inbox::file_ops::compute_sha256(src).await?;
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(e) => e,
        Err(_) => return Ok(None),
    };
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path == src {
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let hash = draction_inbox::file_ops::compute_sha256(&path).await?;
        if hash == src_hash {
            return Ok(Some(path));
        }
    }
    Ok(None)
}