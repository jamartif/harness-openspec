//! Fase de redacción del borrador de OpenSpec.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use harness_agents::{Access, AgentError, AgentReply};
use harness_knowledge::{fragments as corpus_fragments, load, search, Corpus, UnreadableReason};
use harness_skills::Snapshot;
use harness_workspace::{Workspace, WorkspaceError};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::findings::merge_findings;
use crate::model::{
    Change, Check, CoreError, EventKind, Finding, Knowledge, KnowledgeFragment, Phase, Role, Run,
    RunKind, Task,
};
use crate::openspec::{
    available_change_id, check_draft, draft_schema, normalize_files, write_draft, DraftOutput,
    DraftRules, DraftStage, OpenSpec, REPRODUCTION_TASK_TITLE,
};
use crate::prompts::{
    draft_bug_with_documents, draft_feedback_from_comment, draft_feedback_from_findings,
    draft_feedback_from_validation, draft_project, draft_with_scope, format_approved_scope,
    format_base, format_documents, search_documents as search_documents_prompt,
};
use crate::spec_changes::check_delta_targets;

use super::baseline::PendingBaseline;
use super::calls::{agent_help, CallReply};
use super::skills;
use super::tools::installed_tools;
use super::{Engine, PhaseError, PhaseResult};

const PREVIOUS_REPLY_CHARS: usize = 20_000;
const SEARCH_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const SEARCH_FRAGMENTS: usize = 12;
const SEARCH_CHARS: usize = 24_000;
const DOCUMENT_LIST_CHARS: usize = 12_000;
const MAX_UNREADABLE_WARNINGS: usize = 10;

fn ws_help(reason: &str, err: WorkspaceError) -> PhaseError {
    PhaseError::help(reason, err.to_string())
}

pub(super) fn parse_json_reply<T: DeserializeOwned>(reply: &AgentReply) -> Result<T, String> {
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchOutput {
    queries: Vec<String>,
}

fn parse_search_reply(reply: &AgentReply) -> Result<Vec<String>, String> {
    let output: SearchOutput = parse_json_reply(reply)?;
    Ok(output
        .queries
        .into_iter()
        .map(|query| query.trim().to_owned())
        .filter(|query| !query.is_empty())
        .take(8)
        .collect())
}

fn search_schema() -> serde_json::Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "additionalProperties": false,
        "required": ["queries"],
        "properties": {
            "queries": {
                "type": "array",
                "items": { "type": "string" }
            }
        }
    })
}

fn format_search_documents(corpus: &Corpus) -> String {
    let mut text = String::new();
    for file in &corpus.files {
        text.push_str("- ");
        text.push_str(&file.path);
        text.push('\n');
        for title in file
            .sections
            .iter()
            .filter_map(|section| section.title.as_deref())
        {
            text.push_str("  - ");
            text.push_str(title);
            text.push('\n');
        }
    }
    if text.chars().count() > DOCUMENT_LIST_CHARS {
        text = text.chars().take(DOCUMENT_LIST_CHARS).collect();
    }
    text
}

fn unreadable_reason_label(reason: UnreadableReason) -> &'static str {
    match reason {
        UnreadableReason::MissingFolder => "no se encuentra la carpeta",
        UnreadableReason::Denied => "no hay permiso para leerlo",
        UnreadableReason::Scanned => "escaneado",
        UnreadableReason::Locked => "protegido con contraseña",
        UnreadableReason::Damaged => "no se puede abrir",
        UnreadableReason::TooBig => "ocupa más de 20 MB",
        UnreadableReason::Timeout => "ha tardado demasiado",
        UnreadableReason::Limit => "demasiados archivos",
    }
}

fn unreadable_warning(unreadable: &[harness_knowledge::Unreadable]) -> Option<String> {
    if unreadable.is_empty() {
        return None;
    }
    let listed: Vec<String> = unreadable
        .iter()
        .take(MAX_UNREADABLE_WARNINGS)
        .map(|item| format!("{} ({})", item.path, unreadable_reason_label(item.reason)))
        .collect();
    let count = unreadable.len();
    let mut listed_text = listed.join(", ");
    if count > MAX_UNREADABLE_WARNINGS {
        listed_text.push_str(", …");
    }
    if count == 1 {
        Some(format!("No se ha podido leer 1 documento: {listed_text}"))
    } else {
        Some(format!(
            "No se han podido leer {count} documentos: {listed_text}"
        ))
    }
}

struct TempSearchDir {
    path: PathBuf,
}

impl TempSearchDir {
    fn create(run_dir: &Path) -> io::Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        for _ in 0..100 {
            let number = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = run_dir.join(format!(".buscador-{}-{number}", std::process::id()));
            let mut builder = fs::DirBuilder::new();
            builder.mode(0o700);
            match builder.create(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "no se pudo crear una carpeta temporal única para la búsqueda",
        ))
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempSearchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub(super) async fn prepare_knowledge(
    engine: &Engine,
    run: &mut Run,
    cancel: &CancellationToken,
    procs: &Path,
) -> PhaseResult<()> {
    let cache_dir = engine.store.knowledge_dir();
    let corpus = match load(
        &run.project.documents,
        &run.project.document_exclusions,
        &cache_dir,
        Some(procs),
        cancel,
    )
    .await
    {
        Ok(corpus) => corpus,
        Err(err) => {
            if cancel.is_cancelled() || err.kind() == io::ErrorKind::Interrupted {
                return Err(PhaseError::Cancelled);
            }
            return Err(PhaseError::Store(err.into()));
        }
    };
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    if let Some(warning) = unreadable_warning(&corpus.unreadable) {
        engine.event(&run.id, EventKind::Warning, &warning)?;
    }
    if !corpus.unmatched_exclusions.is_empty() {
        engine.event(
            &run.id,
            EventKind::Warning,
            &format!(
                "Estas exclusiones no coinciden con ningún archivo: {}",
                corpus.unmatched_exclusions.join(", ")
            ),
        )?;
    }

    let feedback = run.spec_feedback.as_ref().map(|item| item.comment.clone());
    if corpus_fragments(&corpus).is_empty() {
        run.knowledge = Some(Knowledge {
            feedback,
            files: corpus.files.len(),
            unreadable: corpus.unreadable,
            queries: Vec::new(),
            fragments: Vec::new(),
        });
        engine.event(
            &run.id,
            EventKind::Warning,
            "No hay documentos legibles en las carpetas del proyecto.",
        )?;
        engine.store.save(run).map_err(PhaseError::Store)?;
        return Ok(());
    }

    let document_list = format_search_documents(&corpus);
    let prompt = search_documents_prompt(
        &run.request,
        feedback.as_deref().unwrap_or(""),
        &document_list,
    )
    .map_err(|err| {
        PhaseError::help(
            "No se pudo preparar el prompt del buscador de documentos",
            err.to_string(),
        )
    })?;
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    let run_dir = engine.store.run_dir(&run.id).map_err(PhaseError::Store)?;
    let search_dir =
        TempSearchDir::create(&run_dir).map_err(|err| PhaseError::Store(err.into()))?;
    let choice = run.models.drafter.clone();
    let call = engine
        .call_agent(
            &run.id,
            "Buscador de documentos",
            Role::Drafter,
            None,
            choice,
            Access::ReadOnly,
            search_dir.path().to_path_buf(),
            prompt,
            Some(search_schema()),
            SEARCH_TIMEOUT,
            &[],
            cancel,
        )
        .await
        .map_err(PhaseError::Store)?;
    run.calls.push(call.record);
    let reply = call.reply;
    drop(search_dir);
    let agent_queries = match reply {
        CallReply::Cancelled => return Err(PhaseError::Cancelled),
        CallReply::Agent(err) => {
            engine.event(
                &run.id,
                EventKind::Warning,
                &format!(
                    "El buscador de documentos falló; se busca solo con la petición y el comentario: {err}"
                ),
            )?;
            Vec::new()
        }
        CallReply::Reply(reply) => match parse_search_reply(&reply) {
            Ok(queries) => queries,
            Err(err) => {
                engine.event(
                    &run.id,
                    EventKind::Warning,
                    &format!(
                        "El buscador de documentos devolvió una respuesta no válida; se busca solo con la petición y el comentario: {err}"
                    ),
                )?;
                Vec::new()
            }
        },
    };

    let mut search_queries = vec![run.request.clone()];
    if let Some(comment) = &feedback {
        search_queries.push(comment.clone());
    }
    search_queries.extend(agent_queries.iter().cloned());
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    let (results, corpus) = tokio::task::spawn_blocking(move || {
        let results = search(&corpus, &search_queries, SEARCH_FRAGMENTS, SEARCH_CHARS);
        (results, corpus)
    })
    .await
    .map_err(|err| PhaseError::help("No se pudo buscar en los documentos", err.to_string()))?;
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    let fragments = results
        .into_iter()
        .enumerate()
        .map(|(index, fragment)| KnowledgeFragment {
            id: format!("D{}", index + 1),
            fragment,
        })
        .collect();
    run.knowledge = Some(Knowledge {
        feedback,
        files: corpus.files.len(),
        unreadable: corpus.unreadable,
        queries: agent_queries,
        fragments,
    });
    engine.store.save(run).map_err(PhaseError::Store)?;
    Ok(())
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
        let reviews: Vec<_> = run
            .spec_reviews
            .iter()
            .filter(|review| review.round == last_round)
            .collect();
        let keys: Vec<String> = reviews
            .iter()
            .map(|review| {
                format!(
                    "{:?}:{}",
                    review.kind,
                    review.agent.as_deref().unwrap_or("")
                )
            })
            .collect();
        let findings: Vec<Finding> = merge_findings(
            keys.iter()
                .map(String::as_str)
                .zip(reviews.iter().map(|review| review.findings.as_slice())),
        )
        .into_iter()
        .filter(|finding| finding.blocking && !finding.dismissed)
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
    let fragments = if run.project.documents.is_empty() {
        None
    } else {
        Some(
            run.knowledge
                .as_ref()
                .map(|knowledge| knowledge.fragments.clone())
                .unwrap_or_default(),
        )
    };
    DraftRules {
        kind: run.kind,
        passing_checks: run
            .baseline
            .iter()
            .filter(|result| result.passed)
            .map(|result| result.name.clone())
            .collect(),
        stage: draft_stage(run),
        // Un resultado puede no tener código, y una redacción nueva borra los
        // commits de las tareas: los intentos superados lo recuerdan.
        has_code: run.attempts.iter().any(|attempt| attempt.passed)
            || run
                .change
                .as_ref()
                .is_some_and(|change| change.tasks.iter().any(|task| task.commit.is_some())),
        fragments,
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

pub(super) enum DrafterReply {
    Reply(AgentReply),
    Invalid(String),
}

/// Llama a quien redacta, en solo lectura y con la copia protegida, y
/// descarta lo que haya modificado.
#[allow(clippy::too_many_arguments)]
pub(super) async fn call_drafter(
    engine: &Engine,
    run: &mut Run,
    ws: &Workspace,
    head: &str,
    label: &str,
    prompt: String,
    schema: &serde_json::Value,
    skill_names: &[String],
    cancel: &CancellationToken,
) -> PhaseResult<DrafterReply> {
    let who = label.to_lowercase();
    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    ws.shield()
        .map_err(|err| ws_help("No se pudo proteger la copia privada", err))?;

    let choice = run.models.drafter.clone();
    let call = match engine
        .call_agent(
            &run.id,
            label,
            Role::Drafter,
            None,
            choice,
            Access::ReadOnly,
            ws.work(),
            prompt,
            Some(schema.clone()),
            engine.limits.drafter,
            skill_names,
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
            return Ok(DrafterReply::Invalid(message));
        }
        CallReply::Agent(err) => return Err(agent_help(label, &err)),
        CallReply::Reply(reply) => reply,
    };

    let changed = ws
        .changed_files()
        .await
        .map_err(|err| ws_help(&format!("No se pudo comprobar la copia tras el {who}"), err))?;
    if !changed.is_empty() {
        let paths: Vec<String> = changed.iter().map(|file| file.path.clone()).collect();
        ws.reset(head)
            .await
            .map_err(|err| ws_help(&format!("No se pudo limpiar la copia tras el {who}"), err))?;
        engine.event(
            &run.id,
            EventKind::Warning,
            &format!(
                "El {who} modificó la copia; se descartan: {}",
                paths.join(", ")
            ),
        )?;
    }

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    Ok(DrafterReply::Reply(reply))
}

#[allow(clippy::too_many_arguments)]
async fn attempt_draft(
    engine: &Engine,
    run: &mut Run,
    ws: &Workspace,
    baseline: &mut PendingBaseline,
    head: &str,
    openspec: &OpenSpec,
    schema: &serde_json::Value,
    rules: &DraftRules,
    snapshots: &BTreeMap<String, Snapshot>,
    tools: &str,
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
    let documents = if rules.fragments.is_some() {
        format_documents(rules.fragments.as_deref().unwrap_or(&[])).map_err(|err| {
            PhaseError::help(
                "No se pudo preparar el prompt del redactor",
                err.to_string(),
            )
        })?
    } else {
        String::new()
    };
    let scope = run
        .scoping
        .as_ref()
        .and_then(format_approved_scope)
        .unwrap_or_default();
    let base = format_base(&run.project.base_branch, run.base_commit.as_deref());
    let prompt = if run.kind == RunKind::Project {
        draft_project(&run.request, &feedback, &documents, &scope, tools)
    } else if run.kind == RunKind::Bug {
        let checks = passing_checks(run, rules);
        draft_bug_with_documents(
            &run.request,
            &checks,
            rules.stage,
            &feedback,
            &documents,
            &base,
        )
    } else {
        draft_with_scope(&run.request, &feedback, &documents, &scope, &base)
    }
    .map_err(|err| {
        PhaseError::help(
            "No se pudo preparar el prompt del redactor",
            err.to_string(),
        )
    })?;
    let (prompt, skill_names) = {
        let selected = skills::for_role(run, snapshots, Role::Drafter)?;
        (
            skills::apply(prompt, &selected)?,
            skills::event_names(&selected),
        )
    };

    let reply = call_drafter(
        engine,
        run,
        baseline.workspace(ws),
        head,
        "Redactor",
        prompt,
        schema,
        &skill_names,
        cancel,
    )
    .await?;
    baseline.settle(engine, run, ws, head, cancel).await?;
    let reply = match reply {
        DrafterReply::Reply(reply) => reply,
        DrafterReply::Invalid(errors) => {
            return Ok(DraftAttempt::Retry(RetryInfo {
                reason: "El redactor devolvió una respuesta no válida",
                errors,
                previous: String::new(),
                wrote: false,
            }));
        }
    };

    let draft = match parse_json_reply::<DraftOutput>(&reply) {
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

    let mut delta_errors = Vec::new();
    for spec in &draft.specs {
        let current_path = ws
            .work()
            .join("openspec/specs")
            .join(&spec.capability)
            .join("spec.md");
        let current = match fs::read_to_string(&current_path) {
            Ok(text) => Some(text),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => {
                return Err(PhaseError::help(
                    "No se pudo leer la especificación vigente",
                    err.to_string(),
                ));
            }
        };
        delta_errors.extend(check_delta_targets(
            &spec.capability,
            current.as_deref(),
            &spec.content,
        ));
    }
    if !delta_errors.is_empty() {
        return Ok(DraftAttempt::Retry(RetryInfo {
            reason: "El borrador modifica o retira un requisito que no existe",
            errors: delta_errors.join("\n"),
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
                agent: None,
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
            agent: None,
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

    if run.kind == RunKind::Project {
        if let Some(commands) = &draft.commands {
            run.project.setup = commands
                .setup
                .iter()
                .map(|command| command.trim().to_owned())
                .collect();
            run.project.checks = commands
                .checks
                .iter()
                .map(|check| Check {
                    name: check.name.trim().to_owned(),
                    command: check.command.trim().to_owned(),
                    fix: check
                        .fix
                        .as_deref()
                        .map(str::trim)
                        .filter(|fix| !fix.is_empty())
                        .map(str::to_owned),
                })
                .collect();
        }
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
    let (sources, conflicts) = if rules.fragments.is_some() {
        (
            draft.sources.clone().unwrap_or_default(),
            draft.conflicts.clone().unwrap_or_default(),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let change = Change {
        id: change_id,
        title: draft.title,
        skip_specs: draft.skip_specs,
        open_questions: draft.open_questions,
        unverified: draft
            .unverified
            .into_iter()
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect(),
        diagnosis,
        overview: draft.overview,
        no_reproduction_reason,
        tasks,
        sources,
        conflicts,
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
    snapshots: &BTreeMap<String, Snapshot>,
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

    let mut baseline = PendingBaseline::start(engine, run, &ws, cancel, procs).await?;
    let id = run.id.clone();
    let result: PhaseResult<()> = async {
        let openspec = OpenSpec::locate(&engine.dirs)
            .map_err(|err| PhaseError::help("No se encontró OpenSpec", err.to_string()))?;
        let has_documents = !run.project.documents.is_empty();
        if has_documents {
            let needs_search = match &run.knowledge {
                None => true,
                Some(knowledge) => run.spec_feedback.as_ref().is_some_and(|feedback| {
                    knowledge.feedback.as_deref() != Some(feedback.comment.as_str())
                }),
            };
            if needs_search {
                prepare_knowledge(engine, run, cancel, procs).await?;
            }
        }
        let schema = draft_schema(run.kind, has_documents);
        let rules = draft_rules(run);
        let tools = if run.kind == RunKind::Project {
            let search_path = engine.search_path().unwrap_or_default();
            installed_tools(&engine.dirs, &search_path, cancel).await
        } else {
            String::new()
        };

        let mut retry: Option<(String, String)> = None;
        let mut need_reset = false;
        for attempt in 0..=1 {
            if need_reset {
                ws.reset(&head).await.map_err(|err| {
                    ws_help("No se pudo limpiar la copia antes de reintentar", err)
                })?;
            }
            if cancel.is_cancelled() {
                return Err(PhaseError::Cancelled);
            }
            match attempt_draft(
                engine,
                run,
                &ws,
                &mut baseline,
                &head,
                &openspec,
                &schema,
                &rules,
                snapshots,
                &tools,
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
                    run.spec_feedback = None;
                    if run.spec_unreviewed {
                        run.phase = Phase::AwaitingSpec;
                        engine.event(
                            &run.id,
                            EventKind::Info,
                            "Propuesta sin revisar, como pediste",
                        )?;
                    } else {
                        run.phase = Phase::ReviewingSpec;
                    }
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
    .await;
    baseline.cleanup(engine, &id).await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Models;

    #[test]
    fn base_feedback_no_manda_los_bloqueantes_descartados() {
        let run: Run = serde_json::from_value(serde_json::json!({
            "id": "20261224-101112-a1b2",
            "createdAt": "2026-12-24T10:11:12Z",
            "request": "Petición",
            "project": {"repo": "/tmp/proyecto", "baseBranch": "main"},
            "models": Models::default(),
            "phase": {"name": "awaitingSpec"},
            "change": {"id": "cambio", "title": "Cambio"},
            "redrafted": true,
            "specReviews": [{
                "kind": "design",
                "round": 1,
                "summary": "Bien",
                "findings": [
                    {
                        "blocking": true,
                        "quote": "cita uno",
                        "problem": "Activo",
                        "suggestion": "Arréglalo"
                    },
                    {
                        "blocking": true,
                        "quote": "cita dos",
                        "problem": "Descartado",
                        "suggestion": "No",
                        "dismissed": true
                    }
                ]
            }]
        }))
        .unwrap();
        let feedback = base_feedback(&run);
        assert!(feedback.contains("cita uno"));
        assert!(feedback.contains("Activo"));
        assert!(!feedback.contains("cita dos"));
        assert!(!feedback.contains("Descartado"));
    }
}
