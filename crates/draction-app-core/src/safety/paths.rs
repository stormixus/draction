//! Path-scope resolution and comparison for the safety gate (step 7-1).
//!
//! A write target is allowed when it is inside (or equal to) one of the
//! resolved scopes. Comparison is component-wise (never a string prefix) and
//! exact, on paths whose nearest existing ancestor is canonicalized, so
//! symlinks, `..` and `/var` vs `/private/var` cannot escape a scope. A target
//! that cannot be resolved safely — a dangling symlink, a resolution error, or
//! a path that does not settle — is **not allowed**.

use draction_domain::settings::Settings;
use std::path::{Component, Path, PathBuf};

use crate::ingest;
use crate::store;
use crate::DractionRuntime;

/// How many resolution rounds a path may need before it is treated as
/// unresolvable. Real paths settle in two or three rounds; the limit only
/// catches pathological symlink chains.
const RESOLVE_LIMIT: usize = 8;

/// The resolved set of allowed write locations for one run.
#[derive(Clone)]
pub struct ScopeSet {
    scopes: Vec<PathBuf>,
}

impl ScopeSet {
    /// Build a scope set from already-resolved absolute paths. Test helper and
    /// the production path both funnel through here.
    pub fn new(scopes: Vec<PathBuf>) -> Self {
        Self { scopes }
    }

    /// True when `target` is inside (or equal to) one of the allowed scopes.
    pub fn contains(&self, target: &Path) -> bool {
        self.scopes.iter().any(|scope| self.is_inside(target, scope))
    }

    fn is_inside(&self, target: &Path, scope: &Path) -> bool {
        // An unresolvable target or scope is never allowed.
        let Some(t) = resolve_for_compare(target) else {
            return false;
        };
        let Some(s) = resolve_for_compare(scope) else {
            return false;
        };
        let t_comps: Vec<Component> = t.components().collect();
        let s_comps: Vec<Component> = s.components().collect();
        if t_comps.len() < s_comps.len() {
            return false;
        }
        s_comps
            .iter()
            .zip(t_comps.iter())
            .all(|(sc, tc)| components_equal(sc, tc))
    }
}

/// Exact component comparison. `canonicalize` already restored the real case of
/// every existing part, so a remaining case difference is either a real
/// difference (blocked) or in a part that does not exist yet (also blocked —
/// the safe side).
fn components_equal(a: &Component, b: &Component) -> bool {
    match (component_str(a), component_str(b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn component_str(c: &Component) -> Option<String> {
    match c {
        Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
        Component::RootDir => Some("/".to_string()),
        _ => None, // CurDir / ParentDir never survive normalization
    }
}

/// Resolve `path` for scope comparison, or `None` when it cannot be resolved
/// safely (which the caller treats as "not allowed").
///
/// The nearest existing ancestor is canonicalized and the remaining tail is
/// rejoined and normalized lexically. That lexical normalization can re-expose
/// a symlink hidden behind a `..` — the `<scope>/missing/../link/x` attack,
/// where `<scope>/link` points outside — so the whole resolution is repeated
/// until the path stops changing. A dangling symlink, any resolution error, or
/// exceeding [`RESOLVE_LIMIT`] rounds all yield `None`.
pub fn resolve_for_compare(path: &Path) -> Option<PathBuf> {
    let mut current = path.to_path_buf();
    for _ in 0..RESOLVE_LIMIT {
        // A path that canonicalizes in full is already resolved.
        if let Ok(c) = current.canonicalize() {
            return Some(c);
        }
        let anc = nearest_existing_ancestor(&current)?;
        let canon = anc.canonicalize().ok()?;
        let tail = current.strip_prefix(&anc).ok()?;
        let next = normalize_lexical(&canon.join(tail));
        if next == current {
            // Settled: the existing prefix is canonical and the tail is
            // lexical. Hand it back for the component comparison.
            return Some(next);
        }
        current = next;
    }
    None
}

/// The nearest existing ancestor of `path`, or `None` when there is none or a
/// dangling symlink blocks the way. A dangling symlink (`exists()` false but
/// `symlink_metadata()` ok) is an escape we cannot resolve, so it is not
/// allowed.
fn nearest_existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut anc = path.to_path_buf();
    loop {
        if anc.exists() {
            return Some(anc);
        }
        if anc.symlink_metadata().is_ok() {
            return None; // dangling symlink
        }
        anc = anc.parent()?.to_path_buf();
    }
}

/// Resolve `.` and `..` components lexically (no filesystem access). A `..`
/// at the root is a no-op so the path never climbs above `/`.
pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut comps: Vec<Component> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                let last_is_root = comps
                    .last()
                    .map(|c| matches!(c, Component::RootDir))
                    .unwrap_or(false);
                if !last_is_root && !comps.is_empty() {
                    comps.pop();
                }
            }
            other => comps.push(other),
        }
    }
    let mut result = PathBuf::new();
    for c in &comps {
        result.push(c.as_os_str());
    }
    result
}

/// Resolve the allowed scopes for one run: the active Inbox root (always
/// allowed) plus every absolute, non-empty `allowed_path_scopes` entry,
/// expanded against the base dir. Relative scopes are ignored.
pub async fn build_scope_set(runtime: &DractionRuntime, settings: &Settings) -> ScopeSet {
    let inbox_root = ingest::resolve_inbox_root(runtime, settings).await;
    let mut scopes = vec![inbox_root];
    for scope in &settings.allowed_path_scopes {
        let trimmed = scope.trim();
        if trimmed.is_empty() {
            continue;
        }
        let expanded = store::expand_path(&runtime.base_dir, trimmed);
        if !expanded.is_absolute() {
            continue;
        }
        scopes.push(expanded);
    }
    ScopeSet::new(scopes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(paths: &[&Path]) -> ScopeSet {
        ScopeSet::new(paths.iter().map(|p| p.to_path_buf()).collect())
    }

    #[test]
    fn a_folder_is_inside_itself_and_its_subfolders() {
        let dir = tempfile::tempdir().unwrap();
        let scope = dir.path().join("Work");
        std::fs::create_dir(&scope).unwrap();
        let scopes = set(&[scope.as_path()]);

        assert!(scopes.contains(&scope), "a scope contains itself");
        assert!(
            scopes.contains(&scope.join("sub").join("file.txt")),
            "a nested target is inside the scope"
        );
        assert!(
            !scopes.contains(&dir.path().join("sibling")),
            "a sibling folder is not inside the scope"
        );
    }

    #[test]
    fn a_string_prefix_is_not_a_path_scope() {
        // ~/Draction/Workshop is NOT inside ~/Draction/Work.
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("Work");
        let workshop = dir.path().join("Workshop");
        std::fs::create_dir(&work).unwrap();
        std::fs::create_dir(&workshop).unwrap();
        let scopes = set(&[work.as_path()]);

        assert!(
            !scopes.contains(&workshop.join("file.txt")),
            "Workshop must not match the Work scope"
        );
        assert!(
            !scopes.contains(&work.with_file_name("Workbook")),
            "a longer sibling name must not match"
        );
    }

    #[test]
    fn a_dot_dot_escape_is_blocked() {
        let dir = tempfile::tempdir().unwrap();
        let scope = dir.path().join("Work");
        std::fs::create_dir(&scope).unwrap();
        let outside = dir.path().join("secret.txt");
        std::fs::write(&outside, b"x").unwrap();
        let scopes = set(&[scope.as_path()]);

        // <scope>/../secret.txt resolves to <dir>/secret.txt, outside the scope.
        let escape = scope.join("..").join("secret.txt");
        assert!(!scopes.contains(&escape), ".. must not escape the scope");
        assert!(scopes.contains(&scope.join("ok.txt")));
    }

    #[test]
    fn a_symlink_escape_is_blocked() {
        let dir = tempfile::tempdir().unwrap();
        let scope = dir.path().join("Work");
        let outside = dir.path().join("Outside");
        std::fs::create_dir(&scope).unwrap();
        std::fs::create_dir(&outside).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, scope.join("escape")).unwrap();
        let scopes = set(&[scope.as_path()]);

        #[cfg(unix)]
        {
            // The symlink points outside; the target resolves through it.
            assert!(
                !scopes.contains(&scope.join("escape").join("file.txt")),
                "a symlink out of the scope must not be allowed"
            );
        }
    }

    /// The step 7-1b attack: a `..` in the middle hides a symlink that only
    /// appears after lexical normalization. `<scope>/missing/../link/x`
    /// normalizes to `<scope>/link/x`, and `<scope>/link` points outside, so
    /// the write would land outside the scope even though the raw path looks
    /// inside. Resolution must repeat until the symlink is resolved.
    #[cfg(unix)]
    #[test]
    fn a_dot_dot_hiding_a_symlink_is_blocked() {
        let dir = tempfile::tempdir().unwrap();
        let scope = dir.path().join("Work");
        let outside = dir.path().join("Outside");
        std::fs::create_dir(&scope).unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, scope.join("link")).unwrap();
        let scopes = set(&[scope.as_path()]);

        // `missing` does not exist, so the raw path cannot canonicalize; the
        // `..` cancels lexically and exposes `link`.
        let attack = scope.join("missing").join("..").join("link").join("x");
        assert!(
            !scopes.contains(&attack),
            "a symlink exposed by .. normalization must not be allowed"
        );
    }

    /// A dangling symlink inside the scope is an unresolvable escape and must
    /// be treated as not allowed.
    #[cfg(unix)]
    #[test]
    fn a_dangling_symlink_is_not_allowed() {
        let dir = tempfile::tempdir().unwrap();
        let scope = dir.path().join("Work");
        std::fs::create_dir(&scope).unwrap();
        let ghost = dir.path().join("Ghost"); // target that is never created
        std::os::unix::fs::symlink(&ghost, scope.join("dangle")).unwrap();
        let scopes = set(&[scope.as_path()]);

        assert!(
            resolve_for_compare(&scope.join("dangle")).is_none(),
            "a dangling symlink must not resolve"
        );
        assert!(
            !scopes.contains(&scope.join("dangle").join("file.txt")),
            "a write through a dangling symlink must not be allowed"
        );
    }

    /// A path that cannot be resolved yields `None` (not allowed) rather than
    /// the raw path the old implementation returned. A relative path with no
    /// existing ancestor climbs above the root during the walk and cannot be
    /// resolved.
    #[test]
    fn an_unresolvable_path_is_none() {
        let p = Path::new(".draction-no-such-dir-xyz")
            .join("sub")
            .join("x");
        assert!(
            resolve_for_compare(&p).is_none(),
            "an unresolvable path must be None, not the raw path"
        );
    }

    #[test]
    fn an_empty_scope_list_contains_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let scopes = set(&[]);
        assert!(!scopes.contains(&dir.path().join("anything")));
    }

    #[test]
    fn normalize_lexical_cancels_dot_dot_and_stays_at_root() {
        assert_eq!(
            normalize_lexical(Path::new("/a/b/../c")),
            PathBuf::from("/a/c")
        );
        assert_eq!(
            normalize_lexical(Path::new("/a/../../b")),
            PathBuf::from("/b"),
            ".. above the root stays at the root"
        );
        assert_eq!(
            normalize_lexical(Path::new("/a/./b")),
            PathBuf::from("/a/b")
        );
    }

    /// `canonicalize` returns the real on-disk case of an existing part, so a
    /// target that differs only in case still resolves to the scope. This test
    /// is skipped on case-sensitive volumes, where the flipped name is a
    /// different (missing) path.
    #[test]
    fn canonicalize_restores_the_real_case_of_existing_parts() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("Work");
        std::fs::create_dir(&real).unwrap();

        let flipped = dir.path().join("wORK");
        if !flipped.exists() {
            // Case-sensitive volume: nothing to canonicalize, skip.
            return;
        }
        // Case-insensitive volume: canonicalize must return the real case.
        let canon = std::fs::canonicalize(&flipped).unwrap();
        assert_eq!(canon, std::fs::canonicalize(&real).unwrap());
        assert!(
            canon.to_string_lossy().ends_with("Work"),
            "canonicalize must return the real case, got {}",
            canon.display()
        );
    }

    /// A scope target whose not-yet-existing tail differs only in case from
    /// the scope is blocked: exact component comparison cannot fold the case,
    /// which is the safe side.
    #[test]
    fn case_difference_in_a_missing_part_is_blocked() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Work")).unwrap();
        let scope = dir.path().join("Work").join("New"); // does not exist
        let target = dir.path().join("Work").join("new").join("file.txt");

        let scopes = set(&[scope.as_path()]);
        assert!(
            !scopes.contains(&target),
            "a case difference in a missing part must be blocked"
        );
    }
}
