use anyhow::Result;
use chrono::Utc;
use draction_domain::ids;
use draction_domain::rule::{Condition, GroupMode, Rule, ThenAction};
use draction_domain::settings::Settings;
use draction_domain::workflow::Workflow;
use draction_engine::workflow_engine::{EngineOutcome, WorkflowEngine};
use draction_events::Envelope;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

use crate::store::{ensure_rules, ensure_workflows, expand_path, expand_workflow_params};
use crate::{DractionRuntime, RunSummary};
use crate::safety;

/// Outcome of running one workflow for an ingested file.
#[derive(Debug, Clone)]
pub struct RunOutcome {
    pub run_id: Option<String>,
    pub rule_id: Option<String>,
    pub action: Option<String>,
    /// True when the workflow failed; the run row is `failed`.
    pub failed: bool,
    /// True when the safety gate blocked the run (path scope, dangerous node,
    /// or a declined/unavailable confirmation). Such a run is never
    /// auto-retried.
    pub safety_blocked: bool,
    /// The file's final location after the run, when a node reported one
    /// (a move or rename node). `None` on failure.
    pub final_path: Option<String>,
}

/// Summary view of a run plus the file and rule names behind it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunDetail {
    #[serde(flatten)]
    pub summary: RunSummary,
    pub file_name: Option<String>,
    pub file_path: Option<String>,
    pub rule_name: Option<String>,
}

/// Serialize workflow artifacts into the shape stored in `runs.artifacts_json`.
pub fn artifacts_to_json(artifacts: &[draction_engine::node_registry::Artifact]) -> String {
    let payload: Vec<Value> = artifacts
        .iter()
        .map(|a| {
            json!({
                "kind": a.kind,
                "path": a.path,
                "url": a.url,
            })
        })
        .collect();
    serde_json::to_string(&payload).unwrap_or_else(|_| "[]".to_string())
}

/// Resolve the file path recorded on an event's `files_json` payload.
pub fn event_file_path(files_json: &str) -> Option<String> {
    let files: Vec<Value> = serde_json::from_str(files_json).ok()?;
    files
        .first()
        .and_then(|f| f.get("path"))
        .and_then(|p| p.as_str())
        .map(str::to_string)
}

fn last_artifact_path(artifacts: &[draction_engine::node_registry::Artifact]) -> Option<String> {
    artifacts.iter().rev().find_map(|a| a.path.clone())
}

fn event_file_name_and_path(files_json: &str) -> (Option<String>, Option<String>) {
    let Ok(files) = serde_json::from_str::<Vec<Value>>(files_json) else {
        return (None, None);
    };
    let Some(first) = files.first() else {
        return (None, None);
    };
    let path = first
        .get("path")
        .and_then(|p| p.as_str())
        .map(str::to_string);
    let name = first
        .get("name")
        .and_then(|n| n.as_str())
        .map(str::to_string)
        .or_else(|| {
            path.as_deref()
                .and_then(|p| Path::new(p).file_name())
                .map(|n| n.to_string_lossy().into_owned())
        });
    (name, path)
}

impl DractionRuntime {
    /// Execute `workflow` for an already-ingested file and persist the run.
    ///
    /// Emits `RUN_STARTED` plus `RUN_FINISHED`/`RUN_FAILED`, writes the run row,
    /// and points the event's undo entry at the file's final location so undo
    /// still works after a move node relocated it.
    ///
    /// `workflow` is expanded against the runtime base dir before execution; the
    /// caller's copy is never mutated.
    pub async fn execute_run(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        work_dir: &Path,
    ) -> Result<RunOutcome> {
        self.execute_run_inner(run_id, event_id, rule, workflow, work_dir, false, None, None)
            .await
    }

    /// Resume a failed run's workflow from `resume` (skip the nodes before the
    /// failed one, run the rest against the file's last known location). Used
    /// by the manual retry path; the safety gate and parameter expansion still
    /// run.
    pub(crate) async fn execute_run_resuming(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        resume: &draction_engine::workflow_engine::ResumePoint,
    ) -> Result<RunOutcome> {
        let work_dir = Path::new(&resume.work_dir);
        self.execute_run_inner(run_id, event_id, rule, workflow, work_dir, false, None, Some(resume))
            .await
    }

    /// The automatic retry of a failed run (step 7-2). After an approval, the
    /// automatic retry of the same run does not ask again; a manual retry
    /// ([`retry_run_typed`](Self::retry_run_typed)) goes through
    /// [`execute_run`](Self::execute_run) and does ask. The spawned retry
    /// holds no ingest permit.
    pub(crate) async fn execute_run_auto_retry(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        work_dir: &Path,
    ) -> Result<RunOutcome> {
        let outcome = self
            .execute_run_inner(run_id, event_id, rule, workflow, work_dir, true, None, None)
            .await;
        // The one automatic retry consumed the approval, whatever happened
        // (step 7-3): the key must not outlive the retry it exists for.
        self.clear_confirmation_approved(event_id, &rule.id, &workflow.id);
        outcome
    }

    /// [`execute_run`](Self::execute_run) with the file's ingest permit (step
    /// 7-2): a confirmation wait inside the run releases it so the other files
    /// of the batch continue. The ingest path is the only caller that has a
    /// permit; the retry paths pass `None`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn execute_run_with_permit(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        work_dir: &Path,
        auto_retry: bool,
        permit: Option<&crate::IngestPermit>,
    ) -> Result<RunOutcome> {
        self.execute_run_inner(run_id, event_id, rule, workflow, work_dir, auto_retry, permit, None)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_run_inner(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        work_dir: &Path,
        auto_retry: bool,
        permit: Option<&crate::IngestPermit>,
        resume: Option<&draction_engine::workflow_engine::ResumePoint>,
    ) -> Result<RunOutcome> {
        let started_at = Utc::now().to_rfc3339();

        self.db.insert_run(
            run_id,
            event_id,
            &rule.id,
            &workflow.id,
            "running",
            &started_at,
        )?;

        self.event_bus.emit(Envelope {
            channel: "events".to_string(),
            payload: json!({
                "type": "RUN_STARTED",
                "runId": run_id,
                "eventId": event_id,
                "ruleId": rule.id,
                "workflowId": workflow.id,
                "startedAt": started_at,
            }),
        });

        // From here on every error path must leave the run row in a terminal
        // state (step 7-1f): a failure between insert_run("running") and the
        // result is recorded as a failed run, never left "running".
        match self
            .run_workflow(run_id, event_id, rule, workflow, work_dir, auto_retry, permit, resume)
            .await
        {
            Ok(outcome) => Ok(outcome),
            Err(e) => {
                let error_payload = json!({
                    "code": "WORKFLOW_ERROR",
                    "message": e.to_string(),
                    "retryable": false,
                });
                self.record_failed_run(run_id, event_id, rule, workflow, error_payload, false)
            }
        }
    }

    /// The body of [`execute_run`](Self::execute_run) after the run row is
    /// inserted: expand parameters, run the safety gate, execute the workflow.
    /// Any `Err` returned here is turned into a failed run by the caller.
    ///
    /// `auto_retry` marks the one-shot automatic retry: after an approval the
    /// automatic retry of the same run does not ask again (step 7-2).
    #[allow(clippy::too_many_arguments)]
    async fn run_workflow(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        work_dir: &Path,
        auto_retry: bool,
        permit: Option<&crate::IngestPermit>,
        resume: Option<&draction_engine::workflow_engine::ResumePoint>,
    ) -> Result<RunOutcome> {
        let expanded = expand_workflow_params(&self.base_dir, workflow);

        // Safety gate (step 7-1): read the current settings and check every
        // node before any of them runs, so a blocked workflow changes nothing.
        let settings = self.load_settings().await?;
        let scopes = safety::build_scope_set(self, &settings).await;
        match safety::check_workflow(&expanded, work_dir, &settings, &scopes) {
            Ok(Some(block)) => {
                return self.record_failed_run(
                    run_id,
                    event_id,
                    rule,
                    workflow,
                    block.error_payload(),
                    true,
                );
            }
            Ok(None) => {
                // The scope check passed. Now the system-folder confirmation
                // (step 7-2): a run that writes to, or removes files from, a
                // system folder needs the user's approval before it runs.
                if let Some(outcome) = self
                    .system_folder_confirmation(
                        run_id,
                        event_id,
                        rule,
                        workflow,
                        &expanded,
                        work_dir,
                        &settings,
                        auto_retry,
                        permit,
                    )
                    .await?
                {
                    return Ok(outcome);
                }
            }
            // A node could not state its write targets: fail the run before
            // any node runs (step 7-1e).
            Err(e) => return Err(e),
        }

        let registry = draction_engine::default_registry();
        let engine = WorkflowEngine::new(registry).with_write_guard(safety::write_guard(scopes));

        let outcome = match resume {
            Some(r) => engine
                .execute_resuming(run_id, event_id, &expanded, r)
                .await?,
            None => engine
                .execute(run_id, event_id, &expanded, &work_dir.to_string_lossy())
                .await?,
        };

        if !outcome.failed() {
            let artifacts = outcome.artifacts;
            let summary = format!("{} -> {}", rule.name, workflow.name);
            let artifacts_json = artifacts_to_json(&artifacts);
            let artifacts_payload: Vec<Value> =
                serde_json::from_str(&artifacts_json).unwrap_or_default();

            self.db.update_run_status(
                run_id,
                "completed",
                Some(&Utc::now().to_rfc3339()),
                None,
                Some(&artifacts_json),
            )?;

            // A move node relocated the file; keep undo aimed at the new path.
            let final_path = last_artifact_path(&artifacts);
            if let Some(path) = final_path.as_deref()
                && let Ok(mut stack) = self.undo_stack.lock()
            {
                stack.update_dst(event_id, path);
            }

            self.event_bus.emit(Envelope {
                channel: "events".to_string(),
                payload: json!({
                    "type": "RUN_FINISHED",
                    "runId": run_id,
                    "eventId": event_id,
                    "ruleId": rule.id,
                    "workflowId": workflow.id,
                    "summary": summary,
                    "artifacts": artifacts_payload,
                }),
            });

            // The run the approval was for succeeded: forget it, so the
            // approved set does not grow for the life of the app (7-3).
            self.clear_confirmation_approved(event_id, &rule.id, &workflow.id);

            Ok(RunOutcome {
                run_id: Some(run_id.to_string()),
                rule_id: Some(rule.id.clone()),
                action: Some(summary),
                failed: false,
                safety_blocked: false,
                final_path,
            })
        } else {
            // A node failed. Record the partial artifacts (so a retry can find
            // the file's last known location) and the failed node id.
            let EngineOutcome {
                artifacts,
                failed_node_id,
                error,
            } = outcome;
            let error = error.unwrap_or_else(|| anyhow::anyhow!("workflow failed"));

            // When this run resumed from a previous failure and no node produced
            // a file artifact (the relocating node was skipped), record the
            // resume location so a further retry can still find the file.
            let mut artifacts = artifacts;
            if resume.is_some()
                && !artifacts.iter().any(|a| a.path.is_some())
            {
                artifacts.push(draction_engine::node_registry::Artifact {
                    kind: "file".into(),
                    path: Some(work_dir.to_string_lossy().into_owned()),
                    url: None,
                });
            }

            let (error_payload, safety_blocked) =
                if let Some(block) = error.downcast_ref::<safety::SafetyBlock>() {
                    (block.error_payload(), true)
                } else {
                    (
                        json!({
                            "code": "WORKFLOW_ERROR",
                            "message": error.to_string(),
                            "retryable": true,
                            "failedNodeId": failed_node_id,
                        }),
                        false,
                    )
                };
            self.record_failed_run_with_partials(
                run_id,
                event_id,
                rule,
                workflow,
                error_payload,
                safety_blocked,
                &artifacts,
            )
        }
    }

    /// The system-folder confirmation (step 7-2), run after the step 7-1 scope
    /// check passed. Returns `Ok(None)` when the run may proceed (no system
    /// folder, the setting is off, or the confirmation was approved), or
    /// `Ok(Some(outcome))` when the run was recorded as failed because the
    /// confirmation was declined or unavailable.
    #[allow(clippy::too_many_arguments)]
    async fn system_folder_confirmation(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        expanded: &Workflow,
        work_dir: &Path,
        settings: &Settings,
        auto_retry: bool,
        permit: Option<&crate::IngestPermit>,
    ) -> Result<Option<RunOutcome>> {
        if !settings
            .require_confirmation_for
            .iter()
            .any(|key| key == crate::confirm::SYSTEM_FOLDERS_KEY)
        {
            return Ok(None);
        }

        // The active inbox root is the user's managed folder; a custom
        // `inbox_location` outside the base dir must not turn every move into
        // a system-folder confirmation.
        let inbox_root = crate::ingest::resolve_inbox_root(self, settings).await;
        let system_paths = crate::confirm::collect_system_paths(
            expanded,
            work_dir,
            &self.home_dir,
            &self.base_dir,
            &inbox_root,
        )?;
        if system_paths.is_empty() {
            return Ok(None);
        }

        // The automatic retry of an approved run does not ask again; a manual
        // retry does.
        if auto_retry && self.confirmation_was_approved(event_id, &rule.id, &workflow.id) {
            return Ok(None);
        }

        let paths: Vec<String> = system_paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        // The wait must not hold the ingest permit, so the other files of the
        // batch continue while the user decides (step 7-2).
        if let Some(permit) = permit {
            permit.release();
        }
        let outcome = self
            .request_confirmation(
                crate::confirm::ConfirmationKind::SystemFolders,
                Some(rule.name.clone()),
                paths.clone(),
                None,
            )
            .await;
        if let Some(permit) = permit {
            permit.reacquire().await;
        }

        match outcome {
            crate::confirm::ConfirmationOutcome::Approved => {
                self.mark_confirmation_approved(event_id, &rule.id, &workflow.id);
                Ok(None)
            }
            crate::confirm::ConfirmationOutcome::Declined => Ok(Some(
                self.record_failed_run(
                    run_id,
                    event_id,
                    rule,
                    workflow,
                    crate::confirm::declined_payload(
                        crate::confirm::CONFIRMATION_DECLINED_CODE,
                        &paths,
                    ),
                    true,
                )?,
            )),
            crate::confirm::ConfirmationOutcome::Unavailable => Ok(Some(
                self.record_failed_run(
                    run_id,
                    event_id,
                    rule,
                    workflow,
                    crate::confirm::declined_payload(
                        crate::confirm::CONFIRMATION_UNAVAILABLE_CODE,
                        &paths,
                    ),
                    true,
                )?,
            )),
        }
    }

    /// Record a failed run row plus its RUN_FAILED event and build the outcome.
    fn record_failed_run(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        error_payload: Value,
        safety_blocked: bool,
    ) -> Result<RunOutcome> {
        self.record_failed_run_with_partials(
            run_id,
            event_id,
            rule,
            workflow,
            error_payload,
            safety_blocked,
            &[],
        )
    }

    /// Like [`record_failed_run`](Self::record_failed_run), but persists the
    /// partial artifacts the nodes that ran produced and the failed node id.
    ///
    /// The partial artifacts are stored in `runs.artifacts_json` so a retry can
    /// recover the file's last known location, and the failed node id is
    /// embedded in the error payload and the RUN_FAILED event so a retry can
    /// resume from the node that failed.
    #[allow(clippy::too_many_arguments)]
    fn record_failed_run_with_partials(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        error_payload: Value,
        safety_blocked: bool,
        partials: &[draction_engine::node_registry::Artifact],
    ) -> Result<RunOutcome> {
        let artifacts_json = artifacts_to_json(partials);
        let artifacts_payload: Vec<Value> =
            serde_json::from_str(&artifacts_json).unwrap_or_default();
        let failed_node_id = error_payload.get("failedNodeId").and_then(|v| v.as_str());

        self.db.update_run_status(
            run_id,
            "failed",
            Some(&Utc::now().to_rfc3339()),
            Some(&error_payload.to_string()),
            Some(&artifacts_json),
        )?;

        self.event_bus.emit(Envelope {
            channel: "events".to_string(),
            payload: json!({
                "type": "RUN_FAILED",
                "runId": run_id,
                "eventId": event_id,
                "ruleId": rule.id,
                "workflowId": workflow.id,
                "failedNodeId": failed_node_id,
                "error": error_payload,
                "partialArtifacts": artifacts_payload,
            }),
        });

        let message = error_payload
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("workflow error");
        Ok(RunOutcome {
            run_id: Some(run_id.to_string()),
            rule_id: Some(rule.id.clone()),
            action: Some(format!("{} failed: {}", rule.name, message)),
            failed: true,
            safety_blocked,
            final_path: None,
        })
    }

    /// Re-execute a failed run's workflow against the event's file as a NEW run.
    ///
    /// Returns the new run id. Only `failed` runs are retryable.
    pub async fn retry_run(&self, run_id: &str) -> Result<String> {
        self.retry_run_typed(run_id).await.map_err(anyhow::Error::new)
    }

    /// The file's last known location recorded on a run row: the most recent
    /// file path among its (partial) artifacts. Used to point a failed run's
    /// automatic retry at the file's current location when a node relocated it
    /// before failing. `None` when the run recorded no file artifact.
    pub(crate) fn last_known_path_for_run(&self, run_id: &str) -> Option<String> {
        let run = self.db.get_run(run_id).ok().flatten()?;
        run.artifacts_json.as_deref().and_then(|j| {
            serde_json::from_str::<Vec<Value>>(j).ok()
        }).and_then(|arts| {
            arts.iter().rev().find_map(|a| {
                a.get("path")
                    .and_then(|p| p.as_str())
                    .map(|p| expand_path(&self.base_dir, p))
                    .map(|p| p.to_string_lossy().into_owned())
            })
        })
    }

    /// [`retry_run`](Self::retry_run) with a typed error the HTTP retry handler
    /// can map to a status code. This is the single retry path: it goes through
    /// [`execute_run`](Self::execute_run), so the safety gate and parameter
    /// expansion always run.
    ///
    /// When the failed run recorded partial artifacts (a node relocated the
    /// file before failing), the retry resumes from the failed node against the
    /// file's last known location instead of the event's original path — which
    /// is gone once a move node has run. If the file was deleted in the
    /// meantime, the retry fails with a clear error.
    pub async fn retry_run_typed(
        &self,
        run_id: &str,
    ) -> std::result::Result<String, draction_api::state::RetryError> {
        use draction_api::state::RetryError as E;

        let run = self
            .db
            .get_run(run_id)
            .map_err(|e| E::Internal(e.to_string()))?
            .ok_or_else(|| E::NotFound(format!("Run not found: {run_id}")))?;

        if run.status != "failed" {
            return Err(E::BadRequest(format!(
                "Only failed runs can be retried (status: {})",
                run.status
            )));
        }

        let event = self
            .db
            .get_event(&run.event_id)
            .map_err(|e| E::Internal(e.to_string()))?
            .ok_or_else(|| E::NotFound(format!("Event not found: {}", run.event_id)))?;

        // The file's last known location: prefer the failed run's recorded
        // partial artifacts (a move/rename node relocated it), then fall back
        // to the event's original path.
        let original = event_file_path(&event.files_json)
            .map(|raw| expand_path(&self.base_dir, &raw));
        let last_known = run
            .artifacts_json
            .as_deref()
            .and_then(|j| serde_json::from_str::<Vec<Value>>(j).ok())
            .and_then(|arts| {
                arts.iter().rev().find_map(|a| {
                    a.get("path")
                        .and_then(|p| p.as_str())
                        .map(|p| expand_path(&self.base_dir, p))
                })
            });

        let work_dir = last_known.or(original.clone()).ok_or_else(|| {
            E::Internal("Event carries no file path and no partial artifacts".to_string())
        })?;

        // The failed node id, when the run recorded one.
        let failed_node_id = run
            .error_json
            .as_deref()
            .and_then(|j| serde_json::from_str::<Value>(j).ok())
            .and_then(|p| {
                p.get("failedNodeId")
                    .and_then(|v| v.as_str())
                    .map(String::from)
            });

        if !work_dir.exists() {
            return Err(E::BadRequest(format!(
                "Cannot retry: the file no longer exists at {} (it was deleted or moved outside the run)",
                work_dir.to_string_lossy()
            )));
        }

        let workflows =
            ensure_workflows(&self.base_dir).await.map_err(|e| E::Internal(e.to_string()))?;
        let workflow = workflows
            .iter()
            .find(|wf| wf.id == run.workflow_id)
            .cloned()
            .ok_or_else(|| E::NotFound(format!("Workflow not found: {}", run.workflow_id)))?;

        let rules = ensure_rules(&self.base_dir).await.map_err(|e| E::Internal(e.to_string()))?;
        let rule = rules
            .iter()
            .find(|r| r.id == run.rule_id)
            .cloned()
            .unwrap_or_else(|| Rule {
                id: run.rule_id.clone(),
                name: run.rule_id.clone(),
                enabled: true,
                order_index: 0,
                when: Condition::Group {
                    mode: GroupMode::All,
                    children: vec![],
                },
                then: ThenAction {
                    workflow_id: run.workflow_id.clone(),
                },
            });

        let new_run_id = ids::new_run_id();

        // Resume from the failed node when we know which node it was; otherwise
        // re-run the whole workflow from the last known location.
        let outcome = match failed_node_id {
            Some(failed) => {
                let resume = draction_engine::workflow_engine::ResumePoint {
                    resume_from: failed,
                    work_dir: work_dir.to_string_lossy().into_owned(),
                };
                self.execute_run_resuming(
                    &new_run_id,
                    &run.event_id,
                    &rule,
                    &workflow,
                    &resume,
                )
                .await
                .map_err(|e| E::Internal(e.to_string()))?
            }
            None => {
                self.execute_run(&new_run_id, &run.event_id, &rule, &workflow, &work_dir)
                    .await
                    .map_err(|e| E::Internal(e.to_string()))?
            }
        };

        outcome
            .run_id
            .ok_or_else(|| E::Internal("Retry produced no run".to_string()))
    }

    /// Runs joined with their event's file name/path and the matched rule's name.
    pub async fn list_runs_detailed(&self, limit: u32, offset: u32) -> Result<Vec<RunDetail>> {
        self.list_runs_detailed_filtered(None, limit, offset)
            .await
    }

    /// Like [`list_runs_detailed`](Self::list_runs_detailed), but filtered to
    /// one run status (`None` = every run). The filter runs in SQL, so the
    /// pane never loads runs it will throw away (step 9-8a).
    pub async fn list_runs_detailed_filtered(
        &self,
        status: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<RunDetail>> {
        let rows = self.db.list_runs(status, limit, offset)?;
        let rules = ensure_rules(&self.base_dir).await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(self.detail_for_row(row, &rules)?);
        }
        Ok(out)
    }

    /// One page of the runs list for `status` plus the per-status counts the
    /// filter pills show (step 9-8a). The counts come from one grouped SQL
    /// query, so they are exact for the whole table, not just the page.
    pub async fn runs_page(
        &self,
        status: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<RunsPage> {
        let runs = self.list_runs_detailed_filtered(status, limit, offset).await?;
        let counts = self.runs_counts()?;
        Ok(RunsPage { runs, counts })
    }

    /// The per-status run counts for the filter pills (step 9-8a).
    pub fn runs_counts(&self) -> Result<RunsCounts> {
        let grouped = self.db.count_runs_grouped()?;
        let mut counts = RunsCounts::default();
        for (status, count) in grouped {
            counts.all += count;
            match status.as_str() {
                "completed" => counts.completed = count,
                "failed" => counts.failed = count,
                "running" => counts.running = count,
                _ => {}
            }
        }
        Ok(counts)
    }

    /// A single run joined like [`list_runs_detailed`](Self::list_runs_detailed),
    /// for the live list updates (step 9-8a). `None` when the run is gone.
    pub async fn run_detail(&self, id: &str) -> Result<Option<RunDetail>> {
        let Some(row) = self.db.get_run(id)? else {
            return Ok(None);
        };
        let rules = ensure_rules(&self.base_dir).await?;
        Ok(Some(self.detail_for_row(row, &rules)?))
    }

    /// Join one run row with its event's file name/path and the rule's name.
    fn detail_for_row(
        &self,
        row: draction_db::RunRow,
        rules: &[draction_domain::rule::Rule],
    ) -> Result<RunDetail> {
        let files_json = self
            .db
            .get_event(&row.event_id)?
            .map(|e| e.files_json)
            .unwrap_or_default();
        let (file_name, file_path) = event_file_name_and_path(&files_json);
        let rule_name = rules
            .iter()
            .find(|r| r.id == row.rule_id)
            .map(|r| r.name.clone());

        Ok(RunDetail {
            summary: RunSummary::from(row),
            file_name,
            file_path,
            rule_name,
        })
    }
}

/// The per-status run counts, for the runs pane's filter pills (step 9-8a).
/// `all` counts every run whatever its status; the three named counts match
/// the statuses the run writer produces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunsCounts {
    /// Every run, whatever its status.
    pub all: u32,
    /// Runs with status `completed`.
    pub completed: u32,
    /// Runs with status `failed`.
    pub failed: u32,
    /// Runs with status `running`.
    pub running: u32,
}

/// One page of the runs list plus the counts the filter pills show.
#[derive(Debug, Clone)]
pub struct RunsPage {
    /// The page's runs, newest first.
    pub runs: Vec<RunDetail>,
    /// The per-status counts for the whole table.
    pub counts: RunsCounts,
}

#[cfg(test)]
mod tests {
    use super::*;
    use draction_engine::node_registry::Artifact;

    fn artifact(path: &str) -> Artifact {
        Artifact {
            kind: "file".to_string(),
            path: Some(path.to_string()),
            url: None,
        }
    }

    #[test]
    fn artifacts_to_json_serializes_kind_path_and_url() {
        let json = artifacts_to_json(&[artifact("/tmp/a.txt")]);
        let parsed: Vec<Value> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0]["kind"], "file");
        assert_eq!(parsed[0]["path"], "/tmp/a.txt");
        assert!(parsed[0]["url"].is_null());
    }

    #[test]
    fn artifacts_to_json_is_empty_array_when_nothing_produced() {
        assert_eq!(artifacts_to_json(&[]), "[]");
    }

    #[test]
    fn event_file_path_reads_the_first_file_entry() {
        let json = json!([{ "path": "/inbox/a.txt", "name": "a.txt" }]).to_string();
        assert_eq!(event_file_path(&json).as_deref(), Some("/inbox/a.txt"));
    }

    #[test]
    fn event_file_path_is_none_on_malformed_payload() {
        assert!(event_file_path("not json").is_none());
        assert!(event_file_path("[]").is_none());
    }

    #[test]
    fn last_artifact_path_prefers_the_most_recent_path() {
        assert_eq!(
            last_artifact_path(&[artifact("/a"), artifact("/b")]).as_deref(),
            Some("/b")
        );
        assert!(last_artifact_path(&[]).is_none());
    }

    #[test]
    fn event_file_name_falls_back_to_the_path_basename() {
        let with_name = json!([{ "path": "/i/a.txt", "name": "a.txt" }]).to_string();
        assert_eq!(
            event_file_name_and_path(&with_name),
            (Some("a.txt".into()), Some("/i/a.txt".into()))
        );

        let without_name = json!([{ "path": "/i/b.md" }]).to_string();
        assert_eq!(
            event_file_name_and_path(&without_name),
            (Some("b.md".into()), Some("/i/b.md".into()))
        );
    }

    // --- step 7-2: the confirmation and the automatic retry ---

    use draction_db::DractionDb;
    use draction_events::EventBus;
    use draction_inbox::undo::UndoStack;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, RwLock};

    /// A minimal runtime with an injected home dir and a `system` folder
    /// (outside home and base) allowed by the scopes, so a move to it passes
    /// the step 7-1 gate and trips the step 7-2 confirmation.
    fn confirm_setup() -> (tempfile::TempDir, DractionRuntime, PathBuf, PathBuf) {
        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let base = tmp.path().join("base");
        let system = tmp.path().join("system");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(&system).unwrap();

        let settings = Settings {
            allowed_path_scopes: vec![system.to_string_lossy().into_owned()],
            date_subfolders: false,
            ..Default::default()
        };
        std::fs::write(
            base.join("settings.json"),
            serde_json::to_string_pretty(&settings).unwrap(),
        )
        .unwrap();

        let runtime = DractionRuntime {
            base_dir: base.clone(),
            api_port: 0,
            db: Arc::new(DractionDb::open(&base.join("draction.db")).unwrap()),
            event_bus: Arc::new(EventBus::new(16)),
            undo_stack: Arc::new(Mutex::new(UndoStack::new())),
            auth_token: "t".to_string(),
            auth_token_cell: Arc::new(RwLock::new("t".to_string())),
            lock_file: Arc::new(std::fs::File::create(base.join(".lock")).unwrap()),
            confirmations: Arc::new(Mutex::new(crate::confirm::ConfirmState::default())),
            home_dir: home,
        };
        (tmp, runtime, base, system)
    }

    fn inbox_file(base: &Path, name: &str) -> PathBuf {
        let inbox = base.join("Inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let p = inbox.join(name);
        std::fs::write(&p, b"x").unwrap();
        p
    }

    fn move_rule() -> Rule {
        Rule {
            id: "rule_m".to_string(),
            name: "move".to_string(),
            enabled: true,
            order_index: 0,
            when: Condition::Group {
                mode: GroupMode::All,
                children: vec![],
            },
            then: ThenAction {
                workflow_id: "wf_m".to_string(),
            },
        }
    }

    fn move_to(dest: &Path) -> Workflow {
        Workflow {
            id: "wf_m".to_string(),
            name: "move".to_string(),
            nodes: vec![draction_domain::workflow::WorkflowNode {
                id: "n1".to_string(),
                node_type: "move".to_string(),
                params: json!({ "dest": dest.to_string_lossy() }),
            }],
            edges: vec![],
        }
    }

    /// After an approval the automatic retry of the same run does not ask
    /// again, but a manual retry does (step 7-2). The one automatic retry
    /// consumes the approval (step 7-3).
    #[tokio::test]
    async fn the_auto_retry_skips_the_confirmation_a_manual_retry_asks() {
        let (_tmp, runtime, base, system) = confirm_setup();
        runtime.enable_confirmations();
        let rule = move_rule();
        let wf = move_to(&system);

        // The first run asks; approve it. The move then fails because the
        // source file does not exist, so the run fails and the approval stays
        // for the automatic retry. The source folder is the Inbox root, which
        // the scope check always allows.
        std::fs::create_dir_all(base.join("Inbox")).unwrap();
        let ghost = base.join("Inbox").join("ghost.txt");
        let resolver_runtime = runtime.clone();
        let resolver = tokio::spawn(async move {
            for _ in 0..50_000 {
                let pending = resolver_runtime.pending_confirmations();
                if let Some(first) = pending.first() {
                    resolver_runtime.resolve_confirmation(&first.id, true);
                    return;
                }
                tokio::task::yield_now().await;
            }
            panic!("the first run must ask for a confirmation");
        });
        let outcome = runtime
            .execute_run("run_1", "evt_1", &rule, &wf, &ghost)
            .await
            .unwrap();
        resolver.await.unwrap();
        assert!(outcome.failed, "the move must fail on the missing source");
        assert!(
            runtime.confirmation_was_approved("evt_1", &rule.id, &wf.id),
            "the approval stays after a failed run"
        );

        // The automatic retry (auto_retry=true) of the same key must not ask.
        // It runs the same failing move; a confirmation would block, so a
        // timeout turns a regression into a failure instead of a hang.
        let auto = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            runtime.execute_run_auto_retry("run_2", "evt_1", &rule, &wf, &ghost),
        )
        .await
        .expect("the automatic retry must not block on a confirmation");
        assert!(auto.unwrap().failed, "the retry runs the same failing move");
        assert!(
            runtime.pending_confirmations().is_empty(),
            "the automatic retry must not ask"
        );
        // The one automatic retry consumed the approval.
        assert!(
            !runtime.confirmation_was_approved("evt_1", &rule.id, &wf.id),
            "the approval is removed after the one automatic retry"
        );

        // A manual retry (auto_retry=false) of the same key must ask again.
        let manual_runtime = runtime.clone();
        let manual = tokio::spawn(async move {
            manual_runtime
                .execute_run("run_3", "evt_1", &rule, &wf, &ghost)
                .await
        });
        let asked = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            for _ in 0..50_000 {
                if !runtime.pending_confirmations().is_empty() {
                    return true;
                }
                tokio::task::yield_now().await;
            }
            false
        })
        .await
        .expect("the manual retry must ask within the window");
        assert!(asked, "the manual retry must ask for a confirmation");
        // Decline it so the spawned run finishes.
        let pending = runtime.pending_confirmations();
        runtime.resolve_confirmation(&pending[0].id, false);
        manual.await.unwrap().unwrap();
    }

    /// Step 7-3: the approval is removed once the run it approved succeeds, so
    /// the approved set does not grow for the whole life of the app.
    #[tokio::test]
    async fn the_approval_is_removed_when_the_run_succeeds() {
        let (_tmp, runtime, base, system) = confirm_setup();
        runtime.enable_confirmations();
        let rule = move_rule();
        let wf = move_to(&system);

        let src = inbox_file(&base, "note.txt");
        let resolver_runtime = runtime.clone();
        let resolver = tokio::spawn(async move {
            for _ in 0..50_000 {
                let pending = resolver_runtime.pending_confirmations();
                if let Some(first) = pending.first() {
                    resolver_runtime.resolve_confirmation(&first.id, true);
                    return;
                }
                tokio::task::yield_now().await;
            }
            panic!("the first run must ask for a confirmation");
        });
        let outcome = runtime
            .execute_run("run_1", "evt_1", &rule, &wf, &src)
            .await
            .unwrap();
        resolver.await.unwrap();
        assert!(!outcome.failed, "the approved run must succeed");
        assert!(
            !runtime.confirmation_was_approved("evt_1", &rule.id, &wf.id),
            "the approval is removed when the run succeeds"
        );
    }
}
