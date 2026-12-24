//! Fase de entrega: archivado del cambio y rama local en el origen.

use std::path::Path;

use harness_workspace::Workspace;
use tokio_util::sync::CancellationToken;

use crate::model::{CoreError, EventKind, Phase, Run};
use crate::openspec::OpenSpec;

use super::{restore_copy, ws_help, Engine, PhaseError, PhaseResult};

pub(super) async fn delivering(
    engine: &Engine,
    run: &mut Run,
    cancel: &CancellationToken,
    procs: &Path,
) -> PhaseResult<()> {
    let Some(head) = run.head.clone() else {
        return Err(PhaseError::help(
            "Falta el commit de la entrega",
            "la ejecución no tiene head guardado",
        ));
    };
    let workspace_dir = engine
        .store
        .workspace_dir(&run.id)
        .map_err(PhaseError::Store)?;
    let ws = Workspace::open(workspace_dir);
    restore_copy(engine, &run.id, &ws, &head).await?;

    if !run.archived {
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
        let Some(change_id) = run.change.as_ref().map(|change| change.id.clone()) else {
            return Err(PhaseError::help(
                "Falta el cambio redactado",
                "la ejecución no tiene cambio que archivar",
            ));
        };
        let openspec = OpenSpec::locate(&engine.dirs)
            .map_err(|err| PhaseError::help("No se encontró OpenSpec", err.to_string()))?;
        match openspec
            .archive(&ws.work(), &change_id, cancel, Some(procs))
            .await
        {
            Ok(()) => {}
            Err(CoreError::Cancelled) => return Err(PhaseError::Cancelled),
            Err(err) => {
                return Err(PhaseError::help(
                    "No se pudo archivar el cambio con OpenSpec",
                    err.to_string(),
                ))
            }
        }
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
        let message = format!("chore(openspec): archivar {change_id}");
        let new_head = ws
            .commit(&message)
            .await
            .map_err(|err| ws_help("No se pudo guardar el archivo del cambio", err))?;
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
        run.head = Some(new_head);
        run.archived = true;
        engine.store.save(run).map_err(PhaseError::Store)?;
        engine.event(
            &run.id,
            EventKind::Info,
            &format!("Cambio archivado: {change_id}"),
        )?;
    }

    if cancel.is_cancelled() {
        return Err(PhaseError::Cancelled);
    }
    let run_branch = format!("harness/{}", run.id);
    ws.deliver(&run.project.repo, &run_branch)
        .await
        .map_err(|err| ws_help("No se pudo entregar la rama", err))?;
    run.phase = Phase::Delivered;
    engine.event(
        &run.id,
        EventKind::Info,
        &format!("Rama entregada: {run_branch}"),
    )?;
    Ok(())
}
