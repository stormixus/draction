//! Step 9-6 robustness tests for the filesystem ingest layer.
//!
//! Every failure must leave the original file untouched and must not leave a
//! stray reservation behind. The scenarios mirror the task list: long names
//! that need a suffix or timestamp, awkward Unicode names, extension-less and
//! multi-dot names, zero-byte files, read-only source/destination, a source
//! that disappears before the copy, a rename that fails (the cross-volume
//! fallback) and a write that fails.

use draction_inbox::ingest::{self, Conflict};
use std::path::{Path, PathBuf};

/// A fresh source directory and inbox directory for one test.
struct Sandbox {
    _dir: tempfile::TempDir,
    src_dir: PathBuf,
    inbox: PathBuf,
}

fn sandbox() -> Sandbox {
    let dir = tempfile::tempdir().expect("tempdir");
    let src_dir = dir.path().join("src");
    let inbox = dir.path().join("Inbox");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&inbox).unwrap();
    Sandbox {
        _dir: dir,
        src_dir,
        inbox,
    }
}

fn write(path: &Path, body: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// Every regular file under `root`, mapped to its contents.
fn read_tree(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut map = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                let bytes = std::fs::read(&path).unwrap();
                map.insert(path, bytes);
            }
        }
    }
    map
}

/// A name of exactly `stem_bytes` ASCII bytes plus `.txt`.
fn long_name(stem_bytes: usize) -> String {
    format!("{}{}", "a".repeat(stem_bytes), ".txt")
}

// ---------------------------------------------------------------------------
// Long names that need a suffix or a timestamp.
// ---------------------------------------------------------------------------

/// A 250-byte stem already taken in the inbox: the `_1` rename must still fit
/// in the 255-byte NAME_MAX instead of failing with ENAMETOOLONG.
#[tokio::test]
async fn rename_suffix_fits_a_255_byte_name() {
    let sb = sandbox();
    let name = long_name(250); // 250 + ".txt" = 254 bytes, fits on its own.
    write(&sb.inbox.join(&name), b"existing");
    let src = sb.src_dir.join(&name);
    write(&src, b"new");

    let dest = ingest::ingest_file(&src, &sb.inbox, true, Conflict::Rename)
        .await
        .expect("a long name must still get a free slot")
        .expect("Rename never skips");

    assert!(
        dest.file_name().unwrap().to_string_lossy().len() <= 255,
        "the reserved name must respect NAME_MAX"
    );
    assert_eq!(std::fs::read(&dest).unwrap(), b"new");
    assert_eq!(std::fs::read(sb.inbox.join(&name)).unwrap(), b"existing");
}

/// The same 250-byte stem under the default timestamp policy: the stamped name
/// must be truncated to fit instead of failing.
#[tokio::test]
async fn timestamp_suffix_fits_a_255_byte_name() {
    let sb = sandbox();
    let name = long_name(250);
    write(&sb.inbox.join(&name), b"existing");
    let src = sb.src_dir.join(&name);
    write(&src, b"new");

    let dest = ingest::ingest_file(&src, &sb.inbox, true, Conflict::AppendTimestamp)
        .await
        .expect("a long name must still get a stamped slot")
        .expect("AppendTimestamp never skips");

    assert!(
        dest.file_name().unwrap().to_string_lossy().len() <= 255,
        "the stamped name must respect NAME_MAX"
    );
    assert_eq!(std::fs::read(&dest).unwrap(), b"new");
}

/// Many collisions on a long stem: ingesting the same long-named file
/// repeatedly must keep finding free slots, and every reserved name must stay
/// within NAME_MAX even once the counter reaches two digits.
#[tokio::test]
async fn many_rename_slots_on_a_long_name_stay_within_name_max() {
    let sb = sandbox();
    let name = long_name(250);
    let src = sb.src_dir.join(&name);
    write(&src, b"new");

    for attempt in 0..15 {
        let dest = ingest::ingest_file(&src, &sb.inbox, true, Conflict::Rename)
            .await
            .unwrap_or_else(|e| panic!("ingest attempt {attempt} must succeed: {e:#}"))
            .expect("Rename never skips");
        assert!(
            dest.file_name().unwrap().to_string_lossy().len() <= 255,
            "attempt {attempt}: the reserved name must respect NAME_MAX"
        );
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
    }

    let tree = read_tree(&sb.inbox);
    assert_eq!(
        tree.len(),
        15,
        "every attempt must land in a distinct slot, got {:?}",
        tree.keys().collect::<Vec<_>>()
    );
}

// ---------------------------------------------------------------------------
// Awkward Unicode names.
// ---------------------------------------------------------------------------

/// NFC and NFD forms of the same accented name, emoji, a leading dot, leading
/// and trailing spaces and an embedded newline must all ingest with their
/// contents intact.
#[tokio::test]
async fn awkward_unicode_names_ingest_with_contents_intact() {
    let sb = sandbox();
    let nfc = "café.txt"; // é as a single codepoint
    let nfd = "cafe\u{0301}txt"; // e + combining acute, no dot before txt
    let emoji = "🎉report.md";
    let dotfile = ".hidden.txt";
    let spaces = "  spaced out  .txt";
    let newline = "line\nbreak.txt";

    let cases: Vec<(&str, &[u8])> = vec![
        (nfc, b"nfc"),
        (nfd, b"nfd"),
        (emoji, b"emoji"),
        (dotfile, b"dot"),
        (spaces, b"spaces"),
        (newline, b"newline"),
    ];

    for (name, body) in &cases {
        let src = sb.src_dir.join(name);
        write(&src, body);
        let dest = ingest::ingest_file(&src, &sb.inbox, true, Conflict::Rename)
            .await
            .unwrap_or_else(|e| panic!("ingest of {name:?} must succeed: {e:#}"))
            .expect("Rename never skips");
        assert_eq!(
            std::fs::read(&dest).unwrap(),
            *body,
            "contents of {name:?} must survive"
        );
    }

    // Every distinct body must be present somewhere in the inbox.
    let tree = read_tree(&sb.inbox);
    for body in [b"nfc".as_slice(), b"nfd", b"emoji", b"dot", b"spaces", b"newline"] {
        assert!(
            tree.values().any(|v| v == body),
            "body {body:?} must exist in the inbox"
        );
    }
}

// ---------------------------------------------------------------------------
// Extension-less and multi-dot names.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn extensionless_and_multidot_names_get_correct_suffixes() {
    let sb = sandbox();

    // No extension: the counter appends to the whole name.
    write(&sb.inbox.join("README"), b"existing");
    let src = sb.src_dir.join("README");
    write(&src, b"new");
    let dest = ingest::ingest_file(&src, &sb.inbox, true, Conflict::Rename)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(dest, sb.inbox.join("README_1"));
    assert_eq!(std::fs::read(&dest).unwrap(), b"new");

    // Several dots: the suffix goes before the last extension.
    write(&sb.inbox.join("archive.tar.gz"), b"existing");
    let src = sb.src_dir.join("archive.tar.gz");
    write(&src, b"new");
    let dest = ingest::ingest_file(&src, &sb.inbox, true, Conflict::Rename)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(dest, sb.inbox.join("archive.tar_1.gz"));
    assert_eq!(std::fs::read(&dest).unwrap(), b"new");

    // A leading dot is part of the stem, not an extension.
    write(&sb.inbox.join(".gitignore"), b"existing");
    let src = sb.src_dir.join(".gitignore");
    write(&src, b"new");
    let dest = ingest::ingest_file(&src, &sb.inbox, true, Conflict::Rename)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(dest, sb.inbox.join(".gitignore_1"));
    assert_eq!(std::fs::read(&dest).unwrap(), b"new");
}

// ---------------------------------------------------------------------------
// Zero-byte files.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn zero_byte_file_ingests_in_copy_and_move_modes() {
    let sb = sandbox();

    let src_copy = sb.src_dir.join("empty-copy.txt");
    write(&src_copy, b"");
    let dest_copy = ingest::ingest_file(&src_copy, &sb.inbox, true, Conflict::Rename)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::metadata(&dest_copy).unwrap().len(), 0);
    assert!(src_copy.exists(), "copy mode keeps the source");

    let src_move = sb.src_dir.join("empty-move.txt");
    write(&src_move, b"");
    let dest_move = ingest::ingest_file(&src_move, &sb.inbox, false, Conflict::Rename)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::metadata(&dest_move).unwrap().len(), 0);
    assert!(!src_move.exists(), "move mode removes the source");
}

// ---------------------------------------------------------------------------
// Read-only source and destination.
// ---------------------------------------------------------------------------

/// A read-only inbox directory: the reservation fails, the error propagates and
/// the source is untouched.
#[cfg(unix)]
#[tokio::test]
async fn read_only_destination_fails_and_keeps_the_source() {
    use std::os::unix::fs::PermissionsExt;

    let sb = sandbox();
    let src = sb.src_dir.join("note.txt");
    write(&src, b"payload");

    std::fs::set_permissions(&sb.inbox, std::fs::Permissions::from_mode(0o555)).unwrap();
    let result = ingest::ingest_file(&src, &sb.inbox, true, Conflict::Rename).await;
    std::fs::set_permissions(&sb.inbox, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(result.is_err(), "a read-only inbox must fail the ingest");
    assert!(src.exists(), "the source must survive a failed ingest");
    assert_eq!(std::fs::read(&src).unwrap(), b"payload");
}

/// An unreadable source: the copy fails after the slot is reserved, the empty
/// reservation is removed and the source (still on disk) is untouched.
#[cfg(unix)]
#[tokio::test]
async fn unreadable_source_fails_and_leaves_no_reservation() {
    use std::os::unix::fs::PermissionsExt;

    let sb = sandbox();
    let src = sb.src_dir.join("locked.txt");
    write(&src, b"payload");
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o000)).unwrap();

    let result = ingest::ingest_file(&src, &sb.inbox, true, Conflict::Rename).await;
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o644)).unwrap();

    assert!(result.is_err(), "an unreadable source must fail the ingest");
    let leftovers: Vec<PathBuf> = read_tree(&sb.inbox)
        .into_iter()
        .filter(|(_, bytes)| bytes.is_empty())
        .map(|(path, _)| path)
        .collect();
    assert!(
        leftovers.is_empty(),
        "a failed copy must leave no empty reservation, found {leftovers:?}"
    );
}

// ---------------------------------------------------------------------------
// A source that disappears before the copy.
// ---------------------------------------------------------------------------

/// The source is gone by the time the copy runs: the ingest fails, the empty
/// reservation is cleaned up and nothing is left in the inbox.
#[tokio::test]
async fn source_deleted_before_copy_fails_cleanly() {
    let sb = sandbox();
    let src = sb.src_dir.join("ghost.txt");
    write(&src, b"payload");
    std::fs::remove_file(&src).unwrap();

    let result = ingest::ingest_file(&src, &sb.inbox, true, Conflict::Rename).await;

    assert!(result.is_err(), "a missing source must fail the ingest");
    let tree = read_tree(&sb.inbox);
    assert!(
        tree.values().all(|bytes| !bytes.is_empty()),
        "no empty reservation may be left, found {:?}",
        tree.keys().collect::<Vec<_>>()
    );
}

// ---------------------------------------------------------------------------
// A write that fails.
// ---------------------------------------------------------------------------

/// `copy_to` against a destination that cannot be opened for writing fails, and
/// the source is untouched.
#[cfg(unix)]
#[tokio::test]
async fn write_error_fails_and_keeps_the_source() {
    use std::os::unix::fs::PermissionsExt;

    let sb = sandbox();
    let src = sb.src_dir.join("note.txt");
    write(&src, b"payload");
    let dest = sb.inbox.join("note.txt");
    write(&dest, b"");
    std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o444)).unwrap();

    let result = ingest::copy_to(&src, &dest, |_done, _total| {}).await;
    std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o644)).unwrap();

    assert!(result.is_err(), "an unwritable destination must fail the copy");
    assert_eq!(std::fs::read(&src).unwrap(), b"payload", "the source must survive");
}
