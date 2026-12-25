//! Comprobaciones de partida que siguen en marcha mientras se prepara el alcance o se redacta.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use harness_workspace::{Workspace, WorkspaceError};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::checks::run_checks;
use crate::model::{CheckResult, CoreError, EventKind, Run};

use super::{ws_help, Engine, PhaseError, PhaseResult};

/// Comprobaciones de partida de una fase que comparte el trabajo con un agente.
pub(super) struct PendingBaseline {
    reading: Option<Workspace>,
    cancel: Option<CancellationToken>,
    task: Option<JoinHandle<Result<Vec<CheckResult>, CoreError>>>,
    reading_dir: Option<PathBuf>,
}

impl PendingBaseline {
    pub(super) async fn start(
        engine: &Engine,
        run: &Run,
        ws: &Workspace,
        cancel: &CancellationToken,
        procs: &Path,
    ) -> PhaseResult<Self> {
        let mut pending = Self {
            reading: None,
            cancel: None,
            task: None,
            reading_dir: None,
        };
        if !run.baseline_pending {
            return Ok(pending);
        }
        let outcome = pending.start_checks(engine, run, ws, cancel, procs).await;
        if let Err(err) = outcome {
            pending.cleanup(engine, &run.id).await;
            return Err(err);
        }
        Ok(pending)
    }

    async fn start_checks(
        &mut self,
        engine: &Engine,
        run: &Run,
        ws: &Workspace,
        cancel: &CancellationToken,
        procs: &Path,
    ) -> PhaseResult<()> {
        let reading_dir = engine
            .store
            .reading_dir(&run.id)
            .map_err(PhaseError::Store)?;
        self.reading_dir = Some(reading_dir.clone());
        match fs::remove_dir_all(&reading_dir) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(PhaseError::help(
                    "No se pudo preparar la copia de lectura",
                    err.to_string(),
                ));
            }
        }
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
        let run_branch = format!("harness/{}", run.id);
        let (reading, _) = Workspace::create(
            &reading_dir,
            ws.work(),
            &run_branch,
            "lectura",
            cancel,
            Some(procs),
        )
        .await
        .map_err(|err| match err {
            WorkspaceError::Cancelled => PhaseError::Cancelled,
            other => PhaseError::help("No se pudo crear la copia de lectura", other.to_string()),
        })?;
        self.reading = Some(reading);
        engine.event(
            &run.id,
            EventKind::Info,
            "Comprobando el estado de partida mientras se prepara la propuesta",
        )?;

        let search_path = engine.search_path()?;
        let work = ws.work();
        let checks = run.project.checks.clone();
        let timeout = Duration::from_secs(run.project.check_timeout_secs);
        let procs = procs.to_path_buf();
        let child = cancel.child_token();
        self.cancel = Some(child.clone());
        if cancel.is_cancelled() {
            return Err(PhaseError::Cancelled);
        }
        let task = tokio::spawn(async move {
            run_checks(
                &work,
                &checks,
                &[],
                timeout,
                &search_path,
                &child,
                Some(&procs),
            )
            .await
        });
        self.task = Some(task);
        Ok(())
    }

    /// La copia en la que leen los agentes mientras las comprobaciones siguen en marcha.
    pub(super) fn workspace<'a>(&'a self, work: &'a Workspace) -> &'a Workspace {
        self.reading.as_ref().unwrap_or(work)
    }

    pub(super) async fn settle(
        &mut self,
        engine: &Engine,
        run: &mut Run,
        ws: &Workspace,
        head: &str,
        cancel: &CancellationToken,
    ) -> PhaseResult<()> {
        let Some(task) = self.task.as_ref() else {
            return Ok(());
        };
        if !task.is_finished() {
            engine.event(
                &run.id,
                EventKind::Info,
                "Esperando a que terminen las comprobaciones de partida",
            )?;
        }
        let Some(task) = self.task.take() else {
            return Ok(());
        };
        let joined = task.await;
        if cancel.is_cancelled() {
            self.cleanup(engine, &run.id).await;
            return Err(PhaseError::Cancelled);
        }
        let results = match joined {
            Ok(Ok(results)) => results,
            Ok(Err(CoreError::Cancelled)) => {
                self.cleanup(engine, &run.id).await;
                return Err(PhaseError::Cancelled);
            }
            Ok(Err(err)) => {
                self.cleanup(engine, &run.id).await;
                return Err(PhaseError::help(
                    "No se pudieron ejecutar las comprobaciones",
                    err.to_string(),
                ));
            }
            Err(err) => {
                self.cleanup(engine, &run.id).await;
                return Err(PhaseError::help(
                    "No se pudieron ejecutar las comprobaciones",
                    err.to_string(),
                ));
            }
        };
        if cancel.is_cancelled() {
            self.cleanup(engine, &run.id).await;
            return Err(PhaseError::Cancelled);
        }

        run.baseline = results;
        run.baseline_pending = false;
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

        let reset = reset_after_checks(engine, &run.id, ws, head).await;
        self.delete_reading(engine, &run.id);
        reset?;
        engine.event(&run.id, EventKind::Info, "Estado de partida comprobado")?;
        Ok(())
    }

    /// Cancela las comprobaciones que sigan vivas, espera a que terminen y borra la copia de lectura.
    pub(super) async fn cleanup(&mut self, engine: &Engine, run_id: &str) {
        if let Some(token) = self.cancel.take() {
            token.cancel();
        }
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
        self.delete_reading(engine, run_id);
    }

    fn delete_reading(&mut self, engine: &Engine, run_id: &str) {
        self.reading = None;
        self.cancel = None;
        let Some(dir) = self.reading_dir.take() else {
            return;
        };
        match fs::remove_dir_all(&dir) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => {
                let name = dir
                    .file_name()
                    .map(|value| value.to_string_lossy().into_owned())
                    .unwrap_or_else(|| dir.display().to_string());
                let _ = engine.event(
                    run_id,
                    EventKind::Warning,
                    &format!("No se pudo borrar {name}: {err}"),
                );
            }
        }
    }
}

async fn reset_after_checks(
    engine: &Engine,
    run_id: &str,
    ws: &Workspace,
    head: &str,
) -> PhaseResult<()> {
    let discarded = ws
        .reset(head)
        .await
        .map_err(|err| ws_help("No se pudo reiniciar la copia privada", err))?;
    if !discarded.is_empty() {
        engine.event(
            run_id,
            EventKind::Warning,
            &format!(
                "Las comprobaciones generaron archivos que se descartan: {}",
                discarded.join(", ")
            ),
        )?;
    }
    Ok(())
}
