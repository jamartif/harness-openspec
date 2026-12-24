//! Número en el Dock y llamada de atención cuando una ejecución espera al usuario.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use harness_core::Phase;
use tauri::{AppHandle, Manager, UserAttentionType};

use crate::runs::{RunManager, RunSummary};

const MAIN_WINDOW: &str = "main";

/// Proyectos añadidos y ejecuciones que esperan al usuario en un cálculo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub projects: BTreeSet<String>,
    /// Identificador de la ejecución y proyecto al que pertenece.
    pub waiting: BTreeMap<String, String>,
}

/// Número que mostrar en el Dock y si hay que llamar la atención.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub count: usize,
    pub notify: bool,
}

/// Decide el número y si hay alguna ejecución nueva esperando en un proyecto ya conocido.
pub fn decide(previous: Option<&Snapshot>, current: &Snapshot) -> Decision {
    let count = current.waiting.len();
    let Some(previous) = previous else {
        return Decision {
            count,
            notify: false,
        };
    };
    let notify = current.waiting.iter().any(|(id, project_id)| {
        !previous.waiting.contains_key(id) && previous.projects.contains(project_id)
    });
    Decision { count, notify }
}

/// Una ejecución espera si pide una decisión, necesita ayuda o se detuvo por un error.
pub fn is_waiting(summary: &RunSummary) -> bool {
    summary.stopped
        || matches!(
            summary.phase,
            Phase::AwaitingScope | Phase::AwaitingSpec | Phase::AwaitingResult | Phase::NeedsHelp
        )
}

/// Lee los proyectos añadidos y las ejecuciones que esperan.
pub async fn read_snapshot(manager: &RunManager) -> Result<Snapshot, String> {
    let projects = manager.projects().list().map_err(|err| err.message)?;
    let list = manager.list_runs().await.map_err(|err| err.message)?;
    let mut snapshot = Snapshot::default();
    for project in projects {
        snapshot.projects.insert(project.id);
    }
    for run in list.items {
        if is_waiting(&run) {
            snapshot.waiting.insert(run.id, run.project_id);
        }
    }
    Ok(snapshot)
}

/// Calcula al arrancar y tras cada cambio del canal, sin despertarse a sí mismo.
pub async fn run_loop<F, Fut, A>(
    mut changes: tokio::sync::watch::Receiver<u64>,
    mut fetch: F,
    mut apply: A,
) where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Snapshot, String>>,
    A: FnMut(Decision) -> Result<(), String>,
{
    let mut applied: Option<Snapshot> = None;
    loop {
        if let Ok(current) = fetch().await {
            let decision = decide(applied.as_ref(), &current);
            if apply(decision).is_ok() {
                applied = Some(current);
            }
        }
        if changes.changed().await.is_err() {
            break;
        }
    }
}

fn apply_to_window(app: &AppHandle, decision: Decision) -> Result<(), String> {
    let window = app
        .get_webview_window(MAIN_WINDOW)
        .ok_or_else(|| "No se encontró la ventana principal.".to_owned())?;
    let count = if decision.count == 0 {
        None
    } else {
        Some(i64::try_from(decision.count).unwrap_or(i64::MAX))
    };
    window
        .set_badge_count(count)
        .map_err(|err| err.to_string())?;
    if decision.notify {
        window
            .request_user_attention(Some(UserAttentionType::Informational))
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

/// Inicia la tarea de atención, que dura lo que dura la aplicación.
pub fn start(app: AppHandle, manager: RunManager) {
    let changes = manager.subscribe_changes();
    tauri::async_runtime::spawn(async move {
        run_loop(
            changes,
            || {
                let manager = manager.clone();
                async move { read_snapshot(&manager).await }
            },
            move |decision| apply_to_window(&app, decision),
        )
        .await;
    });
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use harness_core::{Depth, Phase, RunKind};
    use tokio::sync::mpsc;

    use super::*;

    fn snapshot(projects: &[&str], waiting: &[(&str, &str)]) -> Snapshot {
        Snapshot {
            projects: projects.iter().map(|id| (*id).to_owned()).collect(),
            waiting: waiting
                .iter()
                .map(|(id, project)| ((*id).to_owned(), (*project).to_owned()))
                .collect(),
        }
    }

    fn summary(phase: Phase, working: bool, stopped: bool) -> RunSummary {
        RunSummary {
            id: "r1".to_owned(),
            project_id: "p1".to_owned(),
            created_at: "2026-12-24T10:00:00Z".to_owned(),
            request: "Petición".to_owned(),
            title: None,
            kind: RunKind::Change,
            depth: Depth::Quick,
            phase,
            working,
            task_count: 0,
            stopped,
        }
    }

    #[test]
    fn arranque_con_ejecuciones_que_ya_esperaban_muestra_numero_sin_atencion() {
        let current = snapshot(&["p1"], &[("r1", "p1")]);
        assert_eq!(
            decide(None, &current),
            Decision {
                count: 1,
                notify: false,
            }
        );
    }

    #[test]
    fn una_nueva_en_un_proyecto_conocido_muestra_numero_y_llama_la_atencion() {
        let previous = snapshot(&["p1"], &[("r1", "p1")]);
        let current = snapshot(&["p1"], &[("r1", "p1"), ("r2", "p1")]);
        assert_eq!(
            decide(Some(&previous), &current),
            Decision {
                count: 2,
                notify: true,
            }
        );
    }

    #[test]
    fn una_que_deja_de_esperar_baja_el_numero_sin_llamar_la_atencion() {
        let previous = snapshot(&["p1"], &[("r1", "p1"), ("r2", "p1")]);
        let current = snapshot(&["p1"], &[("r1", "p1")]);
        assert_eq!(
            decide(Some(&previous), &current),
            Decision {
                count: 1,
                notify: false,
            }
        );
    }

    #[test]
    fn la_ultima_que_deja_de_esperar_quita_el_numero() {
        let previous = snapshot(&["p1"], &[("r1", "p1")]);
        let current = snapshot(&["p1"], &[]);
        assert_eq!(
            decide(Some(&previous), &current),
            Decision {
                count: 0,
                notify: false,
            }
        );
    }

    #[test]
    fn una_de_un_proyecto_recien_anadido_muestra_numero_sin_atencion() {
        let previous = snapshot(&["p1"], &[("r1", "p1")]);
        let current = snapshot(&["p1", "p2"], &[("r1", "p1"), ("r2", "p2")]);
        assert_eq!(
            decide(Some(&previous), &current),
            Decision {
                count: 2,
                notify: false,
            }
        );
    }

    #[test]
    fn pasar_de_esperar_a_trabajar_y_a_esperar_el_resultado_llama_la_atencion() {
        let awaiting_spec = snapshot(&["p1"], &[("r1", "p1")]);
        let working = snapshot(&["p1"], &[]);
        let awaiting_result = snapshot(&["p1"], &[("r1", "p1")]);
        assert_eq!(
            decide(None, &awaiting_spec),
            Decision {
                count: 1,
                notify: false,
            }
        );
        assert_eq!(
            decide(Some(&awaiting_spec), &working),
            Decision {
                count: 0,
                notify: false,
            }
        );
        assert_eq!(
            decide(Some(&working), &awaiting_result),
            Decision {
                count: 1,
                notify: true,
            }
        );
    }

    #[test]
    fn espera_con_fases_de_aprobacion_ayuda_o_trabajo_parado() {
        assert!(is_waiting(&summary(Phase::AwaitingScope, false, false)));
        assert!(is_waiting(&summary(Phase::AwaitingSpec, false, false)));
        assert!(is_waiting(&summary(Phase::AwaitingResult, false, false)));
        assert!(is_waiting(&summary(Phase::NeedsHelp, false, false)));
        assert!(is_waiting(&summary(Phase::Drafting, false, true)));
        assert!(!is_waiting(&summary(Phase::Drafting, true, false)));
        assert!(!is_waiting(&summary(Phase::Drafting, false, false)));
        assert!(!is_waiting(&summary(Phase::Delivered, false, false)));
        assert!(!is_waiting(&summary(Phase::Discarded, false, false)));
    }

    #[tokio::test]
    async fn fallo_al_leer_no_cambia_el_estado_y_se_reintenta_con_el_siguiente_cambio() {
        let (change_tx, change_rx) = tokio::sync::watch::channel(0u64);
        let results = Arc::new(Mutex::new(VecDeque::from([
            Ok(snapshot(&["p1"], &[("r1", "p1")])),
            Err("no se pudo leer".to_owned()),
            Ok(snapshot(&["p1"], &[("r1", "p1"), ("r2", "p1")])),
        ])));
        let (fetched_tx, mut fetched_rx) = mpsc::unbounded_channel::<()>();
        let fetch = move || {
            let results = results.clone();
            let fetched_tx = fetched_tx.clone();
            async move {
                let result = results
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("lectura preparada");
                fetched_tx.send(()).unwrap();
                result
            }
        };
        let decisions = Arc::new(Mutex::new(Vec::<Decision>::new()));
        let (applied_tx, mut applied_rx) = mpsc::unbounded_channel::<()>();
        let apply = {
            let decisions = decisions.clone();
            move |decision| {
                decisions.lock().unwrap().push(decision);
                applied_tx.send(()).unwrap();
                Ok(())
            }
        };
        let task = tokio::spawn(run_loop(change_rx, fetch, apply));
        tokio::time::timeout(Duration::from_secs(5), fetched_rx.recv())
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), applied_rx.recv())
            .await
            .unwrap()
            .unwrap();

        change_tx.send(1).unwrap();
        tokio::time::timeout(Duration::from_secs(5), fetched_rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(decisions.lock().unwrap().len(), 1);
        change_tx.send(2).unwrap();
        tokio::time::timeout(Duration::from_secs(5), fetched_rx.recv())
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), applied_rx.recv())
            .await
            .unwrap()
            .unwrap();

        let decisions = decisions.lock().unwrap().clone();
        assert_eq!(
            decisions,
            vec![
                Decision {
                    count: 1,
                    notify: false,
                },
                Decision {
                    count: 2,
                    notify: true,
                },
            ]
        );
        drop(change_tx);
        tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn fallo_al_avisar_no_cuenta_como_aplicado_y_se_reintenta_con_el_siguiente_cambio() {
        let (change_tx, change_rx) = tokio::sync::watch::channel(0u64);
        let results = Arc::new(Mutex::new(VecDeque::from([
            Ok(snapshot(&["p1"], &[("r1", "p1")])),
            Ok(snapshot(&["p1"], &[("r1", "p1"), ("r2", "p1")])),
            Ok(snapshot(&["p1"], &[("r1", "p1"), ("r2", "p1")])),
        ])));
        let (fetched_tx, mut fetched_rx) = mpsc::unbounded_channel::<()>();
        let fetch = move || {
            let results = results.clone();
            let fetched_tx = fetched_tx.clone();
            async move {
                let result = results
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("lectura preparada");
                fetched_tx.send(()).unwrap();
                result
            }
        };
        let decisions = Arc::new(Mutex::new(Vec::<Decision>::new()));
        let (applied_tx, mut applied_rx) = mpsc::unbounded_channel::<()>();
        let apply = {
            let decisions = decisions.clone();
            let mut calls = 0usize;
            move |decision| {
                decisions.lock().unwrap().push(decision);
                calls += 1;
                if calls == 2 {
                    return Err("no se pudo avisar".to_owned());
                }
                applied_tx.send(()).unwrap();
                Ok(())
            }
        };
        let task = tokio::spawn(run_loop(change_rx, fetch, apply));
        tokio::time::timeout(Duration::from_secs(5), fetched_rx.recv())
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), applied_rx.recv())
            .await
            .unwrap()
            .unwrap();

        change_tx.send(1).unwrap();
        tokio::time::timeout(Duration::from_secs(5), fetched_rx.recv())
            .await
            .unwrap()
            .unwrap();
        change_tx.send(2).unwrap();
        tokio::time::timeout(Duration::from_secs(5), fetched_rx.recv())
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), applied_rx.recv())
            .await
            .unwrap()
            .unwrap();

        let decisions = decisions.lock().unwrap().clone();
        assert_eq!(
            decisions,
            vec![
                Decision {
                    count: 1,
                    notify: false,
                },
                Decision {
                    count: 2,
                    notify: true,
                },
                Decision {
                    count: 2,
                    notify: true,
                },
            ]
        );
        drop(change_tx);
        tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .unwrap()
            .unwrap();
    }
}
