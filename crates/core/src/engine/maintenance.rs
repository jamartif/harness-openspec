//! Limpieza de copias entregadas y recuperación de ejecuciones al arrancar.

use std::fs;
use std::io;

use harness_runner::kill_leftovers;

use crate::model::{CoreError, EventKind, Phase};

use super::Engine;

impl Engine {
    /// Borra `workspace/`, `reviews/` y `lectura/` de una ejecución entregada. Es idempotente.
    pub async fn clean(&self, id: &str) -> Result<(), CoreError> {
        let _lock = self.store.lock(id)?;
        let run = self.store.load(id)?;
        if run.phase != Phase::Delivered {
            return Err(CoreError::WrongPhase);
        }
        self.remove_copies(id)
    }

    /// Borrado común, sin tomar el bloqueo; quien llama ya lo tiene.
    pub(super) fn remove_copies(&self, id: &str) -> Result<(), CoreError> {
        let workspace = self.store.workspace_dir(id)?;
        let reviews = self.store.reviews_dir(id)?;
        let lectura = self.store.reading_dir(id)?;
        for dir in [workspace, reviews, lectura] {
            match fs::remove_dir_all(&dir) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => {
                    let name = dir
                        .file_name()
                        .map(|value| value.to_string_lossy().into_owned())
                        .unwrap_or_else(|| dir.display().to_string());
                    let _ = self.store.append_event(
                        id,
                        EventKind::Warning,
                        &format!("No se pudo borrar {name}: {err}"),
                    );
                }
            }
        }
        Ok(())
    }

    /// Recorre las ejecuciones al arrancar: termina procesos huérfanos de las
    /// que están en una fase de trabajo y el bloqueo está libre, sin cambiar
    /// fases. Devuelve los ids entregados a los que aún les queda copia o revisiones.
    pub fn recover(&self) -> Vec<String> {
        self.recover_drift();
        let mut delivered = Vec::new();
        let entries = match self.store.scan_runs() {
            Ok(entries) => entries,
            Err(_) => return delivered,
        };
        for (id, loaded) in entries {
            let run = match loaded {
                Ok(run) => run,
                Err(err) => {
                    let _ = self.store.append_event(
                        &id,
                        EventKind::Warning,
                        &format!("No se pudo leer la ejecución al recuperarla: {err}"),
                    );
                    continue;
                }
            };
            match run.phase {
                Phase::Preparing
                | Phase::Scoping
                | Phase::Drafting
                | Phase::ReviewingSpec
                | Phase::Implementing { .. }
                | Phase::ReviewingDiff
                | Phase::Delivering => match self.store.lock(&run.id) {
                    Ok(_lock) => {
                        let outcome: Result<(), String> = match self.store.procs_dir(&run.id) {
                            Ok(procs) => kill_leftovers(&procs)
                                .map(|_| ())
                                .map_err(|err| err.to_string()),
                            Err(err) => Err(err.to_string()),
                        };
                        if let Err(err) = outcome {
                            let _ = self.store.append_event(
                                &run.id,
                                EventKind::Warning,
                                &format!("No se pudieron terminar los procesos restantes: {err}"),
                            );
                        }
                    }
                    Err(CoreError::Busy) => {}
                    Err(err) => {
                        let _ = self.store.append_event(
                            &run.id,
                            EventKind::Warning,
                            &format!("No se pudo bloquear la ejecución al recuperarla: {err}"),
                        );
                    }
                },
                Phase::Delivered => {
                    let has_workspace = self
                        .store
                        .workspace_dir(&run.id)
                        .map(|path| path.exists())
                        .unwrap_or(false);
                    let has_reviews = self
                        .store
                        .reviews_dir(&run.id)
                        .map(|path| path.exists())
                        .unwrap_or(false);
                    let has_lectura = self
                        .store
                        .reading_dir(&run.id)
                        .map(|path| path.exists())
                        .unwrap_or(false);
                    if has_workspace || has_reviews || has_lectura {
                        delivered.push(run.id);
                    }
                }
                _ => {}
            }
        }
        delivered.sort();
        delivered
    }
}
