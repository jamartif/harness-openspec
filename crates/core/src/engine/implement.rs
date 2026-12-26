//! Fase de implementación: una tarea por vez, con un reintento correctivo y,
//! si el proyecto lo tiene, un tercero con el modelo de refuerzo.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use harness_agents::{Access, AgentError, ModelChoice};
use harness_skills::Snapshot;
use harness_workspace::{ChangeStatus, Workspace};
use tokio_util::sync::CancellationToken;

use crate::checks::{
    failure_text, regressions, run_checks, run_command, tail_chars, OUTPUT_TAIL_CHARS,
};
use crate::findings::{extended_tests, is_test_path, modified_tests};
use crate::model::{
    AttemptRecord, CheckResult, CoreError, EventKind, Finding, Phase, Reproduction, ResultSummary,
    Role, Run, RunAgent, RunKind, Task,
};
use crate::openspec::OpenSpec;
use crate::prompts::{
    implement, reproduce, reproduction_note, review_reproduction as review_reproduction_prompt,
};

use super::agents;
use super::calls::{agent_help, choice_text, CallReply};
use super::review_common::{
    collect_change_files, collect_reproduction_code_files, prepare_folder, run_reviewer,
    write_review_file,
};
use super::review_diff::strip_env_sections;
use super::skills;
use super::{reset_worktree, ws_help, Engine, PhaseError, PhaseResult};

pub(super) async fn build_result(
    ws: &Workspace,
    base: &str,
    head: &str,
    checks: Vec<CheckResult>,
    reproduction: Option<&Reproduction>,
) -> PhaseResult<ResultSummary> {
    let diff = ws
        .diff(base)
        .await
        .map_err(|err| ws_help("No se pudo leer el resultado desde git", err))?;
    let tests = modified_tests(&diff.files);
    let extended = extended_tests(&diff.files);
    let mut reproduction_changed = false;
    if let Some(reproduction) = reproduction {
        for path in &reproduction.test_files {
            let before = ws
                .blob_at(&reproduction.commit, path)
                .await
                .map_err(|err| ws_help("No se pudo comparar el test de la reproducción", err))?;
            let after = ws
                .blob_at(head, path)
                .await
                .map_err(|err| ws_help("No se pudo comparar el test de la reproducción", err))?;
            if before != after {
                reproduction_changed = true;
                break;
            }
        }
    }
    Ok(ResultSummary {
        files: diff.files,
        modified_tests: tests,
        extended_tests: extended,
        reproduction_changed,
        checks,
    })
}

enum AttemptOutcome {
    Success {
        commit: String,
        checks: Vec<CheckResult>,
        reproduction: Option<Reproduction>,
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

fn blocking_findings_text(findings: &[Finding]) -> String {
    let mut text = String::new();
    for finding in findings {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&format!(
            "Cita: «{}»\nProblema: {}\nSugerencia: {}",
            finding.quote, finding.problem, finding.suggestion
        ));
    }
    text
}

async fn review_reproduction(
    engine: &Engine,
    run: &mut Run,
    ws: &Workspace,
    task: &Task,
    results: &[CheckResult],
    cancel: &CancellationToken,
) -> PhaseResult<Option<String>> {
    let Some(base) = run.base_commit.clone() else {
        return Err(PhaseError::help(
            "Falta el commit de partida",
            "la ejecución no tiene base_commit guardado",
        ));
    };
    let Some(change_id) = run.change.as_ref().map(|change| change.id.clone()) else {
        return Err(PhaseError::help(
            "Falta el cambio redactado",
            "la ejecución no tiene propuesta que revisar",
        ));
    };

    let change_entries = collect_change_files(engine, &run.id, ws, &base, &change_id).await?;
    let staged = ws
        .staged_diff()
        .await
        .map_err(|err| ws_help("No se pudo leer el test desde git", err))?;
    let patch = strip_env_sections(&staged.patch);
    let indicated: Vec<&CheckResult> = results
        .iter()
        .filter(|result| task.reproduces.contains(&result.name))
        .collect();
    let salida = indicated
        .iter()
        .map(|result| format!("{}:\n{}", result.name, result.output_tail))
        .collect::<Vec<_>>()
        .join("\n\n");
    let staged_candidates: Vec<String> = staged
        .files
        .iter()
        .filter(|file| file.status != ChangeStatus::Deleted)
        .map(|file| file.path.clone())
        .collect();
    let head_candidates: Vec<String> = run
        .change
        .as_ref()
        .and_then(|change| change.tasks.get(1))
        .map(|task| task.files.clone())
        .unwrap_or_default();
    let code_entries =
        collect_reproduction_code_files(engine, &run.id, ws, &staged_candidates, &head_candidates)
            .await?;

    let reviews_root = engine
        .store
        .reviews_dir(&run.id)
        .map_err(PhaseError::Store)?;
    let existing = fs::read_dir(&reviews_root)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| {
                    entry.path().is_dir()
                        && entry
                            .file_name()
                            .to_string_lossy()
                            .ends_with("-reproduccion")
                })
                .count()
        })
        .unwrap_or(0);
    let folder = reviews_root.join(format!("{}-reproduccion", existing + 1));
    prepare_folder(&folder)?;
    for (rel, bytes) in &change_entries {
        write_review_file(&folder, rel, bytes)?;
    }
    write_review_file(&folder, Path::new("reproduccion.diff"), patch.as_bytes())?;
    write_review_file(&folder, Path::new("salida.txt"), salida.as_bytes())?;
    for (rel, bytes) in &code_entries {
        write_review_file(&folder, &Path::new("codigo").join(rel), bytes)?;
    }

    let prompt = review_reproduction_prompt().map_err(|err| {
        PhaseError::help("No se pudo preparar el prompt del revisor", err.to_string())
    })?;
    let reviewer = run_reviewer(
        engine,
        &run.id,
        "Revisor de reproducción",
        None,
        &folder,
        &prompt,
        run.models.reviewer.clone(),
        &[],
        cancel,
    )
    .await;
    run.calls.extend(reviewer.records);
    let output = reviewer.outcome?;

    let blocking: Vec<Finding> = output
        .findings
        .iter()
        .filter(|finding| finding.blocking)
        .cloned()
        .collect();
    if blocking.is_empty() {
        Ok(None)
    } else {
        Ok(Some(blocking_findings_text(&blocking)))
    }
}

enum AgentCallOutcome {
    Edited,
    Failed(String),
}

#[allow(clippy::too_many_arguments)]
async fn call_agent(
    engine: &Engine,
    run: &mut Run,
    ws: &Workspace,
    task_index: usize,
    agent: Option<&RunAgent>,
    label: &str,
    choice: ModelChoice,
    cancel: &CancellationToken,
    snapshots: &BTreeMap<String, Snapshot>,
    failure: Option<&str>,
) -> PhaseResult<AgentCallOutcome> {
    task_failure(run, task_index)?;
    let change = run.change.as_ref().ok_or_else(|| {
        PhaseError::help("Falta el cambio redactado", "la ejecución no tiene cambio")
    })?;
    let task =
        change.tasks.get(task_index).cloned().ok_or_else(|| {
            PhaseError::help("Falta la tarea a implementar", "índice fuera de rango")
        })?;
    let is_reproduction = !task.reproduces.is_empty();
    let prompt = if is_reproduction {
        reproduce(change, &task, &run.project.checks, failure)
    } else {
        let note = reproduction_note(run, &task);
        implement(
            change,
            task_index + 1,
            change.tasks.len(),
            &task,
            &run.project.checks,
            failure,
            &note,
        )
    }
    .map_err(|err| {
        PhaseError::help(
            "No se pudo preparar el prompt del implementador",
            err.to_string(),
        )
    })?;
    let (prompt, skill_names) = if let Some(agent) = agent {
        skills::apply_agent(prompt, run, snapshots, agent)?
    } else {
        let selected = skills::for_role(run, snapshots, Role::Implementer)?;
        let prompt = skills::apply(prompt, &selected)?;
        let names = skills::event_names(&selected);
        (prompt, names)
    };

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    ws.shield()
        .map_err(|err| ws_help("No se pudo proteger la copia privada", err))?;

    let call = match engine
        .call_agent(
            &run.id,
            label,
            crate::model::Role::Implementer,
            agent.map(|agent| agent.name.as_str()),
            choice,
            Access::EditFiles,
            ws.work(),
            prompt,
            None,
            engine.limits.implementer,
            &skill_names,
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
        CallReply::Agent(err) => return Err(agent_help(label, &err)),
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
        return Ok(AgentCallOutcome::Failed(
            "El agente no modificó ningún archivo de la copia.".to_owned(),
        ));
    }
    Ok(AgentCallOutcome::Edited)
}

#[allow(clippy::too_many_arguments)]
async fn apply_fixes(
    engine: &Engine,
    run: &Run,
    ws: &Workspace,
    timeout: std::time::Duration,
    search_path: &std::ffi::OsStr,
    cancel: &CancellationToken,
    procs: &Path,
) -> PhaseResult<()> {
    let mut ran = false;
    let mut fixed = Vec::new();
    for check in &run.project.checks {
        let Some(fix) = check.fix.as_deref() else {
            continue;
        };
        let failed_before = run
            .baseline
            .iter()
            .find(|result| result.name == check.name)
            .is_some_and(|result| !result.passed);
        if failed_before {
            continue;
        }
        ran = true;
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
        let before = ws
            .work_tree()
            .await
            .map_err(|err| ws_help("No se pudo comprobar la copia antes de arreglarla", err))?;
        let outcome =
            match run_command(&ws.work(), fix, timeout, search_path, cancel, Some(procs)).await {
                Ok(outcome) => outcome,
                Err(CoreError::Cancelled) => return Err(PhaseError::Cancelled),
                Err(_) => {
                    engine.event(
                        &run.id,
                        EventKind::Warning,
                        &format!("No se pudo arreglar «{}» automáticamente", check.name),
                    )?;
                    continue;
                }
            };
        let after = ws
            .work_tree()
            .await
            .map_err(|err| ws_help("No se pudo comprobar la copia después de arreglarla", err))?;
        if !outcome.passed || outcome.timed_out {
            engine.event(
                &run.id,
                EventKind::Warning,
                &format!("No se pudo arreglar «{}» automáticamente", check.name),
            )?;
            continue;
        }
        if after != before {
            fixed.push(check.name.clone());
        }
    }
    if !fixed.is_empty() {
        engine.event(
            &run.id,
            EventKind::Info,
            &format!("Arreglado automáticamente: {}", fixed.join(", ")),
        )?;
    }
    if ran {
        let warnings = ws
            .sanitize_edits()
            .await
            .map_err(|err| ws_help("No se pudieron sanear las ediciones del arreglo", err))?;
        for warning in warnings {
            engine.event(&run.id, EventKind::Warning, &warning)?;
        }
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn finish_attempt(
    engine: &Engine,
    run: &mut Run,
    ws: &Workspace,
    task_index: usize,
    cancel: &CancellationToken,
    procs: &Path,
) -> PhaseResult<AttemptOutcome> {
    task_failure(run, task_index)?;
    let task = run
        .change
        .as_ref()
        .and_then(|change| change.tasks.get(task_index))
        .cloned()
        .ok_or_else(|| PhaseError::help("Falta la tarea a implementar", "índice fuera de rango"))?;
    let is_reproduction = !task.reproduces.is_empty();
    let timeout = std::time::Duration::from_secs(run.project.check_timeout_secs);
    let search_path = engine.search_path()?;
    if run.kind == RunKind::Project {
        for command in &run.project.setup {
            if cancel.is_cancelled() {
                return Err(PhaseError::Cancelled);
            }
            let outcome = match run_command(
                &ws.work(),
                command,
                timeout,
                &search_path,
                cancel,
                Some(procs),
            )
            .await
            {
                Ok(outcome) => outcome,
                Err(CoreError::Cancelled) => return Err(PhaseError::Cancelled),
                Err(err) => {
                    return Ok(AttemptOutcome::Failed(format!(
                        "La preparación «{command}» falló: {err}"
                    )))
                }
            };
            if !outcome.passed || outcome.timed_out {
                let header = format!("La preparación «{command}» falló:");
                let output = outcome.output_tail.trim_end_matches('\n');
                let text = if output.is_empty() {
                    header
                } else {
                    let prefix = format!("{header}\n");
                    let budget = OUTPUT_TAIL_CHARS.saturating_sub(prefix.chars().count());
                    format!("{prefix}{}", tail_chars(output, budget))
                };
                return Ok(AttemptOutcome::Failed(text));
            }
        }
        let warnings = ws.sanitize_edits().await.map_err(|err| {
            ws_help(
                "No se pudieron sanear las ediciones tras la preparación",
                err,
            )
        })?;
        for warning in warnings {
            engine.event(&run.id, EventKind::Warning, &warning)?;
        }
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
    }
    apply_fixes(engine, run, ws, timeout, &search_path, cancel, procs).await?;
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    ws.stage_all()
        .await
        .map_err(|err| ws_help("No se pudo preparar la copia para las comprobaciones", err))?;

    if !is_reproduction && !task.may_edit_reproduction {
        if let Some(test_files) = run
            .reproduction
            .as_ref()
            .map(|reproduction| reproduction.test_files.clone())
        {
            if !test_files.is_empty() {
                let staged = ws
                    .staged_diff()
                    .await
                    .map_err(|err| ws_help("No se pudo comprobar el test protegido", err))?;
                let mut touched = Vec::new();
                for file in &staged.files {
                    let old_matches = file
                        .old_path
                        .as_deref()
                        .is_some_and(|old| test_files.iter().any(|path| path == old));
                    let matches = test_files.contains(&file.path) || old_matches;
                    if !matches {
                        continue;
                    }
                    if !touched.contains(&file.path) {
                        touched.push(file.path.clone());
                    }
                    if let Some(old_path) = &file.old_path {
                        if !touched.contains(old_path) {
                            touched.push(old_path.clone());
                        }
                    }
                }
                if !touched.is_empty() {
                    ws.restore_paths(&touched).await.map_err(|err| {
                        ws_help("No se pudo restaurar el test de la reproducción", err)
                    })?;
                    return Ok(AttemptOutcome::Failed(format!(
                        "El arreglo no puede cambiar el test que reproduce el bug: {}. Ya se ha restaurado. Si hacen falta más tests, ponlos en otro archivo.",
                        touched.join(", ")
                    )));
                }
            }
        }
    }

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

    if is_reproduction {
        let unexpected: Vec<&CheckResult> = results
            .iter()
            .filter(|result| {
                !result.passed && !result.failed_before && !task.reproduces.contains(&result.name)
            })
            .collect();
        if !unexpected.is_empty() {
            return Ok(AttemptOutcome::Failed(failure_text(&unexpected)));
        }
        if let Some(passed) = results
            .iter()
            .find(|result| task.reproduces.contains(&result.name) && result.passed)
        {
            return Ok(AttemptOutcome::Failed(format!(
                "El test nuevo pasa con el código actual en «{}»: no reproduce el bug.",
                passed.name
            )));
        }
        let timed_out: Vec<&CheckResult> = results
            .iter()
            .filter(|result| task.reproduces.contains(&result.name) && result.timed_out)
            .collect();
        if !timed_out.is_empty() {
            return Ok(AttemptOutcome::Failed(failure_text(&timed_out)));
        }
        let missing: Vec<&str> = task
            .reproduces
            .iter()
            .filter(|name| !results.iter().any(|result| &&result.name == name))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            return Ok(AttemptOutcome::Failed(format!(
                "No se ejecutó la comprobación indicada: {}.",
                missing.join(", ")
            )));
        }
        if let Some(rejected) =
            review_reproduction(engine, run, ws, &task, &results, cancel).await?
        {
            return Ok(AttemptOutcome::Failed(rejected));
        }
    } else {
        let failed = regressions(&results);
        if !failed.is_empty() {
            return Ok(AttemptOutcome::Failed(failure_text(&failed)));
        }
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

    let reproduction = if is_reproduction {
        let diff = ws
            .commit_diff(&commit)
            .await
            .map_err(|err| ws_help("No se pudo leer el commit de la reproducción", err))?;
        let mut files = Vec::new();
        let mut test_files = Vec::new();
        for file in &diff.files {
            // `openspec/` lo escribe el motor (casilla de la tarea): no forma parte del test.
            if file.status == ChangeStatus::Deleted || file.path.starts_with("openspec/") {
                continue;
            }
            if !files.contains(&file.path) {
                files.push(file.path.clone());
            }
            if (is_test_path(&file.path) || file.status == ChangeStatus::Added)
                && !test_files.contains(&file.path)
            {
                test_files.push(file.path.clone());
            }
        }
        let checks: Vec<CheckResult> = results
            .iter()
            .filter(|result| task.reproduces.contains(&result.name))
            .cloned()
            .collect();
        Some(Reproduction {
            checks,
            commit: commit.clone(),
            test_files,
            files,
        })
    } else {
        None
    };

    Ok(AttemptOutcome::Success {
        commit,
        checks: results,
        reproduction,
    })
}

#[allow(clippy::too_many_arguments)]
async fn attempt_with_agent(
    engine: &Engine,
    run: &mut Run,
    ws: &Workspace,
    task_index: usize,
    agent: Option<&RunAgent>,
    label: &str,
    choice: ModelChoice,
    cancel: &CancellationToken,
    procs: &Path,
    snapshots: &BTreeMap<String, Snapshot>,
    failure: Option<&str>,
) -> PhaseResult<AttemptOutcome> {
    match call_agent(
        engine, run, ws, task_index, agent, label, choice, cancel, snapshots, failure,
    )
    .await?
    {
        AgentCallOutcome::Failed(text) => Ok(AttemptOutcome::Failed(text)),
        AgentCallOutcome::Edited => {
            finish_attempt(engine, run, ws, task_index, cancel, procs).await
        }
    }
}

pub(super) async fn implementing(
    engine: &Engine,
    run: &mut Run,
    phase: &Phase,
    cancel: &CancellationToken,
    procs: &Path,
    keep_edits: &mut bool,
    snapshots: &BTreeMap<String, Snapshot>,
) -> PhaseResult<()> {
    let Phase::Implementing { task, attempt } = phase else {
        return Ok(());
    };
    let task_index = *task;
    let attempt = *attempt;
    let preserve_edits = std::mem::take(keep_edits);
    let retry_edits = run.retry_edits;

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

    let precheck = if retry_edits {
        let changed = ws
            .changed_files()
            .await
            .map_err(|err| ws_help("No se pudo comprobar la copia antes de reintentar", err))?;
        if changed.is_empty() {
            run.retry_edits = false;
            engine.store.save(run).map_err(PhaseError::Store)?;
            reset_worktree(engine, &run.id, &ws, &head).await?;
            false
        } else {
            true
        }
    } else {
        if !preserve_edits {
            reset_worktree(engine, &run.id, &ws, &head).await?;
        }
        false
    };

    let Some(task) = run
        .change
        .as_ref()
        .and_then(|change| change.tasks.get(task_index))
        .cloned()
    else {
        return Err(PhaseError::help(
            "Falta la tarea a implementar",
            format!("la ejecución no tiene la tarea {}", task_index + 1),
        ));
    };
    let title = task.title.clone();

    let agent = agents::select_implementer(&task, &run.agents)
        .and_then(|id| run.agents.iter().find(|agent| agent.id == id).cloned());
    let implementer = agent
        .as_ref()
        .and_then(|agent| agent.choice.clone())
        .unwrap_or_else(|| run.models.implementer.clone());
    let escalation = run
        .models
        .effective_escalation(&implementer)
        .filter(|_| attempt == 3)
        .cloned();
    let escalated = escalation.is_some();
    let choice = escalation.unwrap_or_else(|| implementer.clone());
    let label = match (&agent, escalated) {
        (Some(agent), false) => format!("Agente «{}»", agent.name),
        (Some(agent), true) => format!("Agente «{}», refuerzo", agent.name),
        (None, false) => "Implementador".to_owned(),
        (None, true) => "Implementador de refuerzo".to_owned(),
    };

    let outcome = if precheck {
        match finish_attempt(engine, run, &ws, task_index, cancel, procs).await? {
            AttemptOutcome::Success {
                commit,
                checks,
                reproduction,
            } => {
                run.retry_edits = false;
                run.attempts.push(AttemptRecord {
                    choice: choice.clone(),
                    implementer: implementer.clone(),
                    attempt,
                    escalated,
                    passed: true,
                });
                engine.event(
                    &run.id,
                    EventKind::Info,
                    &format!(
                        "Tarea {}: lo que había ya pasa las comprobaciones",
                        task_index + 1
                    ),
                )?;
                AttemptOutcome::Success {
                    commit,
                    checks,
                    reproduction,
                }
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
                run.retry_edits = false;
                engine.store.save(run).map_err(PhaseError::Store)?;
                let outcome = attempt_with_agent(
                    engine,
                    run,
                    &ws,
                    task_index,
                    agent.as_ref(),
                    &label,
                    choice.clone(),
                    cancel,
                    procs,
                    snapshots,
                    Some(&text),
                )
                .await?;
                run.attempts.push(AttemptRecord {
                    choice: choice.clone(),
                    implementer: implementer.clone(),
                    attempt,
                    escalated,
                    passed: matches!(outcome, AttemptOutcome::Success { .. }),
                });
                outcome
            }
        }
    } else {
        let failure = if attempt >= 2 {
            run.change
                .as_ref()
                .and_then(|change| change.tasks.get(task_index))
                .and_then(|task| task.last_failure.clone())
        } else {
            None
        };
        let outcome = attempt_with_agent(
            engine,
            run,
            &ws,
            task_index,
            agent.as_ref(),
            &label,
            choice.clone(),
            cancel,
            procs,
            snapshots,
            failure.as_deref(),
        )
        .await?;
        run.attempts.push(AttemptRecord {
            choice: choice.clone(),
            implementer: implementer.clone(),
            attempt,
            escalated,
            passed: matches!(outcome, AttemptOutcome::Success { .. }),
        });
        outcome
    };

    match outcome {
        AttemptOutcome::Success {
            commit,
            checks,
            reproduction,
        } => {
            let Some(base) = run.base_commit.clone() else {
                return Err(PhaseError::help(
                    "Falta el commit de partida",
                    "la ejecución no tiene base_commit guardado",
                ));
            };
            let result =
                build_result(&ws, &base, &commit, checks, run.reproduction.as_ref()).await?;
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
            run.retry_edits = false;
            run.head = Some(commit);
            run.result = Some(result);
            if let Some(reproduction) = reproduction {
                run.reproduction = Some(reproduction);
            }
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
            let escalation = run
                .models
                .effective_escalation(&implementer)
                .filter(|_| attempt == 2)
                .cloned();
            let (next, message) = if attempt == 1 {
                (
                    2,
                    format!(
                        "La tarea {} falló en el primer intento; se reintenta con las ediciones",
                        task_index + 1
                    ),
                )
            } else if let Some(choice) = escalation {
                (
                    3,
                    format!(
                        "La tarea {} falló en el segundo intento; lo intenta el modelo de refuerzo ({})",
                        task_index + 1,
                        choice_text(&choice)
                    ),
                )
            } else {
                let reason = if escalated {
                    format!(
                        "La tarea {} también falló con el modelo de refuerzo",
                        task_index + 1
                    )
                } else {
                    format!("La tarea {} falló en el segundo intento", task_index + 1)
                };
                return Err(PhaseError::help(reason, text));
            };
            run.phase = Phase::Implementing {
                task: task_index,
                attempt: next,
            };
            *keep_edits = true;
            engine.event(&run.id, EventKind::Warning, &message)
        }
    }
}
