//! Path-scope resolution and comparison for the safety gate (step 7-1b).
//!
//! A write target is allowed when it is inside (or equal to) one of the
//! resolved scopes. Comparison is component-wise (never a string prefix), on
//! paths whose nearest existing ancestor is canonicalized, so symlinks, `..`,
//! `/var` vs `/private/var` and case differences on case-insensitive volumes
//! cannot escape a scope.

use draction_domain::settings::Settings;
use std::path::{Component, Path, PathBuf};

use crate::ingest;
use crate::store;
use crate::DractionRuntime;

/// The resolved set of allowed write locations for one run.
#[derive(Clone)]
pub struct ScopeSet {
    scopes: Vec<PathBuf>,
    case_insensitive: bool,
}

impl ScopeSet {
    /// Build a scope set from already-resolved absolute paths. Test helper and
    /// the production path both funnel through here.
    pub fn new(scopes: Vec<PathBuf>, case_insensitive: bool) -> Self {
        Self { scopes, case_insensitive }
    }

    /// True when `target` is inside (or equal to) one of the allowed scopes.
    pub fn contains(&self, target: &Path) -> bool {
        self.scopes.iter().any(|scope| self.is_inside(target, scope))
    }

    fn is_inside(&self, target: &Path, scope: &Path) -> bool {
        let t = resolve_for_compare(target);
        let s = resolve_for_compare(scope);
        let t_comps: Vec<Component> = t.components().collect();
        let s_comps: Vec<Component> = s.components().collect();
        if t_comps.len() < s_comps.len() {
            return false;
        }
        s_comps
            .iter()
            .zip(t_comps.iter())
            .all(|(sc, tc)| self.components_equal(sc, tc))
    }

    fn components_equal(&self, a: &Component, b: &Component) -> bool {
        match (component_str(a), component_str(b)) {
            (Some(a), Some(b)) => {
                if self.case_insensitive {
                    a.to_lowercase() == b.to_lowercase()
                } else {
                    a == b
                }
            }
            _ => false,
        }
    }
}

fn component_str(c: &Component) -> Option<String> {
    match c {
        Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
        Component::RootDir => Some("/".to_string()),
        _ => None, // CurDir / ParentDir never survive normalization
    }
}

/// Canonicalize the nearest existing ancestor of `path` and rejoin the
/// remaining components, so symlinks, `..`, `/var` vs `/private/var` and case
/// differences on case-insensitive volumes are resolved before comparison.
pub fn resolve_for_compare(path: &Path) -> PathBuf {
    if let Ok(c) = path.canonicalize() {
        return c;
    }
    // Walk up to the nearest existing ancestor.
    let mut anc = path;
    while !anc.exists() {
        match anc.parent() {
            Some(p) => anc = p,
            None => return path.to_path_buf(),
        }
    }
    match anc.canonicalize() {
        Ok(canon) => match path.strip_prefix(anc) {
            Ok(tail) => normalize_lexical(&canon.join(tail)),
            Err(_) => path.to_path_buf(),
        },
        Err(_) => path.to_path_buf(),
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

/// True when newly created files in `dir` are visible under a differently
/// cased name (a case-insensitive volume, the macOS default).
fn volume_is_case_insensitive(dir: &Path) -> bool {
    let name = format!(".draction-case-probe-{}", uuid::Uuid::new_v4().simple());
    let probe = dir.join(&name);
    match std::fs::OpenOptions::new().create_new(true).write(true).open(&probe) {
        Ok(_) => {
            let flipped: String = name
                .chars()
                .map(|c| {
                    if c.is_lowercase() {
                        c.to_uppercase().next().unwrap_or(c)
                    } else {
                        c.to_lowercase().next().unwrap_or(c)
                    }
                })
                .collect();
            let visible = dir.join(flipped).exists();
            let _ = std::fs::remove_file(&probe);
            visible
        }
        Err(_) => false,
    }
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
    let case_insensitive = volume_is_case_insensitive(&runtime.base_dir);
    ScopeSet::new(scopes, case_insensitive)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(paths: &[&Path]) -> ScopeSet {
        ScopeSet::new(paths.iter().map(|p| p.to_path_buf()).collect(), false)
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

    #[test]
    fn case_insensitive_comparison_folds_case() {
        // The flag only matters for components canonicalize cannot resolve
        // (a not-yet-existing tail), so compare a scope and a target whose
        // missing tails differ only in case.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Work")).unwrap();
        let scope = dir.path().join("Work").join("New");
        let target = dir.path().join("Work").join("new").join("file.txt");

        let ci = ScopeSet::new(vec![scope.clone()], true);
        let cs = ScopeSet::new(vec![scope], false);

        assert!(
            ci.contains(&target),
            "a case-insensitive volume folds the case difference"
        );
        assert!(
            !cs.contains(&target),
            "a case-sensitive volume keeps New and new apart"
        );
    }
}