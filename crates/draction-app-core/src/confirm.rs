//! Confirm-before-run (step 7-2).
//!
//! Two situations need the user's explicit approval before anything happens:
//! 1. **system_folders** — a run that writes to, or removes files from, a
//!    system folder (outside the user's home folder and outside the base dir,
//!    or inside `~/Library`) needs a confirmation after the step 7-1 scope
//!    check passed.
//! 2. **batch_ingest** — one ingest call with more than [`BATCH_INGEST_THRESHOLD`]
//!    files needs ONE confirmation before the first file is copied or moved.
//!
//! The runtime keeps a list of pending confirmations, emits
//! `CONFIRMATION_REQUIRED` / `CONFIRMATION_RESOLVED` on the event bus and
//! offers [`DractionRuntime::pending_confirmations`] and
//! [`DractionRuntime::resolve_confirmation`]. A frontend must register that it
//! can ask ([`DractionRuntime::enable_confirmations`]); without that the action
//! is refused at once. A confirmation with no answer within
//! [`CONFIRMATION_TIMEOUT`] is declined. Nothing ever runs unconfirmed.

use anyhow::Result;
use draction_domain::workflow::Workflow;
use draction_engine::node_registry::NodeContext;
use draction_events::Envelope;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use crate::safety::resolve_for_compare;
use crate::DractionRuntime;

/// How long a confirmation waits for an answer before it is declined.
pub const CONFIRMATION_TIMEOUT: Duration = Duration::from_secs(300);

/// The event emitted when a confirmation is asked.
pub const CONFIRMATION_REQUIRED_EVENT: &str = "CONFIRMATION_REQUIRED";
/// The event emitted when a confirmation is answered, declined or timed out.
pub const CONFIRMATION_RESOLVED_EVENT: &str = "CONFIRMATION_RESOLVED";

/// The error code of a run whose confirmation was declined or timed out.
pub const CONFIRMATION_DECLINED_CODE: &str = "CONFIRMATION_DECLINED";
/// The error code of a run whose confirmation could not be asked (no frontend).
pub const CONFIRMATION_UNAVAILABLE_CODE: &str = "CONFIRMATION_UNAVAILABLE";

/// The `require_confirmation_for` key for system-folder runs.
pub const SYSTEM_FOLDERS_KEY: &str = "system_folders";
/// The `require_confirmation_for` key for large batch ingests.
pub const BATCH_INGEST_KEY: &str = "batch_ingest";

/// An ingest call with more than this many files needs one confirmation.
pub const BATCH_INGEST_THRESHOLD: usize = 100;

/// What a confirmation is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmationKind {
    /// A run that touches a system folder.
    SystemFolders,
    /// An ingest batch over [`BATCH_INGEST_THRESHOLD`] files.
    BatchIngest,
}

impl ConfirmationKind {
    /// The stable wire name (`system_folders` / `batch_ingest`).
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SystemFolders => SYSTEM_FOLDERS_KEY,
            Self::BatchIngest => BATCH_INGEST_KEY,
        }
    }

    /// The `require_confirmation_for` key that enables this confirmation.
    pub fn setting_key(&self) -> &'static str {
        self.as_str()
    }
}

/// One pending confirmation, as the frontend sees it.
///
/// camelCase so the `CONFIRMATION_REQUIRED` event payload (which the core
/// builds with `ruleName`/`fileCount`) deserializes into it directly.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingConfirmation {
    /// Stable id, the target of [`DractionRuntime::resolve_confirmation`].
    pub id: String,
    /// What is being confirmed.
    pub kind: ConfirmationKind,
    /// The rule that triggered it, for `system_folders`.
    pub rule_name: Option<String>,
    /// The system-folder paths involved, for `system_folders`.
    pub paths: Vec<String>,
    /// The file count, for `batch_ingest`.
    pub file_count: Option<usize>,
}

/// The outcome of asking for a confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmationOutcome {
    /// The user approved.
    Approved,
    /// The user declined, or no answer arrived within [`CONFIRMATION_TIMEOUT`].
    Declined,
    /// No frontend is registered to ask, so the action is refused at once.
    Unavailable,
}

/// The structured refusal `ingest_paths` returns when a batch confirmation was
/// declined, timed out or unavailable. The UI localizes from the fields, not
/// from the message. A timeout counts as declined (the task groups them); the
/// `CONFIRMATION_RESOLVED` event carries `timedOut` for the frontend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmationRefused {
    /// Which confirmation was refused.
    pub kind: ConfirmationKind,
    /// [`CONFIRMATION_DECLINED_CODE`] or [`CONFIRMATION_UNAVAILABLE_CODE`].
    pub code: &'static str,
    /// The file count, for `batch_ingest`.
    pub file_count: Option<usize>,
    /// The system-folder paths, for `system_folders`.
    pub paths: Vec<String>,
}

impl fmt::Display for ConfirmationRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ConfirmationKind::BatchIngest => {
                let count = self.file_count.unwrap_or(0);
                if self.code == CONFIRMATION_UNAVAILABLE_CODE {
                    write!(
                        f,
                        "Batch ingest of {count} files needs confirmation, but this client \
                         cannot ask. Turn off '{key}' in Settings > Safety or use a client \
                         that can confirm.",
                        key = BATCH_INGEST_KEY
                    )
                } else {
                    write!(f, "Batch ingest of {count} files was declined.")
                }
            }
            ConfirmationKind::SystemFolders => {
                if self.code == CONFIRMATION_UNAVAILABLE_CODE {
                    write!(
                        f,
                        "The run touches a system folder and needs confirmation, but this \
                         client cannot ask. Turn off '{key}' in Settings > Safety or use a \
                         client that can confirm.",
                        key = SYSTEM_FOLDERS_KEY
                    )
                } else {
                    write!(f, "The confirmation for the system-folder run was declined.")
                }
            }
        }
    }
}

impl std::error::Error for ConfirmationRefused {}

/// The error payload of a run whose system-folder confirmation was declined or
/// unavailable. The UI localizes the reason from `code`/`kind`/`subject`; the
/// `message` is the English fallback. `retryable` is false: a declined run is
/// never auto-retried.
pub fn declined_payload(code: &'static str, paths: &[String]) -> serde_json::Value {
    let joined = paths.join(", ");
    let message = if code == CONFIRMATION_UNAVAILABLE_CODE {
        format!(
            "The run would touch a system folder ({joined}), but this client cannot ask for \
             confirmation. Turn off '{SYSTEM_FOLDERS_KEY}' in Settings > Safety."
        )
    } else {
        format!(
            "The confirmation for the system-folder run ({joined}) was declined, so the rule \
             did not run."
        )
    };
    json!({
        "code": code,
        "kind": SYSTEM_FOLDERS_KEY,
        "subject": paths.first().cloned().unwrap_or_default(),
        "message": message,
        "retryable": false,
    })
}

/// A pending confirmation plus the channel its answer arrives on.
struct PendingEntry {
    confirmation: PendingConfirmation,
    reply: tokio::sync::oneshot::Sender<bool>,
}

/// The runtime's confirmation state. A `std::sync::Mutex` is enough: every
/// critical section is a short list operation, never an await.
#[derive(Default)]
pub struct ConfirmState {
    /// Whether a frontend has registered that it can ask.
    frontend_registered: bool,
    /// The pending confirmations, in creation order.
    pending: Vec<PendingEntry>,
    /// The (event, rule, workflow) keys whose system-folder confirmation was
    /// approved, so the automatic retry of the same run does not ask again.
    /// An entry is removed once the run it approved succeeded or once the one
    /// automatic retry has run (step 7-3), so it never grows without bound.
    approved: HashSet<(String, String, String)>,
}

impl DractionRuntime {
    /// Register that this frontend can ask for confirmations (the native app
    /// does; the Tauri app and the HTTP API do not, so their actions are
    /// refused at once with a reason naming the Safety setting).
    pub fn enable_confirmations(&self) {
        if let Ok(mut state) = self.confirmations.lock() {
            state.frontend_registered = true;
        }
    }

    /// Whether a frontend is registered to ask.
    pub fn confirmations_enabled(&self) -> bool {
        self.confirmations
            .lock()
            .map(|state| state.frontend_registered)
            .unwrap_or(false)
    }

    /// The confirmations waiting for an answer, in creation order.
    pub fn pending_confirmations(&self) -> Vec<PendingConfirmation> {
        self.confirmations
            .lock()
            .map(|state| {
                state
                    .pending
                    .iter()
                    .map(|entry| entry.confirmation.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Answer a pending confirmation. Returns false when the id is unknown or
    /// already resolved (for example by the timeout).
    pub fn resolve_confirmation(&self, id: &str, approved: bool) -> bool {
        let Ok(mut state) = self.confirmations.lock() else {
            return false;
        };
        let Some(index) = state.pending.iter().position(|e| e.confirmation.id == id) else {
            return false;
        };
        let entry = state.pending.remove(index);
        // The waiting task emits CONFIRMATION_RESOLVED; a dropped sender (the
        // waiter already gave up) just means the answer is not needed.
        let _ = entry.reply.send(approved);
        true
    }

    /// Remember that the system-folder confirmation for one (event, rule,
    /// workflow) was approved, so the automatic retry does not ask again.
    pub(crate) fn mark_confirmation_approved(&self, event_id: &str, rule_id: &str, workflow_id: &str) {
        if let Ok(mut state) = self.confirmations.lock() {
            state
                .approved
                .insert((event_id.to_string(), rule_id.to_string(), workflow_id.to_string()));
        }
    }

    /// Whether the system-folder confirmation for one (event, rule, workflow)
    /// was already approved.
    pub(crate) fn confirmation_was_approved(&self, event_id: &str, rule_id: &str, workflow_id: &str) -> bool {
        self.confirmations
            .lock()
            .map(|state| {
                state
                    .approved
                    .contains(&(event_id.to_string(), rule_id.to_string(), workflow_id.to_string()))
            })
            .unwrap_or(false)
    }

    /// Forget the approval for one (event, rule, workflow) (step 7-3). Called
    /// once the run it approved succeeded, or once the one automatic retry has
    /// run, so the set does not grow for the whole life of the app.
    pub(crate) fn clear_confirmation_approved(&self, event_id: &str, rule_id: &str, workflow_id: &str) {
        if let Ok(mut state) = self.confirmations.lock() {
            state
                .approved
                .remove(&(event_id.to_string(), rule_id.to_string(), workflow_id.to_string()));
        }
    }

    /// Ask for a confirmation and wait for the answer.
    ///
    /// Returns [`ConfirmationOutcome::Unavailable`] at once when no frontend is
    /// registered. Otherwise a pending confirmation is created,
    /// `CONFIRMATION_REQUIRED` is emitted and the call waits up to
    /// [`CONFIRMATION_TIMEOUT`]; no answer in time is declined. The waiting
    /// task holds no ingest semaphore permit, so other files continue.
    pub(crate) async fn request_confirmation(
        &self,
        kind: ConfirmationKind,
        rule_name: Option<String>,
        paths: Vec<String>,
        file_count: Option<usize>,
    ) -> ConfirmationOutcome {
        let (id, reply) = {
            let Ok(mut state) = self.confirmations.lock() else {
                return ConfirmationOutcome::Unavailable;
            };
            if !state.frontend_registered {
                return ConfirmationOutcome::Unavailable;
            }
            let id = format!("confirm_{}", uuid::Uuid::new_v4().simple());
            let (tx, rx) = tokio::sync::oneshot::channel();
            state.pending.push(PendingEntry {
                confirmation: PendingConfirmation {
                    id: id.clone(),
                    kind,
                    rule_name,
                    paths,
                    file_count,
                },
                reply: tx,
            });
            (id, rx)
        };

        let confirmation = self.pending_confirmations();
        let asked = confirmation.iter().find(|c| c.id == id);
        self.event_bus.emit(Envelope {
            channel: "events".to_string(),
            payload: json!({
                "type": CONFIRMATION_REQUIRED_EVENT,
                "id": id,
                "kind": asked.map(|c| c.kind.as_str()).unwrap_or(kind.as_str()),
                "ruleName": asked.and_then(|c| c.rule_name.clone()),
                "paths": asked.map(|c| c.paths.clone()).unwrap_or_default(),
                "fileCount": asked.and_then(|c| c.file_count),
            }),
        });

        // Wait for the answer. No answer within CONFIRMATION_TIMEOUT is a
        // decline; a dropped sender (the entry was removed another way) is too.
        let (approved, timed_out) = match tokio::time::timeout(CONFIRMATION_TIMEOUT, reply).await {
            Ok(Ok(approved)) => (approved, false),
            Ok(Err(_)) => (false, false),
            Err(_elapsed) => (false, true),
        };

        // Remove the entry if the timeout path left it (resolve_confirmation
        // already removed it on an answer).
        if let Ok(mut state) = self.confirmations.lock() {
            state.pending.retain(|entry| entry.confirmation.id != id);
        }

        self.event_bus.emit(Envelope {
            channel: "events".to_string(),
            payload: json!({
                "type": CONFIRMATION_RESOLVED_EVENT,
                "id": id,
                "approved": approved,
                "timedOut": timed_out,
            }),
        });

        if approved {
            ConfirmationOutcome::Approved
        } else {
            ConfirmationOutcome::Declined
        }
    }
}

/// True when `path` is a system folder: outside the user's home folder and
/// outside the base dir, or inside `home/Library`.
///
/// The home and base dir are parameters, not globals, so a test can inject a
/// throwaway home instead of the real one; there is no special case for temp
/// dirs. An unresolvable path is treated as a system folder (the safe side:
/// ask).
pub fn is_system_folder(path: &Path, home: &Path, base_dir: &Path) -> bool {
    let Some(resolved) = resolve_for_compare(path) else {
        return true;
    };
    // The roots are resolved too: the target is resolved, and comparing it
    // against an unresolved root would mismatch a `/var` vs `/private/var`
    // symlink (macOS temp dirs).
    let home_resolved = if home.as_os_str().is_empty() {
        None
    } else {
        resolve_for_compare(home)
    };
    let base_resolved = resolve_for_compare(base_dir);
    let inside_home = home_resolved
        .as_ref()
        .is_some_and(|home| is_inside(&resolved, home));
    let inside_base = base_resolved
        .as_ref()
        .is_some_and(|base| is_inside(&resolved, base));
    let inside_library = home_resolved.as_ref().is_some_and(|home| {
        is_inside(&resolved, &home.join("Library"))
    });
    (!inside_home && !inside_base) || inside_library
}

/// Component-wise containment, mirroring the scope comparison: `Workshop` is
/// not inside `Work`, and a path is inside itself.
fn is_inside(target: &Path, root: &Path) -> bool {
    let t: Vec<Component> = target.components().collect();
    let r: Vec<Component> = root.components().collect();
    if t.len() < r.len() {
        return false;
    }
    r.iter().zip(t.iter()).all(|(rc, tc)| match (rc, tc) {
        (Component::Normal(a), Component::Normal(b)) => a == b,
        (Component::RootDir, Component::RootDir) => true,
        _ => false,
    })
}

/// Every path `workflow` would write to or remove from that is a system
/// folder: each node's write targets plus the move/rename source folder.
///
/// The active inbox root is the user's managed folder (the step 7-1 scope
/// check always allows it), so it is never a system folder even when a custom
/// `inbox_location` puts it outside the base dir.
///
/// A `write_targets` error propagates; the caller (the safety gate) has
/// already run the same resolution, so it cannot happen in practice.
pub fn collect_system_paths(
    workflow: &Workflow,
    work_dir: &Path,
    home: &Path,
    base_dir: &Path,
    inbox_root: &Path,
) -> Result<Vec<PathBuf>> {
    let ctx = NodeContext {
        run_id: String::new(),
        event_id: String::new(),
        work_dir: work_dir.to_string_lossy().into_owned(),
    };
    let registry = draction_engine::default_registry();
    let mut system = Vec::new();
    for node in &workflow.nodes {
        let Ok(executor) = registry.get(&node.node_type) else {
            continue; // unknown types fail in the engine with their own error
        };
        let mut paths = Vec::new();
        // move and rename remove the source, so its folder counts too.
        if (node.node_type == "move" || node.node_type == "rename")
            && let Some(folder) = Path::new(&ctx.work_dir).parent()
        {
            paths.push(folder.to_path_buf());
        }
        paths.extend(executor.write_targets(&ctx, &node.params)?);
        for path in paths {
            if is_inside_resolved(&path, inbox_root) {
                continue; // the user's inbox is never a system folder
            }
            if is_system_folder(&path, home, base_dir) && !system.contains(&path) {
                system.push(path);
            }
        }
    }
    Ok(system)
}

/// Component-wise containment with both sides resolved, so a `/var` vs
/// `/private/var` symlink cannot defeat the comparison.
fn is_inside_resolved(target: &Path, root: &Path) -> bool {
    match (resolve_for_compare(target), resolve_for_compare(root)) {
        (Some(t), Some(r)) => is_inside(&t, &r),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_outside_home_and_base_is_a_system_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let base = dir.path().join("base");
        std::fs::create_dir(&home).unwrap();
        std::fs::create_dir(&base).unwrap();

        let system = dir.path().join("elsewhere").join("x");
        assert!(is_system_folder(&system, &home, &base));
    }

    #[test]
    fn a_path_inside_home_or_base_is_not_a_system_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let base = dir.path().join("base");
        std::fs::create_dir(&home).unwrap();
        std::fs::create_dir(&base).unwrap();

        assert!(!is_system_folder(&home.join("Documents").join("x"), &home, &base));
        assert!(!is_system_folder(&base.join("Inbox").join("x"), &home, &base));
    }

    #[test]
    fn a_path_inside_home_library_is_a_system_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let base = dir.path().join("base");
        std::fs::create_dir_all(home.join("Library")).unwrap();
        std::fs::create_dir(&base).unwrap();

        // Inside home, but inside ~/Library: still a system folder.
        assert!(is_system_folder(
            &home.join("Library").join("Application Support").join("x"),
            &home,
            &base
        ));
    }

    #[test]
    fn a_string_prefix_is_not_containment() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let base = dir.path().join("base");
        std::fs::create_dir(&home).unwrap();
        std::fs::create_dir(&base).unwrap();

        // ~/homework is NOT inside ~/home.
        let sibling = dir.path().join("homework").join("x");
        assert!(is_system_folder(&sibling, &home, &base));
    }

    #[test]
    fn an_empty_home_makes_everything_outside_base_a_system_folder() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base");
        std::fs::create_dir(&base).unwrap();

        assert!(!is_system_folder(&base.join("x"), Path::new(""), &base));
        assert!(is_system_folder(&dir.path().join("x"), Path::new(""), &base));
    }
}
