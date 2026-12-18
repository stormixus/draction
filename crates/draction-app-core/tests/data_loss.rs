//! Data-loss regression tests for the core.
//!
//! 1. Undo restore must not clobber a file that reappeared at the original path.
//! 2. Ingest of a file that is already at the destination must keep it.
//! 3. Concurrent ingest of same-named files must never lose a file.
//! 4. Move/copy workflow nodes must never overwrite an existing destination file.

use draction_app_core::DractionRuntime;
use std::path::{Path, PathBuf};

/// Collect every regular file under `root`, mapped to its contents.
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

/// A runtime against a fresh temp dir kept alive for the test's duration.
async fn fresh_runtime(name: &str) -> (tempfile::TempDir, DractionRuntime) {
    let dir = tempfile::TempDir::with_prefix(format!("draction-test-{name}")).expect("tempdir");
    let runtime = DractionRuntime::bootstrap_with_base(dir.path().to_path_buf())
        .await
        .expect("bootstrap");
    (dir, runtime)
}

fn set_settings(runtime: &DractionRuntime, json: serde_json::Value) {
    let mut settings: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(runtime.base_dir.join("settings.json")).unwrap())
            .unwrap();
    for (key, value) in json.as_object().unwrap() {
        settings[key] = value.clone();
    }
    std::fs::write(runtime.base_dir.join("settings.json"), settings.to_string()).unwrap();
}

#[tokio::test]
async fn undo_restore_does_not_clobber_a_file_that_reappeared_at_the_original_path() {
    let base = tempfile::tempdir().unwrap();

    // The moved file rests in the inbox, waiting to be restored.
    let inbox = base.path().join("inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let moved = inbox.join("file.txt");
    std::fs::write(&moved, b"payload").unwrap();

    // Meanwhile a brand-new file took the original location.
    let original = base.path().join("nested").join("file.txt");
    std::fs::create_dir_all(original.parent().unwrap()).unwrap();
    std::fs::write(&original, b"unrelated").unwrap();

    // Drive the real undo path through a runtime based on the same temp dir.
    let runtime = DractionRuntime::bootstrap_with_base(base.path().to_path_buf())
        .await
        .unwrap();
    {
        let mut stack = runtime.undo_stack.lock().unwrap();
        stack.push(draction_inbox::undo::UndoEntry {
            event_id: "evt_x".to_string(),
            src_path: original.to_string_lossy().to_string(),
            dst_path: moved.to_string_lossy().to_string(),
            is_copy: false,
            created_at: chrono::Utc::now(),
        });
    }

    let result = runtime.undo_event("evt_x").await.unwrap();

    // The unrelated file must still be untouched.
    assert_eq!(
        std::fs::read(&original).unwrap(),
        b"unrelated",
        "undo must not overwrite the file at the original path"
    );
    // The restored file must live next to it under a free name.
    assert!(result.restored);
    assert_ne!(
        Path::new(&result.path),
        original.as_path(),
        "the returned path must differ from the occupied original path"
    );
    assert_eq!(std::fs::read(&result.path).unwrap(), b"payload");
    assert!(!moved.exists(), "the inbox copy must be consumed");
}

#[tokio::test]
async fn ingest_of_a_file_already_at_the_destination_keeps_it() {
    let (_dir, runtime) = fresh_runtime("same-file").await;

    // Drop a file that already lives in the inbox (e.g. re-dropped from Inbox).
    let inbox = runtime
        .expand_path("~/Draction/Inbox")
        .join(chrono::Utc::now().format("%Y-%m-%d").to_string());
    std::fs::create_dir_all(&inbox).unwrap();
    let src = inbox.join("keep-me.txt");
    std::fs::write(&src, b"do not truncate me").unwrap();

    // Overwrite policy: source and destination canonicalize to the same file.
    set_settings(
        &runtime,
        serde_json::json!({
            "conflict_resolution": "overwrite",
            "delete_source_after_ingest": true,
        }),
    );

    let results = runtime
        .ingest_paths(vec![src.clone()], None)
        .await
        .unwrap();

    assert_eq!(results.len(), 1, "the file must be processed");
    assert!(
        src.exists(),
        "the file at the destination must survive; result: {:?}",
        results[0]
    );
    assert_eq!(std::fs::read(&src).unwrap(), b"do not truncate me");
}

#[tokio::test]
async fn twenty_same_named_files_in_one_ingest_all_survive_to_documents() {
    let (_dir, runtime) = fresh_runtime("twenty-same-name").await;

    // Overwrite + delete-source: the nastiest combination.
    set_settings(
        &runtime,
        serde_json::json!({
            "conflict_resolution": "overwrite",
            "delete_source_after_ingest": true,
        }),
    );

    let mut source_dirs = Vec::new();
    let mut paths = Vec::new();
    for i in 0..20u32 {
        let dir = tempfile::TempDir::with_prefix(format!("draction-src-{i}")).unwrap();
        let file = dir.path().join("same-name.txt");
        std::fs::write(&file, format!("content-{i:02}").as_bytes()).unwrap();
        paths.push(file);
        source_dirs.push(dir);
    }

    let results = runtime.ingest_paths(paths, None).await.unwrap();
    assert_eq!(results.len(), 20, "every file must be ingested");
    drop(source_dirs);

    // Every distinct content must exist somewhere under the base dir.
    let mut found = std::collections::BTreeMap::<Vec<u8>, usize>::new();
    for (_, bytes) in read_tree(&runtime.base_dir) {
        *found.entry(bytes).or_insert(0) += 1;
    }
    for i in 0..20u32 {
        let content = format!("content-{i:02}").into_bytes();
        assert_eq!(
            found.get(&content).copied().unwrap_or(0),
            1,
            "content {i:02} must exist exactly once"
        );
    }

    // The default rules moved every text file into Documents.
    let documents = runtime.expand_path("~/Draction/Documents");
    assert!(documents.is_dir(), "default rules must have created Documents");
    let moved = read_tree(&documents);
    assert_eq!(moved.len(), 20, "all 20 files must be in Documents");
}

/// Step 6-2: the same 20-same-name batch through a custom `inbox_location`.
#[tokio::test]
async fn twenty_same_named_files_with_a_custom_inbox_location_all_survive() {
    let (_dir, runtime) = fresh_runtime("twenty-same-name-custom").await;

    let custom = tempfile::TempDir::with_prefix("draction-custom-inbox").unwrap();
    let custom_inbox = custom.path().join("inbox");

    set_settings(
        &runtime,
        serde_json::json!({
            "inbox_location": custom_inbox.to_string_lossy(),
            "conflict_resolution": "overwrite",
            "delete_source_after_ingest": true,
        }),
    );

    let mut source_dirs = Vec::new();
    let mut paths = Vec::new();
    for i in 0..20u32 {
        let dir = tempfile::TempDir::with_prefix(format!("draction-src-{i}")).unwrap();
        let file = dir.path().join("same-name.txt");
        std::fs::write(&file, format!("content-{i:02}").as_bytes()).unwrap();
        paths.push(file);
        source_dirs.push(dir);
    }

    let results = runtime.ingest_paths(paths, None).await.unwrap();
    assert_eq!(results.len(), 20, "every file must be ingested");
    drop(source_dirs);

    // Every distinct content must exist exactly once under the base dir.
    let mut found = std::collections::BTreeMap::<Vec<u8>, usize>::new();
    for (_, bytes) in read_tree(&runtime.base_dir) {
        *found.entry(bytes).or_insert(0) += 1;
    }
    for i in 0..20u32 {
        let content = format!("content-{i:02}").into_bytes();
        assert_eq!(
            found.get(&content).copied().unwrap_or(0),
            1,
            "content {i:02} must exist exactly once"
        );
    }

    // The default rules moved every text file into Documents.
    let documents = runtime.expand_path("~/Draction/Documents");
    let moved = read_tree(&documents);
    assert_eq!(moved.len(), 20, "all 20 files must be in Documents");
}
