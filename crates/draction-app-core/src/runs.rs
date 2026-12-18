use anyhow::Result;
use chrono::Utc;
use draction_domain::ids;
use draction_domain::rule::{Condition, GroupMode, Rule, ThenAction};
use draction_domain::workflow::Workflow;
use draction_engine::workflow_engine::WorkflowEngine;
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
    /// True when the safety gate blocked the run (path scope or dangerous
    /// node). Such a run is never auto-retried.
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
            .run_workflow(run_id, event_id, rule, workflow, work_dir)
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
    async fn run_workflow(
        &self,
        run_id: &str,
        event_id: &str,
        rule: &Rule,
        workflow: &Workflow,
        work_dir: &Path,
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
            Ok(None) => {}
            // A node could not state its write targets: fail the run before
            // any node runs (step 7-1e).
            Err(e) => return Err(e),
        }

        let registry = draction_engine::default_registry();
        let engine = WorkflowEngine::new(registry).with_write_guard(safety::write_guard(scopes));

        match engine
            .execute(run_id, event_id, &expanded, &work_dir.to_string_lossy())
            .await
        {
            Ok(artifacts) => {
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

                Ok(RunOutcome {
                    run_id: Some(run_id.to_string()),
                    rule_id: Some(rule.id.clone()),
                    action: Some(summary),
                    failed: false,
                    safety_blocked: false,
                    final_path,
                })
            }
            Err(error) => {
                // A write-guard rejection carries the SafetyBlock; anything
                // else is an ordinary workflow error.
                let (error_payload, safety_blocked) =
                    if let Some(block) = error.downcast_ref::<safety::SafetyBlock>() {
                        (block.error_payload(), true)
                    } else {
                        (
                            json!({
                                "code": "WORKFLOW_ERROR",
                                "message": error.to_string(),
                                "retryable": false,
                            }),
                            false,
                        )
                    };
                self.record_failed_run(run_id, event_id, rule, workflow, error_payload, safety_blocked)
            }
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
        self.db.update_run_status(
            run_id,
            "failed",
            Some(&Utc::now().to_rfc3339()),
            Some(&error_payload.to_string()),
            Some("[]"),
        )?;

        self.event_bus.emit(Envelope {
            channel: "events".to_string(),
            payload: json!({
                "type": "RUN_FAILED",
                "runId": run_id,
                "eventId": event_id,
                "ruleId": rule.id,
                "workflowId": workflow.id,
                "failedNodeId": null,
                "error": error_payload,
                "partialArtifacts": [],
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

    /// [`retry_run`](Self::retry_run) with a typed error the HTTP retry handler
    /// can map to a status code. This is the single retry path: it goes through
    /// [`execute_run`](Self::execute_run), so the safety gate and parameter
    /// expansion always run.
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

        let work_dir = event_file_path(&event.files_json)
            .map(|raw| expand_path(&self.base_dir, &raw))
            .ok_or_else(|| E::Internal("Event carries no file path".to_string()))?;

        if !work_dir.exists() {
            return Err(E::BadRequest(format!(
                "Cannot retry: file no longer exists: {}",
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
        let outcome = self
            .execute_run(&new_run_id, &run.event_id, &rule, &workflow, &work_dir)
            .await
            .map_err(|e| E::Internal(e.to_string()))?;

        outcome
            .run_id
            .ok_or_else(|| E::Internal("Retry produced no run".to_string()))
    }

    /// Runs joined with their event's file name/path and the matched rule's name.
    pub async fn list_runs_detailed(&self, limit: u32, offset: u32) -> Result<Vec<RunDetail>> {
        let rows = self.db.list_runs(None, limit, offset)?;
        let rules = ensure_rules(&self.base_dir).await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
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

            out.push(RunDetail {
                summary: RunSummary::from(row),
                file_name,
                file_path,
                rule_name,
            });
        }
        Ok(out)
    }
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
}
