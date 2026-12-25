//! Comprobación de las especificaciones contra el código, sobre una copia privada.

use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use futures::stream::{self, StreamExt, TryStreamExt};
use harness_agents::{Access, AgentError, AgentRequest, ModelChoice};
use harness_runner::kill_leftovers;
use harness_workspace::{Workspace, WorkspaceError};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::drift::{
    parse_requirements, CapabilityDrift, Difference, DifferenceKind, DriftProgress, DriftReport,
};
use crate::findings::{collapse_whitespace, quote_is_valid};
use crate::model::{now_rfc3339, CallRecord, CoreError, ProjectConfig, Role};
use crate::prompts::drift as drift_prompt;

use super::calls::agent_help;
use super::draft::parse_json_reply;
use super::{Engine, PhaseError};

/// Capacidades que se comprueban a la vez.
const PARALLEL: usize = 2;
const UNVERIFIABLE: &str = "El agente no dio una respuesta que se pueda comprobar.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DriftOutput {
    differences: Vec<Difference>,
}

fn drift_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "additionalProperties": false,
        "required": ["differences"],
        "properties": {
            "differences": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": [
                        "requirement", "kind", "priority", "summary", "evidence", "action"
                    ],
                    "properties": {
                        "requirement": { "type": "string" },
                        "kind": { "type": "string", "enum": ["missing", "deviation"] },
                        "priority": { "type": "string", "enum": ["high", "medium", "low"] },
                        "summary": { "type": "string" },
                        "evidence": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["path", "quote"],
                                "properties": {
                                    "path": { "type": "string" },
                                    "quote": { "type": "string" }
                                }
                            }
                        },
                        "action": { "type": "string", "enum": ["code", "spec"] }
                    }
                }
            }
        }
    })
}

/// Lo que comparten las llamadas de una comprobación.
struct Check<'a> {
    engine: &'a Engine,
    project_id: &'a str,
    ws: &'a Workspace,
    commit: &'a str,
    procs: &'a Path,
    choice: &'a ModelChoice,
    cancel: &'a CancellationToken,
    calls: Mutex<Vec<CallRecord>>,
    /// Error que impide empezar las capacidades que faltan.
    unavailable: Mutex<Option<String>>,
}

impl Check<'_> {
    async fn capability(
        &self,
        name: &str,
        requirements: &[String],
    ) -> Result<Result<Vec<Difference>, String>, CoreError> {
        if let Some(error) = lock(&self.unavailable).clone() {
            return Ok(Err(error));
        }
        let prompt = drift_prompt(name, requirements)?;
        let mut rejected: Option<String> = None;
        for _ in 0..2 {
            if self.cancel.is_cancelled() {
                return Err(CoreError::Cancelled);
            }
            let prompt = match &rejected {
                Some(reason) => format!(
                    "{prompt}\nTu respuesta anterior no se pudo usar: {reason}\nCorrígela.\n"
                ),
                None => prompt.clone(),
            };
            let request = AgentRequest {
                choice: self.choice.clone(),
                access: Access::ReadOnly,
                cwd: self.ws.work(),
                prompt,
                schema: Some(drift_schema()),
                timeout: self.engine.limits.reviewer,
                proc_dir: Some(self.procs.to_path_buf()),
            };
            let (result, record) = self
                .engine
                .measured_call(Role::Reviewer, None, request, self.cancel)
                .await;
            self.engine
                .store
                .append_drift_call(self.project_id, &record)?;
            lock(&self.calls).push(record);
            rejected = Some(match result {
                Ok(reply) => match parse_json_reply::<DriftOutput>(&reply) {
                    Ok(output) => {
                        let reported = !output.differences.is_empty();
                        let valid = self.validate(output, requirements).await?;
                        if !reported || !valid.is_empty() {
                            return Ok(Ok(valid));
                        }
                        "ninguna diferencia nombra un requisito de la lista con un resumen y, si el código hace otra cosa, una cita literal de un archivo fuera de openspec/".to_owned()
                    }
                    Err(reason) => reason,
                },
                Err(AgentError::InvalidReply(reason)) => reason,
                Err(AgentError::Cancelled) => return Err(CoreError::Cancelled),
                Err(err) => {
                    let message = match agent_help("El agente", &err) {
                        PhaseError::Help { reason, detail } => format!("{reason}: {detail}"),
                        _ => err.to_string(),
                    };
                    if matches!(
                        err,
                        AgentError::NotInstalled | AgentError::ModelUnavailable(_)
                    ) {
                        *lock(&self.unavailable) = Some(message.clone());
                    }
                    return Ok(Err(message));
                }
            });
        }
        Ok(Err(UNVERIFIABLE.to_owned()))
    }

    /// Deja solo las diferencias y las pruebas que se pueden comprobar.
    async fn validate(
        &self,
        output: DriftOutput,
        requirements: &[String],
    ) -> Result<Vec<Difference>, CoreError> {
        let mut valid = Vec::new();
        for mut difference in output.differences {
            if !requirements.contains(&difference.requirement)
                || difference.summary.trim().is_empty()
            {
                continue;
            }
            let claimed = std::mem::take(&mut difference.evidence);
            if difference.kind == DifferenceKind::Deviation {
                for evidence in claimed {
                    if evidence.path.starts_with("openspec/") {
                        continue;
                    }
                    let Some(bytes) = self.ws.read_at(self.commit, &evidence.path).await? else {
                        continue;
                    };
                    let content = collapse_whitespace(&String::from_utf8_lossy(&bytes));
                    if quote_is_valid(&evidence.quote, &[content]) {
                        difference.evidence.push(evidence);
                    }
                }
                if difference.evidence.is_empty() {
                    continue;
                }
            }
            valid.push(difference);
        }
        valid.sort_by_key(|difference| difference.priority);
        Ok(valid)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Termina los procesos que queden y borra la copia; si no puede terminarlos,
/// no borra nada.
fn remove_work(dir: &Path) -> Result<(), CoreError> {
    kill_leftovers(&dir.join("procs"))?;
    match fs::remove_dir_all(dir.join("work")) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

impl Engine {
    /// Compara cada capacidad de `openspec/specs/` con el código de la rama de
    /// partida y guarda el informe. No toca el repositorio del usuario.
    pub async fn check_drift(
        &self,
        project_id: &str,
        project: &ProjectConfig,
        choice: ModelChoice,
        cancel: &CancellationToken,
        on_progress: &(dyn Fn(DriftProgress) + Send + Sync),
    ) -> Result<DriftReport, CoreError> {
        let _lock = self.store.lock_drift(project_id)?;
        let dir = self.store.drift_dir(project_id)?;
        remove_work(&dir)?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir.join("procs"))?;
        let result = self
            .drift_in(&dir, project_id, project, choice, cancel, on_progress)
            .await;
        let removed = remove_work(&dir);
        let report = result?;
        removed?;
        self.store.save_drift_report(project_id, &report)?;
        Ok(report)
    }

    async fn drift_in(
        &self,
        dir: &Path,
        project_id: &str,
        project: &ProjectConfig,
        choice: ModelChoice,
        cancel: &CancellationToken,
        on_progress: &(dyn Fn(DriftProgress) + Send + Sync),
    ) -> Result<DriftReport, CoreError> {
        let procs = dir.join("procs");
        let (ws, info) = Workspace::create(
            dir.join("work"),
            &project.repo,
            &project.base_branch,
            "harness/drift",
            cancel,
            Some(&procs),
        )
        .await
        .map_err(|err| match err {
            WorkspaceError::Cancelled => CoreError::Cancelled,
            other => other.into(),
        })?;
        ws.shield()?;

        let commit = info.base_commit;
        let mut specs = Vec::new();
        for path in ws.list_at(&commit, "openspec/specs").await? {
            let Some(name) = path
                .strip_prefix("openspec/specs/")
                .and_then(|rest| rest.strip_suffix("/spec.md"))
                .filter(|name| !name.contains('/'))
            else {
                continue;
            };
            let bytes = ws.read_at(&commit, &path).await?.unwrap_or_default();
            let requirements = parse_requirements(&String::from_utf8_lossy(&bytes));
            specs.push((name.to_owned(), requirements));
        }
        if specs.is_empty() {
            return Err(CoreError::NoSpecs);
        }
        specs.sort();

        let total = specs.iter().filter(|(_, list)| !list.is_empty()).count();
        let done = AtomicUsize::new(0);
        on_progress(DriftProgress { done: 0, total });
        let check = Check {
            engine: self,
            project_id,
            ws: &ws,
            commit: &commit,
            procs: &procs,
            choice: &choice,
            cancel,
            calls: Mutex::new(Vec::new()),
            unavailable: Mutex::new(None),
        };
        let (check_ref, done_ref) = (&check, &done);
        let pending: Vec<_> = specs
            .into_iter()
            .map(|(name, requirements)| async move {
                let mut capability = CapabilityDrift {
                    name,
                    requirements: requirements.len(),
                    error: None,
                    differences: Vec::new(),
                };
                if !requirements.is_empty() {
                    match check_ref
                        .capability(&capability.name, &requirements)
                        .await?
                    {
                        Ok(differences) => capability.differences = differences,
                        Err(error) => capability.error = Some(error),
                    }
                    let done = done_ref.fetch_add(1, Ordering::SeqCst) + 1;
                    on_progress(DriftProgress { done, total });
                }
                Ok::<_, CoreError>(capability)
            })
            .collect();
        // Se esperan todas, también tras un fallo, para no dejar llamadas a medias.
        let finished: Vec<Result<CapabilityDrift, CoreError>> = stream::iter(pending)
            .buffer_unordered(PARALLEL)
            .collect()
            .await;
        ws.unshield()?;
        if cancel.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        let mut capabilities: Vec<CapabilityDrift> = stream::iter(finished).try_collect().await?;
        capabilities.sort_by(|a, b| a.name.cmp(&b.name));

        let mut checked = capabilities.iter().filter(|item| item.requirements > 0);
        if let Some(error) = checked.clone().next().and_then(|item| item.error.clone()) {
            if checked.all(|item| item.error.is_some()) {
                return Err(CoreError::DriftFailed(error));
            }
        }

        let calls = std::mem::take(&mut *lock(&check.calls));
        Ok(DriftReport {
            created_at: now_rfc3339()?,
            branch: project.base_branch.clone(),
            commit,
            choice,
            capabilities,
            calls,
        })
    }

    /// Termina los procesos y borra las copias que dejó una comprobación cortada.
    pub(super) fn recover_drift(&self) {
        for id in self.store.drift_projects() {
            // Ocupada: otra instancia la está usando.
            let Ok(_lock) = self.store.lock_drift(&id) else {
                continue;
            };
            if let Ok(dir) = self.store.drift_dir(&id) {
                let _ = remove_work(&dir);
            }
        }
    }
}
