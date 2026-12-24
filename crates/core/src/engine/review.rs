//! Fase de revisión de la propuesta: dos revisores en paralelo.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use harness_agents::{Access, AgentError, AgentReply, ModelChoice};
use harness_workspace::{ChangeStatus, Workspace, WorkspaceError};
use tokio_util::sync::CancellationToken;

use crate::findings::{is_env_file, review_schema, validate_findings, ReviewOutput};
use crate::model::{CallRecord, CoreError, EventKind, Phase, Review, ReviewKind, Role, Run};
use crate::prompts::review as review_prompt;

use super::calls::{agent_help, CallReply};
use super::{Engine, PhaseError, PhaseResult};

const MAX_CODE_FILES: usize = 40;
const MAX_CODE_FILE_BYTES: usize = 200 * 1024;

fn ws_help(reason: &str, err: WorkspaceError) -> PhaseError {
    PhaseError::help(reason, err.to_string())
}

fn safe_relative(raw: &str) -> Option<PathBuf> {
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn parse_review_reply(reply: &AgentReply) -> Result<ReviewOutput, String> {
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

async fn collect_change_files(
    engine: &Engine,
    run_id: &str,
    ws: &Workspace,
    base: &str,
    change_id: &str,
) -> PhaseResult<Vec<(PathBuf, Vec<u8>)>> {
    let diff = ws
        .diff(base)
        .await
        .map_err(|err| ws_help("No se pudo leer el cambio desde git", err))?;
    let prefix = format!("openspec/changes/{change_id}/");
    let mut entries = Vec::new();
    for file in &diff.files {
        if file.status == ChangeStatus::Deleted {
            continue;
        }
        if is_env_file(&file.path) {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo de entorno excluido de la revisión: {}", file.path),
            )?;
            continue;
        }
        let Some(rel) = file.path.strip_prefix(&prefix) else {
            continue;
        };
        let Some(rel_path) = safe_relative(rel) else {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Ruta no válida excluida de la revisión: {}", file.path),
            )?;
            continue;
        };
        let Some(bytes) = ws
            .read_tracked(&file.path)
            .await
            .map_err(|err| ws_help("No se pudo leer un archivo del cambio desde git", err))?
        else {
            continue;
        };
        entries.push((rel_path, bytes));
    }
    Ok(entries)
}

async fn collect_code_files(
    engine: &Engine,
    run_id: &str,
    ws: &Workspace,
    candidates: &[String],
) -> PhaseResult<Vec<(PathBuf, Vec<u8>)>> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut count = 0usize;
    for raw in candidates {
        if !seen.insert(raw.clone()) {
            continue;
        }
        if is_env_file(raw) {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo de entorno excluido de la revisión: {raw}"),
            )?;
            continue;
        }
        let Some(rel_path) = safe_relative(raw) else {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Ruta fuera del repositorio excluida de la revisión: {raw}"),
            )?;
            continue;
        };
        if count >= MAX_CODE_FILES {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo excluido por el límite de {MAX_CODE_FILES}: {raw}"),
            )?;
            continue;
        }
        let Some(bytes) = ws
            .read_tracked(raw)
            .await
            .map_err(|err| ws_help("No se pudo leer un archivo desde git", err))?
        else {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo no encontrado en git; se excluye de la revisión: {raw}"),
            )?;
            continue;
        };
        if bytes.len() > MAX_CODE_FILE_BYTES {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!(
                    "Archivo demasiado grande para la revisión ({} bytes): {raw}",
                    bytes.len()
                ),
            )?;
            continue;
        }
        entries.push((rel_path, bytes));
        count += 1;
    }
    Ok(entries)
}

fn prepare_folder(folder: &Path) -> PhaseResult<()> {
    match fs::remove_dir_all(folder) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(PhaseError::help(
                "No se pudo preparar la carpeta de revisión",
                err.to_string(),
            ));
        }
    }
    fs::create_dir_all(folder)
        .map_err(|err| PhaseError::help("No se pudo crear la carpeta de revisión", err.to_string()))
}

fn write_review_file(folder: &Path, rel: &Path, bytes: &[u8]) -> PhaseResult<()> {
    let target = folder.join(rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            PhaseError::help(
                "No se pudo preparar la carpeta de revisión",
                err.to_string(),
            )
        })?;
    }
    fs::write(&target, bytes)
        .map_err(|err| PhaseError::help("No se pudo escribir la revisión", err.to_string()))
}

fn validation_files(entries: &[(PathBuf, Vec<u8>)], prefix: Option<&str>) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|(rel, bytes)| {
            let rel_text = rel.to_string_lossy();
            let name = match prefix {
                Some(prefix) => format!("{prefix}/{rel_text}"),
                None => rel_text.into_owned(),
            };
            (name, String::from_utf8_lossy(bytes).into_owned())
        })
        .collect()
}

struct ReviewerRun {
    records: Vec<CallRecord>,
    outcome: PhaseResult<ReviewOutput>,
}

async fn run_reviewer(
    engine: &Engine,
    run_id: &str,
    label: &str,
    folder: &Path,
    prompt: &str,
    choice: ModelChoice,
    cancel: &CancellationToken,
) -> ReviewerRun {
    let schema = review_schema();
    let mut records = Vec::new();
    for attempt in 0..=1 {
        let call = match engine
            .call_agent(
                run_id,
                label,
                Role::Reviewer,
                choice.clone(),
                Access::ReadOnly,
                folder.to_path_buf(),
                prompt.to_owned(),
                Some(schema.clone()),
                engine.limits.reviewer,
                cancel,
            )
            .await
        {
            Ok(call) => call,
            Err(err) => {
                return ReviewerRun {
                    records,
                    outcome: Err(PhaseError::Store(err)),
                };
            }
        };
        records.push(call.record);
        let retryable_error = match call.reply {
            CallReply::Cancelled | CallReply::Agent(AgentError::Cancelled) => {
                return ReviewerRun {
                    records,
                    outcome: Err(PhaseError::Cancelled),
                };
            }
            CallReply::Agent(AgentError::InvalidReply(message)) => Some(message),
            CallReply::Agent(err) => {
                return ReviewerRun {
                    records,
                    outcome: Err(agent_help(label, &err)),
                };
            }
            CallReply::Reply(reply) => match parse_review_reply(&reply) {
                Ok(output) => {
                    return ReviewerRun {
                        records,
                        outcome: Ok(output),
                    };
                }
                Err(message) => Some(message),
            },
        };
        if let Some(message) = retryable_error {
            if attempt == 1 {
                return ReviewerRun {
                    records,
                    outcome: Err(PhaseError::help(
                        format!("{label} devolvió una respuesta no válida"),
                        message,
                    )),
                };
            }
        }
    }
    ReviewerRun {
        records,
        outcome: Err(PhaseError::help(
            format!("{label} devolvió una respuesta no válida"),
            "se agotaron los reintentos",
        )),
    }
}

pub(super) async fn reviewing_spec(
    engine: &Engine,
    run: &mut Run,
    cancel: &CancellationToken,
    _procs: &Path,
) -> PhaseResult<()> {
    let Some(head) = run.head.clone() else {
        return Err(PhaseError::help(
            "Falta el commit de la propuesta",
            "la ejecución no tiene head guardado",
        ));
    };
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

    let round = run
        .spec_reviews
        .iter()
        .map(|review| review.round)
        .max()
        .unwrap_or(0)
        .saturating_add(1);

    let change_entries = collect_change_files(engine, &run.id, &ws, &base, &change_id).await?;
    let task_files: Vec<String> = run
        .change
        .as_ref()
        .map(|change| {
            change
                .tasks
                .iter()
                .flat_map(|task| task.files.iter().cloned())
                .collect()
        })
        .unwrap_or_default();
    let code_entries = collect_code_files(engine, &run.id, &ws, &task_files).await?;

    let reviews_root = engine
        .store
        .reviews_dir(&run.id)
        .map_err(PhaseError::Store)?;
    let comp_folder = reviews_root.join(format!("{round}-comprehension"));
    let design_folder = reviews_root.join(format!("{round}-design"));
    prepare_folder(&comp_folder)?;
    prepare_folder(&design_folder)?;
    for (rel, bytes) in &change_entries {
        write_review_file(&comp_folder, rel, bytes)?;
        write_review_file(&design_folder, rel, bytes)?;
    }
    for (rel, bytes) in &code_entries {
        write_review_file(&design_folder, &Path::new("codigo").join(rel), bytes)?;
    }

    let comp_files = validation_files(&change_entries, None);
    let mut design_files = validation_files(&change_entries, None);
    design_files.extend(validation_files(&code_entries, Some("codigo")));

    let comp_prompt = review_prompt(ReviewKind::Comprehension).map_err(|err| {
        PhaseError::help("No se pudo preparar el prompt del revisor", err.to_string())
    })?;
    let design_prompt = review_prompt(ReviewKind::Design).map_err(|err| {
        PhaseError::help("No se pudo preparar el prompt del revisor", err.to_string())
    })?;
    let choice = run.models.reviewer.clone();

    let (comp_run, design_run) = futures::join!(
        run_reviewer(
            engine,
            &run.id,
            "Revisor de comprensión",
            &comp_folder,
            &comp_prompt,
            choice.clone(),
            cancel,
        ),
        run_reviewer(
            engine,
            &run.id,
            "Revisor de diseño",
            &design_folder,
            &design_prompt,
            choice,
            cancel,
        ),
    );

    run.calls.extend(comp_run.records);
    run.calls.extend(design_run.records);

    let mut store_error: Option<CoreError> = None;
    let mut cancelled = false;
    let mut help_error: Option<PhaseError> = None;
    let mut outputs: [Option<ReviewOutput>; 2] = [None, None];
    for (index, outcome) in [comp_run.outcome, design_run.outcome]
        .into_iter()
        .enumerate()
    {
        match outcome {
            Ok(output) => outputs[index] = Some(output),
            Err(PhaseError::Cancelled) => cancelled = true,
            Err(PhaseError::Store(err)) => {
                if store_error.is_none() {
                    store_error = Some(err);
                }
            }
            Err(err) => {
                if help_error.is_none() {
                    help_error = Some(err);
                }
            }
        }
    }
    if let Some(err) = store_error {
        return Err(PhaseError::Store(err));
    }
    if cancelled {
        return Err(PhaseError::Cancelled);
    }
    if let Some(err) = help_error {
        return Err(err);
    }
    let Some(comp_output) = outputs[0].take() else {
        return Err(PhaseError::help(
            "El revisor de comprensión no devolvió una revisión",
            "respuesta vacía",
        ));
    };
    let Some(design_output) = outputs[1].take() else {
        return Err(PhaseError::help(
            "El revisor de diseño no devolvió una revisión",
            "respuesta vacía",
        ));
    };

    let comp_findings = validate_findings(&comp_output, &comp_files);
    let design_findings = validate_findings(&design_output, &design_files);
    let comp_review = Review {
        kind: ReviewKind::Comprehension,
        round,
        summary: comp_output.summary,
        findings: comp_findings,
    };
    let design_review = Review {
        kind: ReviewKind::Design,
        round,
        summary: design_output.summary,
        findings: design_findings,
    };
    let blocking = comp_review.findings.iter().any(|finding| finding.blocking)
        || design_review
            .findings
            .iter()
            .any(|finding| finding.blocking);
    run.spec_reviews.push(comp_review);
    run.spec_reviews.push(design_review);

    if blocking && !run.redrafted {
        run.redrafted = true;
        run.phase = Phase::Drafting;
    } else {
        run.phase = Phase::AwaitingSpec;
    }
    Ok(())
}
