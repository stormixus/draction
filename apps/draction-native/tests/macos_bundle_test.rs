//! The macOS bundle check (step 9-3): runs `scripts/build_macos_app.sh` against
//! the debug binary and validates the bundle it writes — plist lint, the
//! plist keys, the executable and the icon. macOS only: the script uses sips,
//! iconutil and plutil.
//!
//! The bundle this test writes carries the debug binary, the fast stand-in; a
//! user-facing bundle comes from running the script without `--binary`.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

/// The repo root: the manifest sits two levels below it.
fn repo_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(Path::parent)
        .expect("the manifest sits two levels below the repo root")
        .to_path_buf()
}

/// The command's stdout, failing the test with stderr when it errors.
fn stdout_of(cmd: &mut Command, what: &str) -> Vec<u8> {
    let out = cmd.output().unwrap_or_else(|e| panic!("could not run {what}: {e}"));
    if !out.status.success() {
        panic!(
            "{what} failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    }
    out.stdout
}

/// The `[package]` version of the native manifest.
fn manifest_version(root: &Path) -> String {
    let text = std::fs::read_to_string(root.join("apps/draction-native/Cargo.toml"))
        .expect("the native manifest");
    let mut in_package = false;
    for line in text.lines() {
        if line.starts_with('[') {
            in_package = line.starts_with("[package]");
            continue;
        }
        if in_package && line.starts_with("version = \"") {
            return line
                .trim_start_matches("version = \"")
                .trim_end_matches('"')
                .to_string();
        }
    }
    panic!("no version in the [package] section");
}

/// The Tauri app's bundle identifier, read from its config (read-only).
fn tauri_identifier(root: &Path) -> String {
    let text = std::fs::read_to_string(root.join("apps/draction-desktop/src-tauri/tauri.conf.json"))
        .expect("the Tauri config");
    let key = "\"identifier\"";
    let i = text.find(key).expect("the Tauri config has an identifier");
    let rest = &text[i + key.len()..];
    let open = rest.find('"').expect("the identifier is a string");
    let value = &rest[open + 1..];
    let close = value.find('"').expect("the identifier string is closed");
    value[..close].to_string()
}

#[test]
fn the_script_writes_a_valid_unsigned_app_bundle() {
    let root = repo_root();
    let script = root.join("scripts/build_macos_app.sh");
    assert!(script.is_file(), "the build script is missing");

    // The debug binary is the fast stand-in for the release one.
    let status = Command::new("cargo")
        .args(["build", "-p", "draction-native", "--quiet"])
        .current_dir(&root)
        .status()
        .expect("cargo build");
    assert!(status.success(), "cargo build -p draction-native failed");
    let bin = root.join("target/debug/draction-native");
    assert!(bin.is_file(), "the debug binary is missing");

    let app = root.join("target/bundle/Draction.app");
    let _ = std::fs::remove_dir_all(&app);
    let out = Command::new("sh")
        .arg(&script)
        .args(["--skip-build", "--binary"])
        .arg(&bin)
        .current_dir(&root)
        .output()
        .expect("the script runs");
    assert!(
        out.status.success(),
        "the script failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // The plist lints.
    let plist = app.join("Contents/Info.plist");
    assert!(plist.is_file(), "the Info.plist is missing");
    stdout_of(Command::new("plutil").arg("-lint").arg(&plist), "plutil -lint");

    // The plist keys.
    let json = stdout_of(
        Command::new("plutil")
            .args(["-convert", "json", "-o", "-"])
            .arg(&plist),
        "plutil -convert json",
    );
    let info: serde_json::Value =
        serde_json::from_slice(&json).expect("the plist converts to JSON");

    let version = manifest_version(&root);
    assert_eq!(info["CFBundleIdentifier"], "com.draction.native");
    assert_ne!(info["CFBundleIdentifier"], tauri_identifier(&root));
    assert_eq!(info["CFBundleExecutable"], "Draction");
    assert_eq!(info["CFBundleShortVersionString"], version);
    assert_eq!(info["CFBundleVersion"], version);
    assert_eq!(info["LSMinimumSystemVersion"], "13.0");
    assert_eq!(info["NSHighResolutionCapable"], true);
    // The app is a regular windowed app (main window, Dock reopen, app menu),
    // so LSUIElement must stay unset.
    assert!(info.get("LSUIElement").is_none());
    // No usage descriptions: the app touches no TCC-protected resource.
    for key in info.as_object().expect("the plist is a dict").keys() {
        assert!(
            !key.ends_with("UsageDescription"),
            "unexpected usage description {key}"
        );
    }

    // The executable and the icon.
    assert!(app.join("Contents/MacOS/Draction").is_file());
    assert_eq!(info["CFBundleIconFile"], "Draction");
    let icns = std::fs::read(app.join("Contents/Resources/Draction.icns"))
        .expect("the icon exists");
    assert_eq!(&icns[..4], b"icns");
}