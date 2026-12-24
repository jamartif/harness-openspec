//! Fase de revisión de la propuesta: dos revisores en paralelo.

use std::path::Path;

use harness_workspace::Workspace;
use tokio_util::sync::CancellationToken;

use crate::findings::validate_findings;
use crate::model::{CoreError, Phase, Review, ReviewKind, Run};
use crate::prompts::review as review_prompt;

use super::review_common::{
    collect_change_files, collect_code_files, prepare_folder, run_reviewer, validation_files,
    write_review_file,
};
use super::{reset_worktree, ws_help, Engine, PhaseError, PhaseResult};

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
    reset_worktree(engine, &run.id, &ws, &head).await?;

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
    let overview_file = run
        .change
        .as_ref()
        .and_then(|change| change.overview.as_ref())
        .map(|overview| {
            (
                "resumen.md".to_owned(),
                format!(
                    "# Resumen\n\n## Por qué\n\n{}\n\n## Qué se va a hacer\n\n{}\n",
                    overview.why, overview.what
                ),
            )
        });
    if let Some((name, content)) = &overview_file {
        write_review_file(&comp_folder, Path::new(name), content.as_bytes())?;
    }
    for (rel, bytes) in &code_entries {
        write_review_file(&design_folder, &Path::new("codigo").join(rel), bytes)?;
    }

    let mut comp_files = validation_files(&change_entries, None);
    if let Some(file) = &overview_file {
        comp_files.push(file.clone());
    }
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
    let mut outputs: [Option<crate::findings::ReviewOutput>; 2] = [None, None];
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
