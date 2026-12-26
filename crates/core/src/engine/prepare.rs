//! Fase de preparación: copia privada, preparación, comprobaciones y OpenSpec.

use std::fs;
use std::path::Path;
use std::time::Duration;

use harness_workspace::{Workspace, WorkspaceError};
use tokio_util::sync::CancellationToken;

use crate::checks::{run_checks, run_command};
use crate::model::{CoreError, Depth, EventKind, Phase, Run, RunKind};
use crate::openspec::OpenSpec;

use super::{Engine, PhaseError, PhaseResult};

fn ws_help(reason: &str, err: WorkspaceError) -> PhaseError {
    PhaseError::help(reason, err.to_string())
}

fn command_help(reason: &str, err: CoreError) -> PhaseError {
    match err {
        CoreError::Cancelled => PhaseError::Cancelled,
        other => PhaseError::help(reason, other.to_string()),
    }
}

async fn reset_with_warning(
    engine: &Engine,
    run_id: &str,
    ws: &Workspace,
    base: &str,
    reason: &str,
) -> PhaseResult<()> {
    let discarded = ws
        .reset(base)
        .await
        .map_err(|err| ws_help("No se pudo reiniciar la copia privada", err))?;
    if !discarded.is_empty() {
        engine.event(
            run_id,
            EventKind::Warning,
            &format!("{reason}: {}", discarded.join(", ")),
        )?;
    }
    Ok(())
}

pub(super) async fn prepare(
    engine: &Engine,
    run: &mut Run,
    cancel: &CancellationToken,
    procs: &Path,
) -> PhaseResult<()> {
    run.baseline_pending = false;
    let run_dir = engine.store.run_dir(&run.id).map_err(PhaseError::Store)?;
    let openspec = OpenSpec::locate(&engine.dirs)
        .map_err(|err| PhaseError::help("No se encontró OpenSpec", err.to_string()))?;
    match openspec.check_version(&run_dir, cancel, Some(procs)).await {
        Ok(()) => {}
        Err(CoreError::Cancelled) => return Err(PhaseError::Cancelled),
        Err(err) => {
            return Err(PhaseError::help(
                "OpenSpec no está disponible o su versión no es válida",
                err.to_string(),
            ));
        }
    }

    let workspace_dir = engine
        .store
        .workspace_dir(&run.id)
        .map_err(PhaseError::Store)?;
    let run_branch = format!("harness/{}", run.id);
    let (ws, info) = Workspace::create(
        &workspace_dir,
        &run.project.repo,
        &run.project.base_branch,
        &run_branch,
        cancel,
        Some(procs),
    )
    .await
    .map_err(|err| match err {
        WorkspaceError::Cancelled => PhaseError::Cancelled,
        other => ws_help("No se pudo crear la copia privada", other),
    })?;

    let base_commit = info.base_commit;

    if info.dirty {
        engine.event(
            &run.id,
            EventKind::Warning,
            "El repositorio tiene cambios sin guardar; la copia parte del último commit",
        )?;
    }

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    ws.unshield()
        .map_err(|err| ws_help("No se pudo restaurar la copia privada", err))?;
    let search_path = engine.search_path()?;
    let timeout = Duration::from_secs(run.project.check_timeout_secs);
    let is_project = run.kind == RunKind::Project;
    if is_project {
        run.baseline.clear();
    }

    if !is_project {
        for command in &run.project.setup {
            let outcome = run_command(
                &ws.work(),
                command,
                timeout,
                &search_path,
                cancel,
                Some(procs),
            )
            .await
            .map_err(|err| command_help("No se pudo ejecutar la preparación", err))?;
            if !outcome.passed {
                let detail = if outcome.output_tail.is_empty() {
                    format!("el comando de preparación «{command}» falló sin salida")
                } else {
                    outcome.output_tail
                };
                return Err(PhaseError::help("La preparación falló", detail));
            }
        }

        reset_with_warning(
            engine,
            &run.id,
            &ws,
            &base_commit,
            "La preparación cambió archivos que se descartan",
        )
        .await?;
    }

    let checks_pending = run.kind == RunKind::Change && !run.project.checks.is_empty();
    if !is_project {
        if run.project.checks.is_empty() {
            engine.event(
                &run.id,
                EventKind::Warning,
                "El proyecto no define comprobaciones; no se verificará nada",
            )?;
        } else if !checks_pending {
            let results = run_checks(
                &ws.work(),
                &run.project.checks,
                &[],
                timeout,
                &search_path,
                cancel,
                Some(procs),
            )
            .await
            .map_err(|err| command_help("No se pudieron ejecutar las comprobaciones", err))?;
            run.baseline = results;
            let failed: Vec<&str> = run
                .baseline
                .iter()
                .filter(|result| !result.passed)
                .map(|result| result.name.as_str())
                .collect();
            if !failed.is_empty() {
                engine.event(
                    &run.id,
                    EventKind::Warning,
                    &format!("Comprobaciones que ya fallaban: {}", failed.join(", ")),
                )?;
            }
        }

        if !checks_pending {
            reset_with_warning(
                engine,
                &run.id,
                &ws,
                &base_commit,
                "Las comprobaciones generaron archivos que se descartan",
            )
            .await?;
        }
    }

    let config_path = ws.work().join("openspec/config.yaml");
    let needs_init = fs::symlink_metadata(&config_path).is_err();
    match openspec.init(&ws.work(), cancel, Some(procs)).await {
        Ok(()) => {}
        Err(CoreError::Cancelled) => return Err(PhaseError::Cancelled),
        Err(err) => {
            return Err(PhaseError::help(
                "No se pudo inicializar OpenSpec",
                err.to_string(),
            ));
        }
    }

    let mut head = base_commit.clone();
    if needs_init {
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
        head = ws
            .commit("chore(openspec): inicializar OpenSpec")
            .await
            .map_err(|err| ws_help("No se pudo guardar la inicialización de OpenSpec", err))?;
    }

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }

    run.base_commit = Some(base_commit);
    run.head = Some(head);
    run.baseline_pending = checks_pending;
    run.phase = match run.depth {
        Depth::Full => Phase::Scoping,
        Depth::Quick => Phase::Drafting,
    };
    Ok(())
}
