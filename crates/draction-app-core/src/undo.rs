use anyhow::Result;
use draction_events::Envelope;
use draction_inbox::undo::UndoEntry;
use serde_json::json;
use std::path::Path;

use crate::DractionRuntime;

/// What undo did to the file.
#[derive(Debug, Clone)]
pub struct UndoPath {
    /// Where the file ended up (a deleted copy reports the removed path).
    pub path: String,
    /// True when the file was moved back to its original location.
    pub restored: bool,
}

impl DractionRuntime {
    /// The newest undo entry still inside its window, without consuming it.
    pub fn latest_undo(&self) -> Option<UndoEntry> {
        self.undo_stack.lock().ok()?.latest()
    }

    /// Reverse one ingest and emit `UNDO_DONE`.
    ///
    /// Copy mode deletes only the ingested copy — never the user's original.
    /// Move mode restores the file to its original location. A missing file is
    /// a clear error, not a panic.
    pub async fn undo_event(&self, event_id: &str) -> Result<UndoPath> {
        let entry = {
            let mut stack = self
                .undo_stack
                .lock()
                .map_err(|e| anyhow::anyhow!("undo lock: {e}"))?;
            stack
                .try_undo(event_id)?
                .ok_or_else(|| anyhow::anyhow!("No undo entry for {event_id}, or the window expired"))?
        };

        let result = if entry.is_copy {
            remove_ingested_copy(&entry).await?
        } else {
            restore_moved_file(&entry).await?
        };

        self.event_bus.emit(Envelope {
            channel: "events".to_string(),
            payload: json!({
                "type": "UNDO_DONE",
                "eventId": entry.event_id,
                "path": result.path,
                "restored": result.restored,
            }),
        });

        Ok(result)
    }
}

/// Fail clearly when the undo target is missing or is not a plain file.
async fn require_plain_file(path: &str, what: &str) -> Result<()> {
    let meta = tokio::fs::metadata(path).await.map_err(|e| {
        anyhow::anyhow!("Cannot undo: the {what} is already gone at {path} ({e})")
    })?;
    if meta.is_dir() {
        anyhow::bail!("Cannot undo: {path} is a directory");
    }
    Ok(())
}

async fn remove_ingested_copy(entry: &UndoEntry) -> Result<UndoPath> {
    require_plain_file(&entry.dst_path, "ingested copy").await?;

    tokio::fs::remove_file(&entry.dst_path).await.map_err(|e| {
        anyhow::anyhow!("Failed to remove inbox copy {}: {e}", entry.dst_path)
    })?;

    tracing::info!(path = %entry.dst_path, "Undo: removed inbox copy");
    Ok(UndoPath {
        path: entry.dst_path.clone(),
        restored: false,
    })
}

async fn restore_moved_file(entry: &UndoEntry) -> Result<UndoPath> {
    require_plain_file(&entry.dst_path, "moved file").await?;

    let src = Path::new(&entry.src_path);
    if let Some(parent) = src.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| {
            anyhow::anyhow!("Failed to create {}: {e}", parent.display())
        })?;
    }

    // A file may have reappeared at the original path while the moved file was
    // in the inbox. Restoring onto it would destroy it, so pick a free name.
    let src = if src.exists() {
        let file_name = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        draction_inbox::ingest::free_name::reserve(src.parent().unwrap_or(src), &file_name, &[])
            .map_err(|e| anyhow::anyhow!("Cannot find a free restore name: {e}"))?
    } else {
        src.to_path_buf()
    };

    // rename fails across filesystems, so fall back to copy + delete.
    match tokio::fs::rename(&entry.dst_path, &src).await {
        Ok(()) => {}
        Err(_) => {
            tokio::fs::copy(&entry.dst_path, &src).await.map_err(|e| {
                anyhow::anyhow!("Failed to restore {} to {}: {e}", entry.dst_path, src.display())
            })?;
            tokio::fs::remove_file(&entry.dst_path).await.map_err(|e| {
                anyhow::anyhow!("Restored {} but failed to remove it: {e}", entry.dst_path)
            })?;
        }
    }

    tracing::info!(from = %entry.dst_path, to = %src.display(), "Undo: restored file");
    Ok(UndoPath {
        path: src.to_string_lossy().to_string(),
        restored: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn entry(is_copy: bool, src: &str, dst: &str) -> UndoEntry {
        UndoEntry {
            event_id: "evt_x".to_string(),
            src_path: src.to_string(),
            dst_path: dst.to_string(),
            is_copy,
            created_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn undo_of_a_missing_file_reports_it_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let dst = dir.path().join("ghost.txt");
        let entry = entry(true, "/orig/ghost.txt", dst.to_str().unwrap());

        let err = remove_ingested_copy(&entry).await.unwrap_err();
        assert!(err.to_string().contains("already gone"), "{err}");
    }

    #[tokio::test]
    async fn undo_of_a_directory_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let dst = dir.path().join("folder");
        std::fs::create_dir_all(&dst).unwrap();
        let entry = entry(true, "/orig/folder", dst.to_str().unwrap());

        let err = remove_ingested_copy(&entry).await.unwrap_err();
        assert!(err.to_string().contains("is a directory"), "{err}");
    }

    #[tokio::test]
    async fn removing_a_copy_leaves_the_original_alone() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("original.txt");
        std::fs::write(&original, b"keep me").unwrap();

        let inbox = dir.path().join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let copy = inbox.join("original.txt");
        std::fs::copy(&original, &copy).unwrap();

        let entry = entry(true, original.to_str().unwrap(), copy.to_str().unwrap());
        let result = remove_ingested_copy(&entry).await.unwrap();

        assert!(!result.restored);
        assert!(!copy.exists());
        assert!(original.exists(), "the user's original must survive");
    }

    #[tokio::test]
    async fn restoring_a_moved_file_puts_it_back() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("nested").join("file.txt");
        std::fs::create_dir_all(original.parent().unwrap()).unwrap();

        let inbox = dir.path().join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let moved = inbox.join("file.txt");
        std::fs::write(&moved, b"payload").unwrap();

        let entry = entry(false, original.to_str().unwrap(), moved.to_str().unwrap());
        let result = restore_moved_file(&entry).await.unwrap();

        assert!(result.restored);
        assert!(!moved.exists());
        assert_eq!(std::fs::read(&original).unwrap(), b"payload");
    }
}
