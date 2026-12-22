//! Launch at login: the macOS LaunchAgent plist (step 5, item 5).
//!
//! Flipping the General pane's switch writes or removes a LaunchAgent plist
//! that tells `launchd` to run the app at login. The plist lives in a
//! directory passed as a parameter, so the tests run against a temp directory
//! and never register a login item on the machine. `launchctl` is never run:
//! `launchd` picks the plist up on the next login (or immediately for a
//! reload the user triggers themselves).

/// The LaunchAgent label, per the step-5 spec.
pub const LABEL: &str = "com.draction.native";

/// The plist file name under the LaunchAgents directory.
pub const PLIST_FILE: &str = "com.draction.native.plist";

/// Write or remove the login-item plist.
///
/// `enabled` writes the plist (label [`LABEL`], `ProgramArguments` with `exe`,
/// `RunAtLoad` true) into `dir`; `false` removes it. Removing a plist that is
/// not there is not an error.
pub fn set(enabled: bool, exe: &std::path::Path, dir: &std::path::Path) -> Result<(), String> {
    let plist = dir.join(PLIST_FILE);
    if !enabled {
        return match std::fs::remove_file(&plist) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        };
    }

    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(&plist, render_plist(exe)).map_err(|e| e.to_string())
}

/// The UI entry point: the current executable and `~/Library/LaunchAgents`.
///
/// Only macOS has a LaunchAgent; every other platform reports the failure so
/// the caller reverts the switch and shows the error.
pub fn apply(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let home = dirs::home_dir().ok_or("cannot find the home directory")?;
        set(enabled, &exe, &home.join("Library").join("LaunchAgents"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = enabled;
        Err("launch at login is only supported on macOS".to_string())
    }
}

/// The plist XML: label, program arguments and `RunAtLoad`.
fn render_plist(exe: &std::path::Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#,
        exe = escape_xml(&exe.to_string_lossy()),
    )
}

/// Escape the five XML special characters in `text`.
fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The written plist carries the label, the executable and `RunAtLoad`.
    #[test]
    fn the_plist_carries_the_label_the_exe_and_run_at_load() {
        let dir = tempfile::tempdir().expect("a temp directory");
        let exe = std::path::Path::new("/Applications/Draction.app/Contents/MacOS/draction");

        set(true, exe, dir.path()).expect("the plist is written");

        let content =
            std::fs::read_to_string(dir.path().join(PLIST_FILE)).expect("the plist exists");
        assert!(content.contains("<string>com.draction.native</string>"));
        assert!(content.contains(&format!("<string>{}</string>", exe.display())));
        assert!(content.contains("<key>RunAtLoad</key>"));
        assert!(content.contains("<true/>"));
    }

    /// A path with XML special characters is escaped, so the plist stays
    /// well-formed.
    #[test]
    fn the_exe_path_is_xml_escaped() {
        let dir = tempfile::tempdir().expect("a temp directory");
        let exe = std::path::Path::new("/Users/test/App & Co/'s <app>/draction");

        set(true, exe, dir.path()).expect("the plist is written");

        let content =
            std::fs::read_to_string(dir.path().join(PLIST_FILE)).expect("the plist exists");
        assert!(content.contains("App &amp; Co/&apos;s &lt;app&gt;/draction"));
        assert!(
            !content.contains("App & Co/'s <app>"),
            "the raw path must not appear"
        );
    }

    /// Disabling removes the plist; removing a missing one is not an error.
    #[test]
    fn disabling_removes_the_plist_and_tolerates_a_missing_one() {
        let dir = tempfile::tempdir().expect("a temp directory");
        let exe = std::path::Path::new("/usr/bin/draction");

        set(true, exe, dir.path()).expect("the plist is written");
        assert!(dir.path().join(PLIST_FILE).exists());

        set(false, exe, dir.path()).expect("the plist is removed");
        assert!(!dir.path().join(PLIST_FILE).exists());

        // Removing again: the file is gone, which is not an error.
        set(false, exe, dir.path()).expect("removing a missing plist is fine");
    }

    /// The escape helper covers all five XML special characters.
    #[test]
    fn escape_xml_covers_the_five_special_characters() {
        assert_eq!(
            escape_xml(r#"&<>"'"#),
            "&amp;&lt;&gt;&quot;&apos;"
        );
        assert_eq!(escape_xml("plain"), "plain");
    }
}
