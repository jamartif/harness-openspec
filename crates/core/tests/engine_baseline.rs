mod common;
use common::*;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use harness_agents::AgentError;
use harness_core::{Check, CoreError, Depth, Phase, ProjectConfig, Run, RunKind, Store};
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

fn quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

fn project_with_checks(fixture: &Fixture, checks: &[(&str, &str)]) -> ProjectConfig {
    let mut project = fixture.project();
    project.checks = checks
        .iter()
        .map(|(name, command)| Check {
            name: (*name).to_owned(),
            command: (*command).to_owned(),
            fix: None,
        })
        .collect();
    project
}

fn start_full(fixture: &Fixture, project: ProjectConfig) -> Run {
    fixture
        .engine
        .start(harness_core::NewRun {
            request: "Añade envío gratis".to_owned(),
            project,
            models: harness_core::Models::default(),
            kind: RunKind::Change,
            depth: Depth::Full,
            skills: Vec::new(),
            agents: Vec::new(),
            corrects: None,
        })
        .unwrap()
}

fn scope_json() -> Value {
    json!({
        "goal": "Vender más",
        "included": ["Envío gratis desde 50 euros"],
        "excluded": [],
        "alternatives": [
            {"name": "Regla fija", "description": "Un importe en el código", "tradeoffs": "Simple"}
        ],
        "recommended": 0,
        "questions": []
    })
}

fn draft() -> Value {
    draft_json(
        "envio-gratis",
        "Envío gratis",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    )
}

fn wait_sync(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn process_alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .arg("-0")
        .arg(pid.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

async fn wait_for_event(store: &Store, id: &str, needle: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if events_text(store, id).contains(needle) {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!(
                "no apareció el evento «{needle}» en:\n{}",
                events_text(store, id)
            );
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn drafting_empieza_antes_de_que_terminen_las_comprobaciones_y_lee_otra_copia() {
    let fixture = Fixture::with_config();
    let marker = fixture.tmp_path().join("marcador-drafter");
    let command = format!(
        "touch solo-comprobacion; while [ ! -f {} ]; do sleep 0.02; done",
        quote(&marker)
    );
    let project = project_with_checks(&fixture, &[("espera", &command)]);
    let run = fixture.start("Añade envío gratis", project);
    let id = run.id.clone();
    let reading = fixture.store.reading_dir(&id).unwrap();
    fs::create_dir_all(&reading).unwrap();
    write_file(&reading, "resto-de-una-ejecucion-anterior.txt", "viejo\n");

    let workspace_dir = fixture.store.workspace_dir(&id).unwrap();
    let work = fs::canonicalize(&workspace_dir).unwrap().join("work");
    let work_for_action = work.clone();
    let marker_for_action = marker.clone();
    let cwd_seen = Arc::new(Mutex::new(None::<PathBuf>));
    let cwd_seen_for_action = cwd_seen.clone();
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(move |req| {
                assert!(
                    wait_sync(Duration::from_secs(5), || {
                        work_for_action.join("solo-comprobacion").exists()
                    }),
                    "la comprobación no creó el archivo antes del redactor"
                );
                assert_ne!(req.cwd, work_for_action);
                assert!(!req.cwd.starts_with(&work_for_action));
                assert!(
                    req.cwd.ends_with("lectura/work"),
                    "cwd inesperado: {}",
                    req.cwd.display()
                );
                assert!(!req.cwd.join("solo-comprobacion").exists());
                assert!(!req.cwd.join("resto-de-una-ejecucion-anterior.txt").exists());
                *cwd_seen_for_action.lock().unwrap() = Some(req.cwd.clone());
                fs::write(&marker_for_action, b"listo").unwrap();
            }),
            reply: Ok(agent_reply_json(draft())),
        },
    );

    let before_review = Arc::new(Mutex::new(None::<(usize, bool, bool)>));
    let before_review_for_action = before_review.clone();
    let store_for_review = fixture.store.clone();
    let id_for_review = id.clone();
    fixture.runner.push(
        "comprehension",
        FakeStep::Act {
            action: Arc::new(move |_| {
                let saved = store_for_review.load(&id_for_review).unwrap();
                let passed = saved.baseline.iter().any(|result| result.passed);
                *before_review_for_action.lock().unwrap() =
                    Some((saved.baseline.len(), saved.baseline_pending, passed));
            }),
            reply: Ok(agent_reply_json(review_json("Se entiende.", vec![]))),
        },
    );
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));

    let done = tokio::time::timeout(Duration::from_secs(10), advance_ok(&fixture.engine, &id))
        .await
        .expect("las comprobaciones y el redactor no terminaron");
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(done.baseline.len(), 1);
    assert!(done.baseline[0].passed);
    assert!(!done.baseline_pending);
    assert!(cwd_seen.lock().unwrap().is_some());
    assert_eq!(*before_review.lock().unwrap(), Some((1, false, true)));
    assert!(!reading.exists());
    assert!(!work.join("solo-comprobacion").exists());
    let events = events_text(&fixture.store, &id);
    let launched = events
        .find("Comprobando el estado de partida mientras se prepara la propuesta")
        .unwrap();
    let completed = events.find("Estado de partida comprobado").unwrap();
    let drafter = events.find("Redactor: inicio").unwrap();
    let reviewer = events.find("Revisor de comprensión: inicio").unwrap();
    assert!(launched < drafter, "{events}");
    assert!(drafter < completed, "{events}");
    assert!(completed < reviewer, "{events}");
    assert!(
        events
            .contains("Las comprobaciones generaron archivos que se descartan: solo-comprobacion"),
        "{events}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scoping_completo_empieza_antes_de_que_terminen_las_comprobaciones() {
    let fixture = Fixture::with_config();
    let marker = fixture.tmp_path().join("marcador-scope");
    let command = format!(
        "touch solo-scope; while [ ! -f {} ]; do sleep 0.02; done",
        quote(&marker)
    );
    let project = project_with_checks(&fixture, &[("espera", &command)]);
    let run = start_full(&fixture, project);
    let id = run.id.clone();
    let workspace_dir = fixture.store.workspace_dir(&id).unwrap();
    let work = fs::canonicalize(&workspace_dir).unwrap().join("work");
    let work_for_action = work.clone();
    let marker_for_action = marker.clone();
    fixture.runner.push(
        "scope",
        FakeStep::Act {
            action: Arc::new(move |req| {
                assert!(
                    wait_sync(Duration::from_secs(5), || {
                        work_for_action.join("solo-scope").exists()
                    }),
                    "la comprobación no creó el archivo antes del alcance"
                );
                assert_ne!(req.cwd, work_for_action);
                assert!(!req.cwd.starts_with(&work_for_action));
                assert!(req.cwd.ends_with("lectura/work"));
                assert!(!req.cwd.join("solo-scope").exists());
                fs::write(&marker_for_action, b"listo").unwrap();
            }),
            reply: Ok(agent_reply_json(scope_json())),
        },
    );

    let done = tokio::time::timeout(Duration::from_secs(10), advance_ok(&fixture.engine, &id))
        .await
        .expect("el alcance y las comprobaciones no terminaron");
    assert_eq!(done.phase, Phase::AwaitingScope, "help: {:?}", done.help);
    assert_eq!(done.baseline.len(), 1);
    assert!(done.baseline[0].passed);
    assert!(!done.baseline_pending);
    assert!(!fixture.store.reading_dir(&id).unwrap().exists());
    assert!(!work.join("solo-scope").exists());
    let events = events_text(&fixture.store, &id);
    assert!(events.contains("Comprobando el estado de partida mientras se prepara la propuesta"));
    assert!(events.contains("Estado de partida comprobado"));
}

#[tokio::test]
async fn preparacion_que_falla_no_llama_a_ningun_agente_ni_lanza_comprobaciones() {
    let fixture = Fixture::with_config();
    let marker = fixture.tmp_path().join("comprobacion-no-lanzada");
    let mut project =
        project_with_checks(&fixture, &[("tests", &format!("touch {}", quote(&marker)))]);
    project.setup = vec!["echo 'preparación rota' >&2; exit 2".to_owned()];
    let run = fixture.start("Añade envío gratis", project);
    let id = run.id.clone();

    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.unwrap();
    assert_eq!(help.reason, "La preparación falló");
    assert!(help.detail.contains("preparación rota"));
    assert_eq!(help.resume_phase, Phase::Preparing);
    assert!(fixture.runner.requests().is_empty());
    assert!(failed.baseline.is_empty());
    assert!(!failed.baseline_pending);
    assert!(!fixture.store.reading_dir(&id).unwrap().exists());
    assert!(!marker.exists());
}

#[tokio::test]
async fn cancelar_durante_redaccion_y_comprobacion_mata_la_comprobacion_y_al_reanudar_se_repiten() {
    let fixture = Fixture::with_config();
    let ready = fixture.tmp_path().join("listo");
    let log = fixture.tmp_path().join("comprobaciones.log");
    let pid_file = fixture.tmp_path().join("comprobacion.pid");
    let command = format!(
        "printf 'x\\n' >> {log}; if [ ! -f {ready} ]; then echo $$ > {pid}; sleep 30; fi; exit 0",
        log = quote(&log),
        ready = quote(&ready),
        pid = quote(&pid_file)
    );
    let project = project_with_checks(&fixture, &[("larga", &command)]);
    let run = fixture.start("Añade envío gratis", project);
    let id = run.id.clone();
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "drafter",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );

    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let id_for_task = id.clone();
    let token = cancel.clone();
    let handle = tokio::spawn(async move { engine.advance(&id_for_task, &token, &|_| {}).await });
    tokio::time::timeout(Duration::from_secs(5), started.notified())
        .await
        .expect("el redactor no empezó");
    // El archivo existe antes de tener contenido: se espera a poder leer el PID.
    let pid: u32 = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(pid) = fs::read_to_string(&pid_file)
                .ok()
                .and_then(|text| text.trim().parse().ok())
            {
                return pid;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("la comprobación no escribió su PID");
    assert!(fixture.store.reading_dir(&id).unwrap().exists());

    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("la cancelación no terminó")
        .unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::Drafting);
    assert!(saved.baseline_pending);
    assert!(saved.baseline.is_empty());
    assert_eq!(saved.calls.len(), 1);
    assert!(!saved.calls[0].ok);
    assert!(!fixture.store.reading_dir(&id).unwrap().exists());
    assert!(!process_alive(pid), "la comprobación {pid} sigue viva");

    fs::write(&ready, b"listo").unwrap();
    fixture.runner.reply_json("drafter", draft());
    fixture.push_happy_reviews();
    let done = tokio::time::timeout(Duration::from_secs(10), advance_ok(&fixture.engine, &id))
        .await
        .expect("la reanudación no terminó");
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(done.baseline.len(), 1);
    assert!(done.baseline[0].passed);
    assert!(!done.baseline_pending);
    assert_eq!(fixture.runner.requests_for("drafter").len(), 2);
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 2);
    assert!(!fixture.store.reading_dir(&id).unwrap().exists());
}

#[tokio::test]
async fn cancelar_durante_settle_deja_baseline_pending_y_repite_al_reanudar() {
    let fixture = Fixture::with_config();
    let ready = fixture.tmp_path().join("listo");
    let pid_file = fixture.tmp_path().join("comprobacion.pid");
    let command = format!(
        "if [ ! -f {ready} ]; then echo $$ > {pid}; sleep 30; fi; exit 0",
        ready = quote(&ready),
        pid = quote(&pid_file)
    );
    let project = project_with_checks(&fixture, &[("larga", &command)]);
    let run = fixture.start("Añade envío gratis", project);
    let id = run.id.clone();
    fixture.runner.reply_json("drafter", draft());

    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let id_for_task = id.clone();
    let token = cancel.clone();
    let handle = tokio::spawn(async move { engine.advance(&id_for_task, &token, &|_| {}).await });
    wait_for_path(&pid_file).await;
    wait_for_event(
        &fixture.store,
        &id,
        "Esperando a que terminen las comprobaciones de partida",
    )
    .await;
    let pid: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("la cancelación no terminó")
        .unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::Drafting);
    assert!(saved.baseline_pending);
    assert!(saved.baseline.is_empty());
    assert_eq!(saved.calls.len(), 1);
    assert!(!fixture.store.reading_dir(&id).unwrap().exists());
    assert!(!process_alive(pid), "la comprobación {pid} sigue viva");

    fs::write(&ready, b"listo").unwrap();
    fixture.runner.reply_json("drafter", draft());
    fixture.push_happy_reviews();
    let done = tokio::time::timeout(Duration::from_secs(10), advance_ok(&fixture.engine, &id))
        .await
        .expect("la reanudación no terminó");
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(done.baseline.len(), 1);
    assert!(done.baseline[0].passed);
    assert!(!done.baseline_pending);
    assert!(!fixture.store.reading_dir(&id).unwrap().exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn error_del_agente_a_mitad_cancela_comprobaciones_y_conserva_la_llamada() {
    let fixture = Fixture::with_config();
    let pid_file = fixture.tmp_path().join("comprobacion.pid");
    let command = format!("echo $$ > {}; sleep 30", quote(&pid_file));
    let project = project_with_checks(&fixture, &[("larga", &command)]);
    let run = fixture.start("Añade envío gratis", project);
    let id = run.id.clone();
    let pid_for_action = pid_file.clone();
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(move |_| {
                assert!(
                    wait_sync(Duration::from_secs(5), || pid_for_action.exists()),
                    "la comprobación no empezó antes del fallo del redactor"
                );
            }),
            reply: Err(AgentError::Failed("fallo del redactor".to_owned())),
        },
    );

    let failed = tokio::time::timeout(Duration::from_secs(10), advance_ok(&fixture.engine, &id))
        .await
        .expect("el fallo del agente no terminó");
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.unwrap();
    assert_eq!(help.reason, "Redactor falló");
    assert_eq!(help.resume_phase, Phase::Drafting);
    assert!(failed.baseline_pending);
    assert!(failed.baseline.is_empty());
    assert_eq!(failed.calls.len(), 1);
    assert!(!failed.calls[0].ok);
    assert!(!fixture.store.reading_dir(&id).unwrap().exists());
    let pid: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(!process_alive(pid), "la comprobación {pid} sigue viva");
    let events = events_text(&fixture.store, &id);
    assert!(!events.contains("Estado de partida comprobado"), "{events}");
}

#[tokio::test]
async fn bug_sin_cambios_comprueba_antes_de_redactar_y_sin_copia_de_lectura() {
    let fixture = Fixture::with_config();
    let marker = fixture.tmp_path().join("comprobacion-bug");
    let command = format!("printf x > {}", quote(&marker));
    let project = project_with_checks(&fixture, &[("tests", &command)]);
    let run = fixture.start_bug("El total queda negativo", project);
    let id = run.id.clone();
    let reading = fixture.store.reading_dir(&id).unwrap();
    let marker_for_action = marker.clone();
    let reading_for_action = reading.clone();
    let checked = Arc::new(Mutex::new(false));
    let checked_for_action = checked.clone();
    let mut bug = draft_json(
        "corregir-total",
        "Corregir el total",
        vec![task_json(
            "Corregir",
            "Corrige src/app.js.",
            &["src/app.js"],
        )],
    );
    bug["skipSpecs"] = json!(true);
    bug["specs"] = json!([]);
    bug["diagnosis"] = json!({
        "expected": "El total nunca es negativo",
        "observed": "El total queda negativo",
        "cause": "src/app.js resta sin límite"
    });
    bug["reproduction"] = json!({
        "checks": ["tests"],
        "instructions": "Añade un test que falle por el total negativo.",
        "files": ["tests/bug.test.js"]
    });
    bug["noReproductionReason"] = Value::Null;
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(move |_| {
                assert!(marker_for_action.exists(), "las comprobaciones iban detrás");
                assert!(!reading_for_action.exists());
                *checked_for_action.lock().unwrap() = true;
            }),
            reply: Ok(agent_reply_json(bug)),
        },
    );
    fixture.push_happy_reviews();

    let done = tokio::time::timeout(Duration::from_secs(10), advance_ok(&fixture.engine, &id))
        .await
        .expect("el bug no terminó");
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(*checked.lock().unwrap());
    assert_eq!(done.baseline.len(), 1);
    assert!(done.baseline[0].passed);
    assert!(!done.baseline_pending);
    assert!(!reading.exists());
}

#[tokio::test]
async fn primera_respuesta_no_valida_espera_comprobaciones_y_reintenta_con_la_copia_de_trabajo() {
    let fixture = Fixture::with_config();
    let log = fixture.tmp_path().join("comprobaciones.log");
    let command = format!("printf 'x\\n' >> {}", quote(&log));
    let project = project_with_checks(&fixture, &[("tests", &command)]);
    let run = fixture.start("Añade envío gratis", project);
    let id = run.id.clone();
    let workspace_dir = fixture.store.workspace_dir(&id).unwrap();
    let work = fs::canonicalize(&workspace_dir).unwrap().join("work");
    let reading = fixture.store.reading_dir(&id).unwrap();
    let work_for_action = work.clone();
    let reading_for_action = reading.clone();
    let second_cwd = Arc::new(Mutex::new(None::<PathBuf>));
    let second_cwd_for_action = second_cwd.clone();

    fixture
        .runner
        .reply_error("drafter", AgentError::InvalidReply("sin JSON".to_owned()));
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(move |req| {
                assert!(!reading_for_action.exists());
                assert_eq!(req.cwd, work_for_action);
                *second_cwd_for_action.lock().unwrap() = Some(req.cwd.clone());
            }),
            reply: Ok(agent_reply_json(draft())),
        },
    );
    fixture.push_happy_reviews();

    let done = tokio::time::timeout(Duration::from_secs(10), advance_ok(&fixture.engine, &id))
        .await
        .expect("el reintento no terminó");
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let requests = fixture.runner.requests_for("drafter");
    assert_eq!(requests.len(), 2);
    assert!(requests[0].cwd.ends_with("lectura/work"));
    assert_eq!(second_cwd.lock().unwrap().as_ref(), Some(&work));
    assert_eq!(done.baseline.len(), 1);
    assert!(!done.baseline_pending);
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 1);
    assert!(!reading.exists());
}

#[tokio::test]
async fn ejecucion_antigua_a_mitad_de_alcance_sigue_sin_copia_de_lectura() {
    let fixture = Fixture::with_config();
    let log = fixture.tmp_path().join("comprobaciones.log");
    let command = format!("printf 'x\\n' >> {}", quote(&log));
    let project = project_with_checks(&fixture, &[("tests", &command)]);
    let run = start_full(&fixture, project);
    let id = run.id.clone();
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "scope",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let id_for_task = id.clone();
    let token = cancel.clone();
    let handle = tokio::spawn(async move { engine.advance(&id_for_task, &token, &|_| {}).await });
    tokio::time::timeout(Duration::from_secs(5), started.notified())
        .await
        .expect("el alcance no empezó");
    wait_for_path(&log).await;
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("la cancelación no terminó")
        .unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::Scoping);
    assert!(saved.baseline_pending);
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 1);

    let run_json = fixture.store.run_dir(&id).unwrap().join("run.json");
    let mut value: Value = serde_json::from_slice(&fs::read(&run_json).unwrap()).unwrap();
    value.as_object_mut().unwrap().remove("baselinePending");
    fs::write(&run_json, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(!fixture.store.load(&id).unwrap().baseline_pending);

    fixture.runner.reply_json("scope", scope_json());
    let done = tokio::time::timeout(Duration::from_secs(10), advance_ok(&fixture.engine, &id))
        .await
        .expect("la ejecución antigua no terminó");
    assert_eq!(done.phase, Phase::AwaitingScope, "help: {:?}", done.help);
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 1);
    assert!(!done.baseline_pending);
    assert!(!fixture.store.reading_dir(&id).unwrap().exists());
}

#[tokio::test]
async fn descartar_y_limpiar_borran_la_copia_de_lectura() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Añade envío gratis", fixture.project());
    let id = run.id.clone();
    let reading = fixture.store.reading_dir(&id).unwrap();
    write_file(&reading, "restos.txt", "restos\n");
    fixture.engine.discard(&id).await.unwrap();
    assert!(!reading.exists());

    let run = fixture.start("Otra", fixture.project());
    let id = run.id.clone();
    let reading = fixture.store.reading_dir(&id).unwrap();
    write_file(&reading, "restos.txt", "restos\n");
    let mut saved = fixture.store.load(&id).unwrap();
    saved.phase = Phase::Delivered;
    fixture.store.save(&saved).unwrap();
    fixture.engine.clean(&id).await.unwrap();
    assert!(!reading.exists());
}
