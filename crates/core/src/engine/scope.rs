//! Fase de alcance de la revisión completa: qué se hará, antes de redactar.

use std::path::Path;

use harness_workspace::Workspace;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::model::{Phase, Run, RunKind, ScopeProposal, Scoping};
use crate::prompts::{
    draft_feedback_from_validation, format_base, format_scope_documents, scope as scope_prompt,
    scope_feedback_from_comment, scope_project,
};

use super::baseline::PendingBaseline;
use super::draft::{call_drafter, parse_json_reply, prepare_knowledge, DrafterReply};
use super::tools::installed_tools;
use super::{restore_copy, Engine, PhaseError, PhaseResult};

const PREVIOUS_REPLY_CHARS: usize = 20_000;

fn scope_schema() -> Value {
    let text = json!({ "type": "string" });
    let texts = json!({ "type": "array", "items": text });
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "additionalProperties": false,
        "required": ["goal", "included", "excluded", "alternatives", "recommended", "questions"],
        "properties": {
            "goal": text,
            "included": texts,
            "excluded": texts,
            "alternatives": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["name", "description", "tradeoffs"],
                    "properties": { "name": text, "description": text, "tradeoffs": text }
                }
            },
            "recommended": { "type": "integer" },
            "questions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["question", "assumption"],
                    "properties": { "question": text, "assumption": text }
                }
            }
        }
    })
}

fn check_scope(proposal: &ScopeProposal) -> Vec<String> {
    let blank = |text: &String| text.trim().is_empty();
    let mut errors = Vec::new();
    if blank(&proposal.goal) {
        errors.push("goal no puede estar vacío".to_owned());
    }
    if !(1..=6).contains(&proposal.included.len()) || proposal.included.iter().any(blank) {
        errors.push("included debe tener de 1 a 6 textos no vacíos".to_owned());
    }
    if proposal.excluded.len() > 6 || proposal.excluded.iter().any(blank) {
        errors.push("excluded debe tener de 0 a 6 textos no vacíos".to_owned());
    }
    if !(1..=3).contains(&proposal.alternatives.len()) {
        errors.push("alternatives debe tener de 1 a 3 alternativas".to_owned());
    }
    if proposal.alternatives.iter().any(|alternative| {
        blank(&alternative.name) || blank(&alternative.description) || blank(&alternative.tradeoffs)
    }) {
        errors.push("cada alternativa necesita name, description y tradeoffs".to_owned());
    }
    if proposal.recommended >= proposal.alternatives.len() {
        errors.push("recommended debe ser una posición de alternatives".to_owned());
    }
    if proposal.questions.len() > 5 {
        errors.push("questions admite como mucho 5 preguntas".to_owned());
    }
    if proposal
        .questions
        .iter()
        .any(|item| blank(&item.question) || blank(&item.assumption))
    {
        errors.push("cada pregunta necesita question y assumption".to_owned());
    }
    errors
}

pub(super) async fn scoping(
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
    restore_copy(engine, &run.id, &ws, &head).await?;

    let mut baseline = PendingBaseline::start(engine, run, &ws, cancel, procs).await?;
    let id = run.id.clone();
    let result: PhaseResult<()> = async {
        let has_documents = !run.project.documents.is_empty();
        if has_documents && run.knowledge.is_none() {
            prepare_knowledge(engine, run, cancel, procs).await?;
        }
        let prompt_help = |err: crate::model::CoreError| {
            PhaseError::help("No se pudo preparar el prompt del alcance", err.to_string())
        };
        let documents = match &run.knowledge {
            Some(knowledge) if has_documents => {
                format_scope_documents(&knowledge.fragments).map_err(prompt_help)?
            }
            _ => String::new(),
        };
        let previous_feedback = run
            .scoping
            .as_ref()
            .and_then(|scoping| {
                let comment = scoping.feedback.as_deref()?;
                Some(scope_feedback_from_comment(scoping, comment))
            })
            .unwrap_or_default();
        let schema = scope_schema();
        let tools = if run.kind == RunKind::Project {
            let search_path = engine.search_path().unwrap_or_default();
            installed_tools(&engine.dirs, &search_path, cancel).await
        } else {
            String::new()
        };

        let mut feedback = previous_feedback.clone();
        let mut errors = String::new();
        let base = format_base(&run.project.base_branch, run.base_commit.as_deref());
        for _ in 0..=1 {
            let prompt = if run.kind == RunKind::Project {
                scope_project(&run.request, &feedback, &documents, &tools).map_err(prompt_help)?
            } else {
                scope_prompt(&run.request, &feedback, &documents, &base).map_err(prompt_help)?
            };
            let reply = call_drafter(
                engine,
                run,
                baseline.workspace(&ws),
                &head,
                "Analista del alcance",
                prompt,
                &schema,
                &[],
                cancel,
            )
            .await?;
            baseline.settle(engine, run, &ws, &head, cancel).await?;
            let previous;
            (errors, previous) = match reply {
                DrafterReply::Invalid(message) => (message, String::new()),
                DrafterReply::Reply(reply) => match parse_json_reply::<ScopeProposal>(&reply) {
                    Err(message) => (message, reply.text),
                    Ok(proposal) => {
                        let found = check_scope(&proposal);
                        if found.is_empty() {
                            let revision = run.scoping.as_ref().map_or(0, |item| item.revision);
                            run.scoping = Some(Scoping {
                                revision: revision.saturating_add(1),
                                proposal,
                                ..Scoping::default()
                            });
                            run.phase = Phase::AwaitingScope;
                            return Ok(());
                        }
                        (found.join("\n"), reply.text)
                    }
                },
            };
            let trimmed: String = previous.chars().take(PREVIOUS_REPLY_CHARS).collect();
            feedback = previous_feedback.clone();
            if !feedback.is_empty() {
                feedback.push_str("\n\n");
            }
            feedback.push_str(&draft_feedback_from_validation(&errors, &trimmed));
        }
        Err(PhaseError::help("El alcance no es válido", errors))
    }
    .await;
    baseline.cleanup(engine, &id).await;
    result
}
