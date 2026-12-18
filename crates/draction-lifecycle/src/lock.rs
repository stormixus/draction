use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Why the single-instance lock could not be taken.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// Another Draction process holds the advisory lock.
    #[error("Draction is already running (lock held at {path})")]
    AlreadyRunning { path: PathBuf },
    /// The lock file could not be opened, locked or written.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Take the single-instance advisory lock at `lock_path`.
///
/// The lock belongs to the returned [`File`]: it is held for as long as the
/// file lives, and the OS releases it when the holding process exits — so a
/// crash never leaves the app unable to start. The caller must keep the file
/// alive for the whole run (the runtime stores it as `Arc<File>`).
///
/// The file also carries the holder's pid, for diagnostics only.
pub fn acquire_lock(lock_path: &Path) -> Result<File, LockError> {
    // No truncate on open: the file must not be shortened before the lock is
    // taken (two processes would both truncate it). The pid is rewritten with
    // `set_len` after the lock is held.
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;

    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            return Err(LockError::AlreadyRunning {
                path: lock_path.to_path_buf(),
            });
        }
        Err(TryLockError::Error(e)) => return Err(LockError::Io(e)),
    }

    // The lock is ours: record the pid for diagnostics.
    file.set_len(0)?;
    file.write_all(std::process::id().to_string().as_bytes())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// A second holder in the same process: the second open file description
    /// cannot take the advisory lock while the first one holds it.
    #[test]
    fn a_second_acquire_reports_already_running() {
        let tmp = tempfile::tempdir().unwrap();
        let lock_path = tmp.path().join(".lock");

        let first = acquire_lock(&lock_path).expect("the first lock must succeed");
        let err = acquire_lock(&lock_path).expect_err("the second lock must fail");
        assert!(matches!(err, LockError::AlreadyRunning { .. }));
        assert!(
            err.to_string().contains("already running"),
            "the error must be clear: {err}"
        );

        // Once the holder is gone the lock is free again.
        drop(first);
        drop(acquire_lock(&lock_path).expect("the lock must be free after the drop"));
    }

    /// A lock file left behind by a crashed process does not block startup:
    /// the advisory lock died with the process, and the pid inside is
    /// refreshed for diagnostics.
    #[test]
    fn a_stale_lock_file_does_not_block_startup() {
        let tmp = tempfile::tempdir().unwrap();
        let lock_path = tmp.path().join(".lock");
        std::fs::write(&lock_path, "424242").unwrap();

        let file = acquire_lock(&lock_path).expect("a stale file must not block");

        let mut buf = Vec::new();
        File::open(&lock_path)
            .unwrap()
            .read_to_end(&mut buf)
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&buf),
            std::process::id().to_string(),
            "the pid inside must be refreshed"
        );
        drop(file);
    }
}