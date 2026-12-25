//! Fase de revisión de la propuesta: revisores en paralelo, dos en la revisión
//! rápida y cuatro en la completa, más los agentes propios que revisan aquí.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use futures::future::join_all;
use harness_skills::Snapshot;
use harness_workspace::Workspace;
use tokio_util::sync::CancellationToken;

use crate::findings::validate_findings;
use crate::model::{
    AgentKind, CoreError, Depth, Phase, Review, ReviewKind, ReviewStage, Role, Run, RunAgent,
};
use crate::prompts::{
    format_approved_scope, review as review_prompt, review_agent_spec, review_design_full,
};

use super::review_common::{
    collect_change_files, collect_code_files, prepare_folder, run_reviewer, validation_files,
    write_review_file,
};
use super::skills;
use super::{reset_worktree, ws_help, Engine, PhaseError, PhaseResult};

struct Reviewer {
    kind: ReviewKind,
    suffix: String,
    label: String,
    prompt: Result<String, CoreError>,
    /// Lo que ve en su carpeta y contra lo que se validan sus citas.
    files: Vec<(PathBuf, Vec<u8>)>,
    /// Si recibe las skills activas para revisar.
    with_skills: bool,
    /// Agente propio que hace esta revisión.
    agent: Option<RunAgent>,
}

pub(super) async fn reviewing_spec(
    engine: &Engine,
    run: &mut Run,
    cancel: &CancellationToken,
    _procs: &Path,
    snapshots: &BTreeMap<String, Snapshot>,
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

    let approved_scope = run.scoping.as_ref().and_then(format_approved_scope);

    let workspace_dir = engine
        .store
        .workspace_dir(&run.id)
        .map_err(PhaseError::Store)?;
    let ws = Workspace::open(workspace_dir);
    ws.unshield()
        .map_err(|err| ws_help("No se pudo restaurar la copia privada", err))?;
    reset_worktree(engine, &run.id, &ws, &head).await?;

    let round = run
        .spec_reviews
        .iter()
        .map(|review| review.round)
        .max()
        .unwrap_or(0)
        .saturating_add(1);

    let change_entries = collect_change_files(engine, &run.id, &ws, &base, &change_id).await?;
    let mut capabilities: Vec<String> = change_entries
        .iter()
        .filter_map(|(path, _)| {
            let text = path.to_str()?;
            let capability = text.strip_prefix("specs/")?.strip_suffix("/spec.md")?;
            if capability.is_empty() || capability.contains('/') {
                return None;
            }
            Some(capability.to_owned())
        })
        .collect();
    capabilities.sort();
    capabilities.dedup();
    let mut current_specs = Vec::new();
    for capability in capabilities {
        let path = format!("openspec/specs/{capability}/spec.md");
        let Some(bytes) = ws
            .read_at(&head, &path)
            .await
            .map_err(|err| ws_help("No se pudo leer la especificación vigente", err))?
        else {
            continue;
        };
        current_specs.push((
            PathBuf::from("vigente").join(format!("{capability}.md")),
            bytes,
        ));
    }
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

    let change_files = change_entries;
    let code_files: Vec<(PathBuf, Vec<u8>)> = code_entries
        .into_iter()
        .map(|(rel, bytes)| (Path::new("codigo").join(rel), bytes))
        .collect();
    let overview_file = run
        .change
        .as_ref()
        .and_then(|change| change.overview.as_ref())
        .map(|overview| {
            (
                PathBuf::from("resumen.md"),
                format!(
                    "# Resumen\n\n## Por qué\n\n{}\n\n## Qué se va a hacer\n\n{}\n",
                    overview.why, overview.what
                )
                .into_bytes(),
            )
        });

    let mut comprehension = change_files.clone();
    comprehension.extend(overview_file);
    let mut with_code = change_files;
    with_code.extend(code_files);
    with_code.extend(current_specs);

    let scope_file = if run.depth == Depth::Full {
        let Some(scope) = approved_scope else {
            return Err(PhaseError::help(
                "Falta el alcance aprobado",
                "la ejecución no tiene un alcance aprobado con el que revisar",
            ));
        };
        Some((PathBuf::from("alcance.md"), scope.into_bytes()))
    } else {
        None
    };
    let design_files = {
        let mut files = with_code.clone();
        if let Some(scope) = scope_file {
            files.push(scope);
        }
        files
    };

    let mut reviewers = vec![Reviewer {
        kind: ReviewKind::Comprehension,
        suffix: "comprehension".to_owned(),
        label: "Revisor de comprensión".to_owned(),
        prompt: review_prompt(ReviewKind::Comprehension),
        files: comprehension,
        with_skills: false,
        agent: None,
    }];
    match run.depth {
        Depth::Quick => reviewers.push(Reviewer {
            kind: ReviewKind::Design,
            suffix: "design".to_owned(),
            label: "Revisor de diseño".to_owned(),
            prompt: review_prompt(ReviewKind::Design),
            files: design_files.clone(),
            with_skills: true,
            agent: None,
        }),
        Depth::Full => {
            let mut simplicity = design_files.clone();
            simplicity.push((
                PathBuf::from("peticion.md"),
                run.request.clone().into_bytes(),
            ));
            reviewers.extend([
                Reviewer {
                    kind: ReviewKind::Simplicity,
                    suffix: "simplicity".to_owned(),
                    label: "Revisor de simplicidad".to_owned(),
                    prompt: review_prompt(ReviewKind::Simplicity),
                    files: simplicity,
                    with_skills: false,
                    agent: None,
                },
                Reviewer {
                    kind: ReviewKind::Design,
                    suffix: "design".to_owned(),
                    label: "Revisor de diseño".to_owned(),
                    prompt: review_design_full(),
                    files: design_files.clone(),
                    with_skills: true,
                    agent: None,
                },
                Reviewer {
                    kind: ReviewKind::Readiness,
                    suffix: "readiness".to_owned(),
                    label: "Revisor de preparación".to_owned(),
                    prompt: review_prompt(ReviewKind::Readiness),
                    files: with_code,
                    with_skills: false,
                    agent: None,
                },
            ]);
        }
    }

    for (index, agent) in run
        .agents
        .iter()
        .filter(|agent| {
            agent.kind == AgentKind::Reviewer && agent.stages.contains(&ReviewStage::Spec)
        })
        .enumerate()
    {
        reviewers.push(Reviewer {
            kind: ReviewKind::Custom,
            suffix: format!("agente-{}", index + 1),
            label: format!("Agente «{}»", agent.name),
            prompt: review_agent_spec(),
            files: design_files.clone(),
            with_skills: false,
            agent: Some(agent.clone()),
        });
    }

    let reviews_root = engine
        .store
        .reviews_dir(&run.id)
        .map_err(PhaseError::Store)?;
    let mut prepared = Vec::with_capacity(reviewers.len());
    for reviewer in &reviewers {
        let folder = reviews_root.join(format!("{round}-{}", reviewer.suffix));
        prepare_folder(&folder)?;
        for (rel, bytes) in &reviewer.files {
            write_review_file(&folder, rel, bytes)?;
        }
        let prompt = reviewer.prompt.as_ref().map_err(|err| {
            PhaseError::help("No se pudo preparar el prompt del revisor", err.to_string())
        })?;
        let (prompt, skill_names, choice) = if let Some(agent) = &reviewer.agent {
            let (prompt, skill_names) = skills::apply_agent(prompt.clone(), run, snapshots, agent)?;
            let choice = agent
                .choice
                .clone()
                .unwrap_or_else(|| run.models.reviewer.clone());
            (prompt, skill_names, choice)
        } else if reviewer.with_skills {
            let selected = skills::for_role(run, snapshots, Role::Reviewer)?;
            let prompt = skills::apply(prompt.clone(), &selected)?;
            (
                prompt,
                skills::event_names(&selected),
                run.models.reviewer.clone(),
            )
        } else {
            (prompt.clone(), Vec::new(), run.models.reviewer.clone())
        };
        prepared.push((folder, prompt, skill_names, choice));
    }

    let runs = join_all(reviewers.iter().zip(&prepared).map(
        |(reviewer, (folder, prompt, skill_names, choice))| {
            run_reviewer(
                engine,
                &run.id,
                &reviewer.label,
                reviewer.agent.as_ref().map(|agent| agent.name.as_str()),
                folder,
                prompt,
                choice.clone(),
                skill_names,
                cancel,
            )
        },
    ))
    .await;

    let mut store_error: Option<CoreError> = None;
    let mut cancelled = false;
    let mut help_error: Option<PhaseError> = None;
    let mut reviews = Vec::with_capacity(reviewers.len());
    for (reviewer, finished) in reviewers.iter().zip(runs) {
        run.calls.extend(finished.records);
        match finished.outcome {
            Ok(output) => {
                let findings = validate_findings(&output, &validation_files(&reviewer.files, None));
                reviews.push(Review {
                    kind: reviewer.kind,
                    agent: reviewer.agent.as_ref().map(|agent| agent.id.clone()),
                    round,
                    summary: output.summary,
                    findings,
                });
            }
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

    let blocking = reviews
        .iter()
        .any(|review| review.findings.iter().any(|finding| finding.blocking));
    run.spec_reviews.extend(reviews);

    if blocking && !run.redrafted {
        run.redrafted = true;
        run.phase = Phase::Drafting;
    } else {
        run.phase = Phase::AwaitingSpec;
    }
    Ok(())
}
