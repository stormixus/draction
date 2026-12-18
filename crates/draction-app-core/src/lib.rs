use anyhow::{Context, Result};
use chrono::Utc;
use draction_api::state::AppState;
use draction_db::DractionDb;
use draction_domain::ids;
use draction_domain::settings::Settings;
use draction_events::{Envelope, EventBus};
use draction_inbox::ingest::Conflict;
use draction_inbox::undo::{UndoEntry, UndoStack};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

pub mod confirm;
pub mod ingest;
pub mod rules;
pub mod runs;
pub mod safety;
pub mod settings_ops;
pub mod single_instance;
pub mod store;
pub mod undo;
pub mod watcher;

pub use confirm::{ConfirmationKind, ConfirmationRefused, PendingConfirmation};
pub use draction_lifecycle::lock::LockError;
pub use runs::{RunDetail, RunOutcome, RunsCounts, RunsPage};
pub use undo::UndoPath;

const LARGE_FILE_THRESHOLD: u64 = 100 * 1024 * 1024; // 100 MB

#[derive(Clone)]
pub struct DractionRuntime {
    pub base_dir: PathBuf,
    pub api_port: u16,
    pub db: Arc<DractionDb>,
    pub event_bus: Arc<EventBus>,
    pub undo_stack: Arc<Mutex<UndoStack>>,
    pub auth_token: String,
    pub auth_token_cell: Arc<RwLock<String>>,
    /// The single-instance lock file, held for the runtime's whole life.
    ///
    /// The advisory lock lives as long as this file (and the process); the OS
    /// releases it on exit, so a crash never blocks the next start. Dropping
    /// the last clone releases it.
    pub lock_file: Arc<File>,
    /// The confirm-before-run state (step 7-2): the pending confirmations,
    /// whether a frontend can ask, and the approvals the automatic retry
    /// reads. See [`confirm`].
    pub confirmations: Arc<Mutex<confirm::ConfirmState>>,
    /// The user's home folder, for the system-folder check (step 7-2). It is
    /// a field, not a global, so a test can inject a throwaway home; an empty
    /// path makes every folder outside `base_dir` a system folder.
    pub home_dir: PathBuf,
}

impl fmt::Debug for DractionRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DractionRuntime")
            .field("base_dir", &self.base_dir)
            .field("api_port", &self.api_port)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestResult {
    pub original: String,
    pub inbox_path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub action: Option<String>,
}

#[derive(Debug, Clone)]
pub struct IngestProgress {
    pub file_name: String,
    pub bytes_copied: u64,
    pub total_bytes: u64,
    pub percent: f64,
}

pub type ProgressSender = tokio::sync::mpsc::UnboundedSender<IngestProgress>;

/// The ingest permit for one file's pipeline (step 7-2).
///
/// The copy phase holds it; a confirmation wait inside the run phase releases
/// it — so the other files of the batch continue — and re-acquires it before
/// the run proceeds. The permit is behind a `Mutex` and threaded as a shared
/// reference, so an `all_matches` file with several rules keeps one permit
/// across its runs. `OwnedSemaphorePermit` carries no lifetime. The retry
/// paths hold no permit (`None`); their confirmation wait holds nothing.
pub(crate) struct IngestPermit {
    sem: Arc<tokio::sync::Semaphore>,
    permit: Mutex<Option<tokio::sync::OwnedSemaphorePermit>>,
}

impl IngestPermit {
    /// Acquire a permit from `sem` and wrap it.
    async fn acquire(sem: Arc<tokio::sync::Semaphore>) -> Result<Self> {
        let permit = sem
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| anyhow::anyhow!("Ingest semaphore closed"))?;
        Ok(Self {
            sem,
            permit: Mutex::new(Some(permit)),
        })
    }

    /// Release the permit (if held), freeing the slot for another file. The
    /// lock is never held across an await.
    fn release(&self) {
        if let Ok(mut guard) = self.permit.lock() {
            *guard = None;
        }
    }

    /// Re-acquire the permit after a release, waiting for a free slot.
    async fn reacquire(&self) {
        let held = self.permit.lock().map(|guard| guard.is_some()).unwrap_or(true);
        if held {
            return;
        }
        if let Ok(permit) = self.sem.clone().acquire_owned().await
            && let Ok(mut guard) = self.permit.lock()
        {
            *guard = Some(permit);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunSummary {
    pub id: String,
    pub event_id: String,
    pub rule_id: String,
    pub workflow_id: String,
    pub status: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub error_json: Option<String>,
    pub artifacts_json: Option<String>,
}

impl From<draction_db::db::RunRow> for RunSummary {
    fn from(row: draction_db::db::RunRow) -> Self {
        Self {
            id: row.id,
            event_id: row.event_id,
            rule_id: row.rule_id,
            workflow_id: row.workflow_id,
            status: row.status,
            started_at: row.started_at,
            finished_at: row.finished_at,
            error_json: row.error_json,
            artifacts_json: row.artifacts_json,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleSummary {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub order_index: i64,
    pub workflow_id: String,
}

impl DractionRuntime {
    pub async fn bootstrap() -> Result<Self> {
        if let Ok(dir) = std::env::var("DRACTION_BASE_DIR") {
            return Self::bootstrap_with_base(PathBuf::from(dir)).await;
        }
        let home = dirs::home_dir().context("Cannot find home directory")?;
        Self::bootstrap_with_base(home.join("Draction")).await
    }

    pub async fn bootstrap_with_base(base_dir: PathBuf) -> Result<Self> {
        Self::bootstrap_with_base_and_port(base_dir, 9400).await
    }

    /// Bootstrap against `base_dir`, starting the API server from `start_port`.
    ///
    /// Tests that bootstrap several runtimes in one process need distinct
    /// starting ports; the server still walks upward if a port is taken.
    pub async fn bootstrap_with_base_and_port(
        base_dir: PathBuf,
        start_port: u16,
    ) -> Result<Self> {
        tokio::fs::create_dir_all(&base_dir)
            .await
            .with_context(|| format!("Create {}", base_dir.display()))?;

        // The lock file is kept for the runtime's whole life: dropping it
        // would release the advisory lock while the app still runs.
        let lock_path = base_dir.join(".lock");
        let lock_file = Arc::new(
            draction_lifecycle::lock::acquire_lock(&lock_path)
                .map_err(anyhow::Error::new)
                .with_context(|| format!("Acquire lock at {}", lock_path.display()))?,
        );

        let db = Arc::new(DractionDb::open(&base_dir.join("draction.db"))?);
        db.mark_running_as_failed()?;

        let auth_token = draction_api::auth::load_or_create_token(&base_dir).await?;
        let auth_token_cell = Arc::new(RwLock::new(auth_token.clone()));
        let event_bus = Arc::new(EventBus::new(256));
        let undo_stack = Arc::new(Mutex::new(UndoStack::new()));
        // Channel bridge: watcher handlers send paths here, runtime consumes them
        let (watcher_tx, mut watcher_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<PathBuf>>();

        // Build the runtime first so the retry handler can capture it. The
        // `api_port` is a placeholder until the server binds below; the retry
        // path never reads it, so the handler's clone may keep the placeholder.
        let mut runtime = Self {
            base_dir,
            api_port: 0,
            db,
            event_bus,
            undo_stack,
            auth_token,
            auth_token_cell: auth_token_cell.clone(),
            lock_file,
            confirmations: Arc::new(Mutex::new(confirm::ConfirmState::default())),
            home_dir: dirs::home_dir().unwrap_or_default(),
        };

        // The single retry entry point (step 7-1b). The closure captures a
        // runtime clone; `DractionRuntime` never references `AppState`, so the
        // handler -> runtime edge is one-way and cannot form a reference cycle.
        let handler_runtime = runtime.clone();
        let retry_handler: draction_api::state::RetryHandler = Arc::new(move |run_id: String| {
            let runtime = handler_runtime.clone();
            Box::pin(async move { runtime.retry_run_typed(&run_id).await })
        });

        let state = AppState {
            db: runtime.db.clone(),
            base_dir: runtime.base_dir.clone(),
            auth_token: runtime.auth_token_cell.clone(),
            event_bus: runtime.event_bus.clone(),
            undo_stack: runtime.undo_stack.clone(),
            watcher_flag: Arc::new(Mutex::new(None)),
            watcher_tx: Arc::new(Mutex::new(Some(watcher_tx))),
            retry_handler: Some(retry_handler),
        };

        let api_port = draction_api::start_server(start_port, state).await?;
        runtime.api_port = api_port;

        // The lifecycle state file: a second instance reads the port from it
        // to hand over (see `single_instance`).
        let state_path = runtime.base_dir.join("state.json");
        let lifecycle_state = draction_lifecycle::state_file::AppState {
            pid: std::process::id(),
            port: api_port,
            last_seen: Utc::now().to_rfc3339(),
        };
        draction_lifecycle::state_file::write_state(&state_path, &lifecycle_state)
            .with_context(|| format!("Write state file at {}", state_path.display()))?;

        // Spawn the watcher path consumer
        let consumer_runtime = runtime.clone();
        tokio::spawn(async move {
            while let Some(paths) = watcher_rx.recv().await {
                if let Err(e) = consumer_runtime.ingest_paths(paths, None).await {
                    tracing::error!("Watch folder ingest failed: {}", e);
                }
            }
        });

        store::ensure_rules(&runtime.base_dir).await?;
        store::ensure_workflows(&runtime.base_dir).await?;

        // One-time migration of the saved path scopes (step 7-1). Best effort:
        // a failure here must not brick the app, the gate still runs.
        if let Err(e) = safety::migrate_safety_scopes(&runtime.base_dir).await {
            tracing::warn!("Safety scope migration failed: {e}");
        }

        // Undo limits are user settings; apply whatever is persisted right away.
        let settings = Settings::load(&runtime.base_dir).await?;
        runtime.apply_undo_limits(&settings);

        Ok(runtime)
    }

    /// Subscribe to the shared event bus (WebSocket-shaped envelopes).
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<Envelope> {
        self.event_bus.subscribe()
    }

    /// Expand a user-facing path against the runtime base dir.
    pub fn expand_path(&self, path: &str) -> PathBuf {
        store::expand_path(&self.base_dir, path)
    }

    pub fn list_runs(&self, limit: u32, offset: u32) -> Result<Vec<RunSummary>> {
        Ok(self
            .db
            .list_runs(None, limit, offset)?
            .into_iter()
            .map(RunSummary::from)
            .collect())
    }

    pub async fn ingest_paths(
        &self,
        paths: Vec<PathBuf>,
        progress: Option<ProgressSender>,
    ) -> Result<Vec<IngestResult>> {
        let settings = self.load_settings().await?;
        let conflict = Conflict::parse(&settings.conflict_resolution);
        // The configured inbox location replaces the hardcoded `<base>/Inbox`
        // root; an unusable location falls back to it with an error event.
        let inbox_root = ingest::resolve_inbox_root(self, &settings).await;
        let inbox = ingest::inbox_dir(&inbox_root, settings.date_subfolders);

        let mut all_files = Vec::new();
        for path in paths {
            if path.exists() {
                all_files.extend(collect_files(&path).await?);
            } else {
                tracing::warn!(path = %path.display(), "Dropped path does not exist");
            }
        }

        if all_files.is_empty() {
            anyhow::bail!("No files found in the dropped items");
        }

        // Batch-ingest confirmation (step 7-2): one ingest call over the
        // threshold needs ONE confirmation before the first file is copied or
        // moved. The wait happens before the semaphore exists, so no permit is
        // held; a declined, timed-out or unavailable confirmation leaves every
        // original file untouched and returns the structured refusal.
        if all_files.len() > confirm::BATCH_INGEST_THRESHOLD
            && settings
                .require_confirmation_for
                .iter()
                .any(|key| key == confirm::BATCH_INGEST_KEY)
        {
            let outcome = self
                .request_confirmation(
                    confirm::ConfirmationKind::BatchIngest,
                    None,
                    Vec::new(),
                    Some(all_files.len()),
                )
                .await;
            if outcome != confirm::ConfirmationOutcome::Approved {
                return Err(anyhow::Error::new(confirm::ConfirmationRefused {
                    kind: confirm::ConfirmationKind::BatchIngest,
                    code: if outcome == confirm::ConfirmationOutcome::Unavailable {
                        confirm::CONFIRMATION_UNAVAILABLE_CODE
                    } else {
                        confirm::CONFIRMATION_DECLINED_CODE
                    },
                    file_count: Some(all_files.len()),
                    paths: Vec::new(),
                }));
            }
        }

        use tokio::task::JoinSet;

        let mut join_set: JoinSet<anyhow::Result<IngestResult>> = JoinSet::new();
        let semaphore = Arc::new(tokio::sync::Semaphore::new(ingest::concurrency_limit(
            &settings,
        )));

        for src in all_files {
            let runtime = self.clone();
            let settings = settings.clone();
            let inbox = inbox.clone();
            let sem = semaphore.clone();
            let progress = progress.clone();

            join_set.spawn(async move {
                // `ingest_one` holds the permit for the copy phase and drops
                // it before the run phase, so a confirmation wait inside a run
                // never blocks the other files of the batch.
                ingest_one(&runtime, &src, &inbox, &settings, conflict, progress, sem).await
            });
        }

        let mut results = Vec::new();
        let mut first_error: Option<anyhow::Error> = None;
        while let Some(outcome) = join_set.join_next().await {
            match outcome {
                Ok(Ok(result)) => results.push(result),
                Ok(Err(e)) => {
                    tracing::error!("File ingest failed: {e:#}");
                    if first_error.is_none() {
                        first_error = Some(e);
                    }
                }
                Err(join_err) => {
                    tracing::error!("Ingest task panicked: {join_err}");
                    if first_error.is_none() {
                        first_error = Some(anyhow::anyhow!("Ingest task panicked: {join_err}"));
                    }
                }
            }
        }

        if results.is_empty() {
            if let Some(e) = first_error {
                return Err(e.context("All file ingests failed"));
            }
            anyhow::bail!("No files found in the dropped items");
        }

        Ok(results)
    }
}

#[allow(clippy::too_many_arguments)]
async fn ingest_one(
    runtime: &DractionRuntime,
    src: &Path,
    inbox: &Path,
    settings: &Settings,
    conflict: Conflict,
    progress: Option<ProgressSender>,
    sem: Arc<tokio::sync::Semaphore>,
) -> Result<IngestResult> {
    // The ingest permit bounds the copy phase. A confirmation wait inside the
    // run phase releases it (step 7-2), so the other files of the batch
    // continue while the user decides.
    let permit = IngestPermit::acquire(sem).await?;

    let original_name = src
        .file_name()
        .context("dropped path has no file name")?
        .to_string_lossy()
        .to_string();

    let src_size = tokio::fs::metadata(src).await.map(|m| m.len()).unwrap_or(0);

    let max_bytes = settings.max_file_size_mb.saturating_mul(1024 * 1024);
    if src_size > max_bytes {
        return Ok(reject_oversized(runtime, &original_name, src_size, max_bytes, settings));
    }

    tokio::fs::create_dir_all(inbox).await?;

    // A file dropped from the Inbox can resolve to itself: source and dest are
    // the same file. Copying onto itself truncates it, and delete-source then
    // removes it. Detect this before reserving anything and keep the file.
    // `inbox` is the resolved destination directory (custom location included).
    let preferred_dest = inbox.join(&original_name);
    if same_file(src, &preferred_dest).await? {
        tracing::info!(path = %src.display(), "Source and destination are the same file; keeping it in place");
        let sha256 = draction_inbox::file_ops::compute_sha256(src).await?;
        let size = draction_inbox::file_ops::file_size(src).await?;
        return Ok(IngestResult {
            original: original_name,
            inbox_path: preferred_dest.to_string_lossy().to_string(),
            size_bytes: size,
            sha256,
            action: Some("Already in the Inbox — kept in place".to_string()),
        });
    }

    // Both paths must go through the same destination naming so a large file
    // never silently overwrites an existing inbox entry.
    let dest = match draction_inbox::ingest::resolve_dest(inbox, src, conflict)? {
        Some(dest) => dest,
        None => {
            tracing::info!(path = %src.display(), "Conflict policy 'skip' kept the source in place");
            return Ok(IngestResult {
                original: original_name,
                inbox_path: String::new(),
                size_bytes: src_size,
                sha256: String::new(),
                action: Some("Skipped: a file with this name is already in the Inbox".to_string()),
            });
        }
    };

    if let Err(e) = copy_into(src, &dest, src_size, progress.as_ref()).await {
        // The reservation is an empty file; remove it so the slot is free again.
        draction_inbox::ingest::free_name::remove_empty(&dest);
        return Err(e);
    }

    let sha256 = draction_inbox::file_ops::compute_sha256(&dest).await?;
    let size = draction_inbox::file_ops::file_size(&dest).await?;
    let ext = src
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();

    let event_id = ids::new_event_id();

    // `delete_source_after_ingest` turns the ingest into a verified move: the
    // source only goes away once the inbox copy hashes identically. A zero-byte
    // file hashes identically too, so move mode moves it like any other file.
    let delete_source = settings.delete_source_after_ingest
        && sha256 == draction_inbox::file_ops::compute_sha256(src).await?;

    let is_copy = !delete_source;
    {
        let entry = UndoEntry {
            event_id: event_id.clone(),
            src_path: src.to_string_lossy().to_string(),
            dst_path: dest.to_string_lossy().to_string(),
            is_copy,
            created_at: Utc::now(),
        };
        if let Ok(mut stack) = runtime.undo_stack.lock() {
            stack.push(entry);
        }
    }

    if delete_source {
        // A failure to remove the source must not abort the run: log it, mark
        // the undo entry as a copy, and continue.
        if let Err(e) = tokio::fs::remove_file(src).await {
            tracing::error!(path = %src.display(), error = %e, "Failed to remove source after ingest");
            if let Ok(mut stack) = runtime.undo_stack.lock() {
                stack.set_is_copy(&event_id, true);
            }
        }
    }

    let occurred_at = Utc::now().to_rfc3339();
    let files_payload = json!([{
        "path": dest.to_string_lossy(),
        "name": original_name,
        "ext": ext,
        "sizeBytes": size,
        "sha256": sha256,
    }]);
    let source_payload = json!({
        "kind": "desktop_drop",
        "deviceName": std::env::var("HOSTNAME")
            .unwrap_or_else(|_| "localhost".to_string()),
        "ip": "127.0.0.1",
    });

    runtime.db.insert_event(
        &event_id,
        &occurred_at,
        &source_payload.to_string(),
        &files_payload.to_string(),
    )?;

    runtime.event_bus.emit(Envelope {
        channel: "events".to_string(),
        payload: json!({
            "type": "EVENT_INGESTED",
            "eventId": event_id,
            "time": occurred_at,
            "source": source_payload,
            "files": files_payload,
        }),
    });

    // The run phase: the permit travels with it, so a confirmation wait inside
    // the run releases it and the other files continue (step 7-2).
    let action_desc =
        ingest::run_matched_rules(runtime, &event_id, &original_name, &ext, size, &dest, settings, Some(&permit))
            .await;

    Ok(IngestResult {
        original: original_name,
        inbox_path: dest.to_string_lossy().to_string(),
        size_bytes: size,
        sha256,
        action: action_desc,
    })
}

fn reject_oversized(
    runtime: &DractionRuntime,
    original_name: &str,
    src_size: u64,
    max_bytes: u64,
    settings: &Settings,
) -> IngestResult {
    let size_str = if src_size >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", src_size as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if src_size >= 1024 * 1024 {
        format!("{:.1} MB", src_size as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", src_size / 1024)
    };
    let msg = format!(
        "File '{}' ({}) exceeds max size ({} MB)",
        original_name, size_str, settings.max_file_size_mb,
    );
    runtime.event_bus.emit(Envelope {
        channel: "errors".to_string(),
        payload: json!({
            "type": "FILE_TOO_LARGE",
            "file": original_name,
            "size_bytes": src_size,
            "max_bytes": max_bytes,
            "message": msg,
        }),
    });
    IngestResult {
        original: original_name.to_string(),
        inbox_path: String::new(),
        size_bytes: src_size,
        sha256: String::new(),
        action: Some(msg),
    }
}

async fn collect_files(path: &Path) -> Result<Vec<PathBuf>> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }

    if !path.is_dir() {
        return Ok(Vec::new());
    }

    let mut files = Vec::new();
    let mut stack = vec![path.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let mut entries = tokio::fs::read_dir(&dir)
            .await
            .with_context(|| format!("Cannot read dir {}", dir.display()))?;

        while let Some(entry) = entries.next_entry().await? {
            let entry_path = entry.path();
            // `symlink_metadata` describes the entry itself and does not
            // traverse symlinks, so a symlink to an ancestor directory is
            // skipped instead of followed into an infinite loop.
            let file_type = tokio::fs::symlink_metadata(&entry_path)
                .await
                .with_context(|| format!("Cannot stat {}", entry_path.display()))?
                .file_type();
            if file_type.is_symlink() {
                continue;
            } else if file_type.is_dir() {
                stack.push(entry_path);
            } else if file_type.is_file() {
                files.push(entry_path);
            }
        }
    }

    Ok(files)
}

/// True when `a` and `b` refer to the same file (canonicalized).
/// Returns false when either path does not exist.
async fn same_file(a: &Path, b: &Path) -> Result<bool> {
    let ca = match tokio::fs::canonicalize(a).await {
        Ok(p) => p,
        Err(_) => return Ok(false),
    };
    let cb = match tokio::fs::canonicalize(b).await {
        Ok(p) => p,
        Err(_) => return Ok(false),
    };
    Ok(ca == cb)
}

/// Copy `src` into the reserved `dest`, honouring the large-file progress path.
async fn copy_into(
    src: &Path,
    dest: &Path,
    src_size: u64,
    progress: Option<&ProgressSender>,
) -> Result<()> {
    if src_size > LARGE_FILE_THRESHOLD && let Some(sender) = progress {
        draction_inbox::ingest::copy_to(src, dest, |bytes_copied, total_bytes| {
            let _ = sender.send(IngestProgress {
                file_name: dest
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                bytes_copied,
                total_bytes,
                percent: if total_bytes > 0 {
                    (bytes_copied as f64 / total_bytes as f64) * 100.0
                } else {
                    100.0
                },
            });
        })
        .await?;
        return Ok(());
    }
    tokio::fs::copy(src, dest).await?;
    Ok(())
}
