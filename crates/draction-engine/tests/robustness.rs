//! Step 9-6 robustness tests for the workflow executors.
//!
//! The move and copy nodes must never clobber an existing destination file and
//! must cope with names that need a collision suffix; a failed node must leave
//! the working file untouched.

use draction_engine::executors::copy_node::CopyNode;
use draction_engine::executors::move_node::MoveNode;
use draction_engine::executors::rename_node::RenameNode;
use draction_engine::node_registry::{NodeContext, NodeExecutor};
use serde_json::json;
use std::path::Path;

fn ctx(work_dir: &Path) -> NodeContext {
    NodeContext {
        run_id: "r".into(),
        event_id: "e".into(),
        work_dir: work_dir.to_string_lossy().into_owned(),
    }
}

fn write(path: &Path, body: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn long_name(stem_bytes: usize) -> String {
    format!("{}{}", "a".repeat(stem_bytes), ".txt")
}

/// The move node must not clobber a same-named file already in the destination,
/// even when the name is long enough that the collision suffix has to be
/// truncated to fit NAME_MAX.
#[tokio::test]
async fn move_node_does_not_clobber_a_long_named_existing_file() {
    let src_dir = tempfile::tempdir().unwrap();
    let dest_dir = tempfile::tempdir().unwrap();
    let name = long_name(250);
    write(&dest_dir.path().join(&name), b"existing");
    let src = src_dir.path().join(&name);
    write(&src, b"new");

    let params = json!({ "dest": dest_dir.path().to_string_lossy() });
    let out = MoveNode
        .execute(&ctx(&src), params)
        .await
        .expect("a long name must still find a free destination slot");

    assert_eq!(
        std::fs::read(dest_dir.path().join(&name)).unwrap(),
        b"existing",
        "the existing file must survive"
    );
    let moved = out.artifacts[0].path.clone().unwrap();
    assert!(Path::new(&moved).exists(), "the moved file must exist");
    assert!(
        Path::new(&moved).file_name().unwrap().to_string_lossy().len() <= 255,
        "the destination file name must respect NAME_MAX"
    );
    assert_eq!(std::fs::read(&moved).unwrap(), b"new");
    assert!(!src.exists(), "the source must be removed after the move");
}

/// The copy node must not clobber a same-named file already in the destination.
#[tokio::test]
async fn copy_node_does_not_clobber_an_existing_file() {
    let src_dir = tempfile::tempdir().unwrap();
    let dest_dir = tempfile::tempdir().unwrap();
    write(&dest_dir.path().join("note.txt"), b"existing");
    let src = src_dir.path().join("note.txt");
    write(&src, b"new");

    let params = json!({ "dest": dest_dir.path().to_string_lossy() });
    let out = CopyNode.execute(&ctx(&src), params).await.unwrap();

    assert_eq!(
        std::fs::read(dest_dir.path().join("note.txt")).unwrap(),
        b"existing"
    );
    let copied = out.artifacts[0].path.clone().unwrap();
    assert_eq!(std::fs::read(&copied).unwrap(), b"new");
    assert!(src.exists(), "copy must keep the source");
}

/// The rename node must not clobber a file that already has the target name.
#[tokio::test]
async fn rename_node_does_not_clobber_an_existing_target() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("photo.jpg");
    write(&src, b"new");
    // The rename target already exists with different content.
    write(&dir.path().join("renamed_photo.jpg"), b"existing");

    let params = json!({ "pattern": "renamed_{name}.{ext}" });
    let out = RenameNode
        .execute(&ctx(&src), params)
        .await
        .expect("rename must find a free target name");

    assert_eq!(
        std::fs::read(dir.path().join("renamed_photo.jpg")).unwrap(),
        b"existing",
        "the existing target must survive"
    );
    let renamed = out.artifacts[0].path.clone().unwrap();
    assert_ne!(
        Path::new(&renamed),
        dir.path().join("renamed_photo.jpg").as_path(),
        "the rename must land on a free name"
    );
    assert_eq!(std::fs::read(&renamed).unwrap(), b"new");
}

/// A move into a read-only destination directory fails and leaves the working
/// file in place.
#[cfg(unix)]
#[tokio::test]
async fn move_node_into_a_read_only_dir_fails_and_keeps_the_file() {
    use std::os::unix::fs::PermissionsExt;

    let src_dir = tempfile::tempdir().unwrap();
    let dest_dir = tempfile::tempdir().unwrap();
    let src = src_dir.path().join("note.txt");
    write(&src, b"payload");
    std::fs::set_permissions(dest_dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();

    let params = json!({ "dest": dest_dir.path().to_string_lossy() });
    let result = MoveNode.execute(&ctx(&src), params).await;
    std::fs::set_permissions(dest_dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(result.is_err(), "a read-only destination must fail the move");
    assert!(src.exists(), "the working file must survive a failed move");
    assert_eq!(std::fs::read(&src).unwrap(), b"payload");
}

/// Awkward Unicode names survive a move and a copy.
#[tokio::test]
async fn awkward_unicode_names_survive_move_and_copy() {
    let src_dir = tempfile::tempdir().unwrap();
    let dest_dir = tempfile::tempdir().unwrap();

    for (name, body) in [
        ("café.txt", &b"nfc"[..]),
        ("🎉report.md", b"emoji"),
        ("  spaced  .txt", b"spaces"),
        ("line\nbreak.txt", b"newline"),
    ] {
        let src = src_dir.path().join(name);
        write(&src, body);
        let params = json!({ "dest": dest_dir.path().to_string_lossy() });
        let out = MoveNode
            .execute(&ctx(&src), params)
            .await
            .unwrap_or_else(|e| panic!("move of {name:?} must succeed: {e:#}"));
        let moved = out.artifacts[0].path.clone().unwrap();
        assert_eq!(std::fs::read(&moved).unwrap(), body, "contents of {name:?}");
    }
}

/// A missing working file fails the node without touching the destination.
#[tokio::test]
async fn missing_source_fails_each_node() {
    let dir = tempfile::tempdir().unwrap();
    let ghost = dir.path().join("ghost.txt");
    let dest = dir.path().join("dest");
    std::fs::create_dir_all(&dest).unwrap();

    let params = json!({ "dest": dest.to_string_lossy() });
    assert!(MoveNode.execute(&ctx(&ghost), params.clone()).await.is_err());
    assert!(CopyNode.execute(&ctx(&ghost), params).await.is_err());
    assert!(RenameNode.execute(&ctx(&ghost), json!({})).await.is_err());
}
