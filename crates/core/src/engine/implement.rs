//! Fase de implementación: una tarea por vez, con un reintento correctivo.

use std::path::Path;

use harness_agents::{Access, AgentError};
use harness_workspace::Workspace;
use tokio_util::sync::CancellationToken;

use crate::checks::{failure_text, regressions, run_checks, tail_chars, OUTPUT_TAIL_CHARS};
use crate::findings::{extended_tests, modified_tests};
use crate::model::{CheckResult, CoreError, EventKind, Phase, ResultSummary, Run};
use crate::openspec::OpenSpec;
use crate::prompts::implement;

use super::calls::{agent_help, CallReply};
use super::{reset_worktree, ws_help, Engine, PhaseError, PhaseResult};

pub(super) async fn build_result(
    ws: &Workspace,
    base: &str,
    checks: Vec<CheckResult>,
) -> PhaseResult<ResultSummary> {
    let diff = ws
        .diff(base)
        .await
        .map_err(|err| ws_help("No se pudo leer el resultado desde git", err))?;
    let tests = modified_tests(&diff.files);
    let extended = extended_tests(&diff.files);
    Ok(ResultSummary {
        files: diff.files,
        modified_tests: tests,
        extended_tests: extended,
        checks,
    })
}

enum AttemptOutcome {
    Success {
        commit: String,
        checks: Vec<CheckResult>,
    },
    Failed(String),
}

fn task_failure(run: &Run, task_index: usize) -> PhaseResult<()> {
    if run
        .change
        .as_ref()
        .and_then(|change| change.tasks.get(task_index))
        .is_none()
    {
        return Err(PhaseError::help(
            "Falta la tarea a implementar",
            format!("la ejecución no tiene la tarea {}", task_index + 1),
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn attempt_task(
    engine: &Engine,
    run: &mut Run,
    ws: &Workspace,
    task_index: usize,
    attempt: u8,
    cancel: &CancellationToken,
    procs: &Path,
) -> PhaseResult<AttemptOutcome> {
    task_failure(run, task_index)?;
    let change = run.change.as_ref().ok_or_else(|| {
        PhaseError::help("Falta el cambio redactado", "la ejecución no tiene cambio")
    })?;
    let task =
        change.tasks.get(task_index).cloned().ok_or_else(|| {
            PhaseError::help("Falta la tarea a implementar", "índice fuera de rango")
        })?;
    let failure = if attempt == 2 {
        task.last_failure.as_deref()
    } else {
        None
    };
    let prompt = implement(
        change,
        task_index + 1,
        change.tasks.len(),
        &task,
        &run.project.checks,
        failure,
    )
    .map_err(|err| {
        PhaseError::help(
            "No se pudo preparar el prompt del implementador",
            err.to_string(),
        )
    })?;

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    ws.shield()
        .map_err(|err| ws_help("No se pudo proteger la copia privada", err))?;

    let choice = run.models.implementer.clone();
    let call = match engine
        .call_agent(
            &run.id,
            "Implementador",
            crate::model::Role::Implementer,
            choice,
            Access::EditFiles,
            ws.work(),
            prompt,
            None,
            engine.limits.implementer,
            cancel,
        )
        .await
    {
        Ok(call) => call,
        Err(err) => {
            let _ = ws.unshield();
            return Err(PhaseError::Store(err));
        }
    };
    let unshield = ws.unshield();
    run.calls.push(call.record);

    if matches!(call.reply, CallReply::Cancelled) {
        let _ = unshield;
        return Err(PhaseError::Cancelled);
    }
    if let Err(err) = unshield {
        return Err(ws_help("No se pudo restaurar la copia privada", err));
    }
    match call.reply {
        CallReply::Agent(AgentError::Cancelled) => return Err(PhaseError::Cancelled),
        CallReply::Agent(err) => return Err(agent_help("Implementador", &err)),
        CallReply::Reply(_) => {}
        CallReply::Cancelled => return Err(PhaseError::Cancelled),
    }
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    let warnings = ws
        .sanitize_edits()
        .await
        .map_err(|err| ws_help("No se pudieron sanear las ediciones del implementador", err))?;
    for warning in warnings {
        engine.event(&run.id, EventKind::Warning, &warning)?;
    }
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    let changed = ws
        .changed_files()
        .await
        .map_err(|err| ws_help("No se pudo comprobar la copia tras el implementador", err))?;
    if changed.is_empty() {
        return Ok(AttemptOutcome::Failed(
            "El agente no modificó ningún archivo de la copia.".to_owned(),
        ));
    }

    ws.stage_all()
        .await
        .map_err(|err| ws_help("No se pudo preparar la copia para las comprobaciones", err))?;

    let timeout = std::time::Duration::from_secs(run.project.check_timeout_secs);
    let search_path = engine.search_path()?;
    let results = match run_checks(
        &ws.work(),
        &run.project.checks,
        &run.baseline,
        timeout,
        &search_path,
        cancel,
        Some(procs),
    )
    .await
    {
        Ok(results) => results,
        Err(CoreError::Cancelled) => return Err(PhaseError::Cancelled),
        Err(err) => {
            return Err(PhaseError::help(
                "No se pudieron ejecutar las comprobaciones",
                err.to_string(),
            ))
        }
    };

    ws.discard_unstaged().await.map_err(|err| {
        ws_help(
            "No se pudieron descartar los archivos generados por las comprobaciones",
            err,
        )
    })?;
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    let failed = regressions(&results);
    if !failed.is_empty() {
        return Ok(AttemptOutcome::Failed(failure_text(&failed)));
    }

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    let Some(change_id) = run.change.as_ref().map(|change| change.id.clone()) else {
        return Err(PhaseError::help(
            "Falta el cambio redactado",
            "la ejecución no tiene cambio que marcar",
        ));
    };
    OpenSpec::mark_task(&ws.work(), &change_id, task_index + 1, &task.title).map_err(|err| {
        PhaseError::help("No se pudo marcar la tarea en tasks.md", err.to_string())
    })?;
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    let commit = ws
        .commit(&task.title)
        .await
        .map_err(|err| ws_help("No se pudo guardar la tarea", err))?;
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    Ok(AttemptOutcome::Success {
        commit,
        checks: results,
    })
}

pub(super) async fn implementing(
    engine: &Engine,
    run: &mut Run,
    phase: &Phase,
    cancel: &CancellationToken,
    procs: &Path,
    keep_edits: &mut bool,
) -> PhaseResult<()> {
    let Phase::Implementing { task, attempt } = phase else {
        return Ok(());
    };
    let task_index = *task;
    let attempt = *attempt;
    let preserve_edits = std::mem::take(keep_edits);

    let Some(head) = run.head.clone() else {
        return Err(PhaseError::help(
            "Falta el commit de la tarea",
            "la ejecución no tiene head guardado",
        ));
    };
    let workspace_dir = engine
        .store
        .workspace_dir(&run.id)
        .map_err(PhaseError::Store)?;
    let ws = Workspace::open(workspace_dir);
    ws.unshield()
        .map_err(|err| ws_help("No se pudo restaurar la copia privada", err))?;
    if !preserve_edits {
        reset_worktree(engine, &run.id, &ws, &head).await?;
    }

    let Some(title) = run
        .change
        .as_ref()
        .and_then(|change| change.tasks.get(task_index))
        .map(|task| task.title.clone())
    else {
        return Err(PhaseError::help(
            "Falta la tarea a implementar",
            format!("la ejecución no tiene la tarea {}", task_index + 1),
        ));
    };

    let outcome = attempt_task(engine, run, &ws, task_index, attempt, cancel, procs).await?;
    match outcome {
        AttemptOutcome::Success { commit, checks } => {
            let Some(base) = run.base_commit.clone() else {
                return Err(PhaseError::help(
                    "Falta el commit de partida",
                    "la ejecución no tiene base_commit guardado",
                ));
            };
            let result = build_result(&ws, &base, checks).await?;
            {
                let Some(change) = run.change.as_mut() else {
                    return Err(PhaseError::help(
                        "Falta el cambio redactado",
                        "la ejecución no tiene cambio",
                    ));
                };
                let Some(task) = change.tasks.get_mut(task_index) else {
                    return Err(PhaseError::help(
                        "Falta la tarea a implementar",
                        "índice fuera de rango",
                    ));
                };
                task.commit = Some(commit.clone());
                task.last_failure = None;
            }
            run.head = Some(commit);
            run.result = Some(result);
            let total = run
                .change
                .as_ref()
                .map(|change| change.tasks.len())
                .unwrap_or(0);
            if task_index + 1 < total {
                run.phase = Phase::Implementing {
                    task: task_index + 1,
                    attempt: 1,
                };
            } else {
                run.phase = Phase::ReviewingDiff;
            }
            engine.event(
                &run.id,
                EventKind::Info,
                &format!("Tarea {} completada: {title}", task_index + 1),
            )?;
            Ok(())
        }
        AttemptOutcome::Failed(text) => {
            let text = tail_chars(&text, OUTPUT_TAIL_CHARS);
            {
                let Some(change) = run.change.as_mut() else {
                    return Err(PhaseError::help(
                        "Falta el cambio redactado",
                        "la ejecución no tiene cambio",
                    ));
                };
                let Some(task) = change.tasks.get_mut(task_index) else {
                    return Err(PhaseError::help(
                        "Falta la tarea a implementar",
                        "índice fuera de rango",
                    ));
                };
                task.last_failure = Some(text.clone());
            }
            if attempt == 1 {
                run.phase = Phase::Implementing {
                    task: task_index,
                    attempt: 2,
                };
                *keep_edits = true;
                engine.event(
                    &run.id,
                    EventKind::Warning,
                    &format!(
                        "La tarea {} falló en el primer intento; se reintenta con las ediciones",
                        task_index + 1
                    ),
                )?;
                Ok(())
            } else {
                Err(PhaseError::help(
                    format!("La tarea {} falló en el segundo intento", task_index + 1),
                    text,
                ))
            }
        }
    }
}
