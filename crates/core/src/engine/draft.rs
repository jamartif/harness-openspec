//! Fase de redacción del borrador de OpenSpec.

use std::path::Path;

use harness_agents::{Access, AgentError, AgentReply};
use harness_workspace::{Workspace, WorkspaceError};
use tokio_util::sync::CancellationToken;

use crate::model::{Change, Check, CoreError, EventKind, Finding, Phase, Role, Run, RunKind, Task};
use crate::openspec::{
    available_change_id, check_draft, draft_schema, normalize_files, write_draft, DraftOutput,
    DraftRules, DraftStage, OpenSpec, REPRODUCTION_TASK_TITLE,
};
use crate::prompts::{
    draft, draft_bug, draft_feedback_from_comment, draft_feedback_from_findings,
    draft_feedback_from_validation,
};

use super::calls::{agent_help, CallReply};
use super::{Engine, PhaseError, PhaseResult};

const PREVIOUS_REPLY_CHARS: usize = 20_000;

fn ws_help(reason: &str, err: WorkspaceError) -> PhaseError {
    PhaseError::help(reason, err.to_string())
}

fn parse_draft_reply(reply: &AgentReply) -> Result<DraftOutput, String> {
    if let Some(value) = &reply.json {
        serde_json::from_value(value.clone())
            .map_err(|err| format!("el JSON no tiene el esquema esperado: {err}"))
    } else {
        let text = reply.text.trim();
        if text.is_empty() {
            return Err("la respuesta no contiene JSON".to_owned());
        }
        serde_json::from_str(text).map_err(|err| format!("la respuesta no es JSON válido: {err}"))
    }
}

fn base_feedback(run: &Run) -> String {
    let Some(change) = &run.change else {
        return String::new();
    };
    if let Some(feedback) = &run.spec_feedback {
        return draft_feedback_from_comment(&change.id, &feedback.comment, feedback.after_code);
    }
    if run.redrafted {
        let Some(last_round) = run.spec_reviews.iter().map(|review| review.round).max() else {
            return String::new();
        };
        let findings: Vec<Finding> = run
            .spec_reviews
            .iter()
            .filter(|review| review.round == last_round)
            .flat_map(|review| {
                review
                    .findings
                    .iter()
                    .filter(|finding| finding.blocking)
                    .cloned()
            })
            .collect();
        if !findings.is_empty() {
            return draft_feedback_from_findings(&change.id, &findings);
        }
    }
    String::new()
}

struct DraftSuccess {
    change: Change,
    head: String,
    warnings: Vec<String>,
}

struct RetryInfo {
    reason: &'static str,
    errors: String,
    previous: String,
    wrote: bool,
}

enum DraftAttempt {
    Done(Box<DraftSuccess>),
    Retry(RetryInfo),
}

fn draft_stage(run: &Run) -> DraftStage {
    if run.reproduction.is_some() {
        DraftStage::Reproduced
    } else if run.result.is_some() {
        DraftStage::CodeDone
    } else {
        DraftStage::Fresh
    }
}

fn draft_rules(run: &Run) -> DraftRules {
    DraftRules {
        kind: run.kind,
        passing_checks: run
            .baseline
            .iter()
            .filter(|result| result.passed)
            .map(|result| result.name.clone())
            .collect(),
        stage: draft_stage(run),
    }
}

fn passing_checks(run: &Run, rules: &DraftRules) -> Vec<Check> {
    run.project
        .checks
        .iter()
        .filter(|check| rules.passing_checks.contains(&check.name))
        .cloned()
        .collect()
}

#[allow(clippy::too_many_arguments)]
async fn attempt_draft(
    engine: &Engine,
    run: &mut Run,
    ws: &Workspace,
    head: &str,
    openspec: &OpenSpec,
    schema: &serde_json::Value,
    rules: &DraftRules,
    retry: Option<&(String, String)>,
    cancel: &CancellationToken,
    procs: &Path,
) -> PhaseResult<DraftAttempt> {
    let mut feedback = base_feedback(run);
    if let Some((errors, previous)) = retry {
        let trimmed: String = previous.chars().take(PREVIOUS_REPLY_CHARS).collect();
        let validation = draft_feedback_from_validation(errors, &trimmed);
        if !feedback.is_empty() {
            feedback.push_str("\n\n");
        }
        feedback.push_str(&validation);
    }
    let prompt = if run.kind == RunKind::Bug {
        let checks = passing_checks(run, rules);
        draft_bug(&run.request, &checks, rules.stage, &feedback)
    } else {
        draft(&run.request, &feedback)
    }
    .map_err(|err| {
        PhaseError::help(
            "No se pudo preparar el prompt del redactor",
            err.to_string(),
        )
    })?;

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    ws.shield()
        .map_err(|err| ws_help("No se pudo proteger la copia privada", err))?;

    let choice = run.models.drafter.clone();
    let call = match engine
        .call_agent(
            &run.id,
            "Redactor",
            Role::Drafter,
            choice,
            Access::ReadOnly,
            ws.work(),
            prompt,
            Some(schema.clone()),
            engine.limits.drafter,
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

    let reply = match call.reply {
        CallReply::Cancelled => return Err(PhaseError::Cancelled),
        CallReply::Agent(AgentError::Cancelled) => return Err(PhaseError::Cancelled),
        CallReply::Agent(AgentError::InvalidReply(message)) => {
            return Ok(DraftAttempt::Retry(RetryInfo {
                reason: "El redactor devolvió una respuesta no válida",
                errors: message,
                previous: String::new(),
                wrote: false,
            }));
        }
        CallReply::Agent(err) => return Err(agent_help("Redactor", &err)),
        CallReply::Reply(reply) => reply,
    };

    let changed = ws
        .changed_files()
        .await
        .map_err(|err| ws_help("No se pudo comprobar la copia tras el redactor", err))?;
    if !changed.is_empty() {
        let paths: Vec<String> = changed.iter().map(|file| file.path.clone()).collect();
        ws.reset(head)
            .await
            .map_err(|err| ws_help("No se pudo limpiar la copia tras el redactor", err))?;
        engine.event(
            &run.id,
            EventKind::Warning,
            &format!(
                "El redactor modificó la copia; se descartan: {}",
                paths.join(", ")
            ),
        )?;
    }

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    let draft = match parse_draft_reply(&reply) {
        Ok(draft) => draft,
        Err(errors) => {
            return Ok(DraftAttempt::Retry(RetryInfo {
                reason: "El redactor devolvió una respuesta no válida",
                errors,
                previous: reply.text,
                wrote: false,
            }));
        }
    };

    let errors = check_draft(&draft, rules);
    if !errors.is_empty() {
        return Ok(DraftAttempt::Retry(RetryInfo {
            reason: "El borrador no es válido",
            errors: errors.join("\n"),
            previous: reply.text,
            wrote: false,
        }));
    }

    let mut tasks = Vec::with_capacity(draft.tasks.len() + 1);
    let mut warnings = Vec::new();
    if run.kind == RunKind::Bug {
        if let Some(reproduction) = &draft.reproduction {
            let (files, task_warnings) = normalize_files(&reproduction.files);
            warnings.extend(task_warnings);
            tasks.push(Task {
                title: REPRODUCTION_TASK_TITLE.to_owned(),
                instructions: reproduction.instructions.clone(),
                files,
                commit: None,
                last_failure: None,
                reproduces: reproduction.checks.clone(),
                may_edit_reproduction: false,
            });
        }
    }
    let may_edit_reproduction = run.reproduction.is_some();
    for task in &draft.tasks {
        let (files, task_warnings) = normalize_files(&task.files);
        warnings.extend(task_warnings);
        tasks.push(Task {
            title: task.title.clone(),
            instructions: task.instructions.clone(),
            files,
            commit: None,
            last_failure: None,
            reproduces: Vec::new(),
            may_edit_reproduction,
        });
    }

    let (change_id, previous_id) = match &run.change {
        Some(existing) => (existing.id.clone(), Some(existing.id.clone())),
        None => (available_change_id(&ws.work(), &draft.change_id), None),
    };

    write_draft(
        &ws.work(),
        &change_id,
        previous_id.as_deref(),
        &draft,
        rules,
    )
    .map_err(|err| PhaseError::help("No se pudo escribir el borrador", err.to_string()))?;
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    match openspec
        .validate(&ws.work(), &change_id, cancel, Some(procs))
        .await
    {
        Ok(errors) if !errors.is_empty() => {
            return Ok(DraftAttempt::Retry(RetryInfo {
                reason: "El borrador no supera la validación de OpenSpec",
                errors: errors.join("\n"),
                previous: reply.text,
                wrote: true,
            }));
        }
        Ok(_) => {}
        Err(CoreError::Cancelled) => return Err(PhaseError::Cancelled),
        Err(err) => {
            return Err(PhaseError::help(
                "No se pudo validar el borrador con OpenSpec",
                err.to_string(),
            ));
        }
    }

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    let message = format!("docs(openspec): {}", draft.title);
    let new_head = ws
        .commit(&message)
        .await
        .map_err(|err| ws_help("No se pudo guardar el borrador", err))?;
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    let (diagnosis, no_reproduction_reason) = if run.kind == RunKind::Bug {
        (
            draft.diagnosis,
            draft
                .no_reproduction_reason
                .filter(|reason| !reason.trim().is_empty()),
        )
    } else {
        (None, None)
    };
    let change = Change {
        id: change_id,
        title: draft.title,
        skip_specs: draft.skip_specs,
        open_questions: draft.open_questions,
        diagnosis,
        overview: draft.overview,
        no_reproduction_reason,
        tasks,
    };
    Ok(DraftAttempt::Done(Box::new(DraftSuccess {
        change,
        head: new_head,
        warnings,
    })))
}

pub(super) async fn drafting(
    engine: &Engine,
    run: &mut Run,
    cancel: &CancellationToken,
    procs: &Path,
) -> PhaseResult<()> {
    let Some(head) = run.head.clone() else {
        return Err(PhaseError::help(
            "Falta el commit de partida de la copia",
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
    let discarded = ws
        .reset(&head)
        .await
        .map_err(|err| ws_help("No se pudo reiniciar la copia privada", err))?;
    if !discarded.is_empty() {
        engine.event(
            &run.id,
            EventKind::Warning,
            &format!(
                "Se descartan cambios pendientes de la copia: {}",
                discarded.join(", ")
            ),
        )?;
    }

    let openspec = OpenSpec::locate(&engine.dirs)
        .map_err(|err| PhaseError::help("No se encontró OpenSpec", err.to_string()))?;
    let schema = draft_schema(run.kind);
    let rules = draft_rules(run);

    let mut retry: Option<(String, String)> = None;
    let mut need_reset = false;
    for attempt in 0..=1 {
        if need_reset {
            ws.reset(&head)
                .await
                .map_err(|err| ws_help("No se pudo limpiar la copia antes de reintentar", err))?;
        }
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
        match attempt_draft(
            engine,
            run,
            &ws,
            &head,
            &openspec,
            &schema,
            &rules,
            retry.as_ref(),
            cancel,
            procs,
        )
        .await?
        {
            DraftAttempt::Done(done) => {
                for warning in &done.warnings {
                    engine.event(&run.id, EventKind::Warning, warning)?;
                }
                run.change = Some(done.change);
                run.head = Some(done.head);
                run.phase = Phase::ReviewingSpec;
                run.spec_feedback = None;
                return Ok(());
            }
            DraftAttempt::Retry(info) => {
                if attempt == 1 {
                    return Err(PhaseError::help(info.reason, info.errors));
                }
                need_reset = info.wrote;
                retry = Some((info.errors, info.previous));
            }
        }
    }
    Err(PhaseError::help(
        "El borrador no es válido",
        "se agotaron los reintentos de redacción",
    ))
}
