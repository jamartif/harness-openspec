mod common;
use common::*;

use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use harness_agents::{AgentError, AgentReply, AgentRequest, Usage};
use harness_core::{Check, CoreError, Decision, Engine, Phase, ProjectConfig, Role, Run, Scope};
use serde_json::Value;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

fn text_reply() -> Result<AgentReply, AgentError> {
    Ok(AgentReply {
        text: "Trabajo terminado.".to_owned(),
        json: None,
        usage: Usage {
            cost_usd: Some(0.002),
            input_tokens: Some(30),
            output_tokens: Some(10),
            model: None,
        },
        duration_ms: 12,
    })
}

fn edit_step(edits: Vec<(&'static str, &'static str)>) -> FakeStep {
    FakeStep::Act {
        action: Arc::new(move |req| {
            for (rel, content) in &edits {
                write_file(&req.cwd, rel, content);
            }
        }),
        reply: text_reply(),
    }
}

fn action_step<F>(action: F) -> FakeStep
where
    F: Fn(&AgentRequest) + Send + Sync + 'static,
{
    FakeStep::Act {
        action: Arc::new(action),
        reply: text_reply(),
    }
}

async fn to_awaiting_spec(fixture: &Fixture, draft: Value, project: ProjectConfig) -> Run {
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();
    let run = fixture.start("Petición", project);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    done
}

async fn approve(engine: &Engine, id: &str) -> Run {
    let tree = engine.approval_tree(id).await.unwrap();
    engine.decide(id, Decision::Approve { tree }).await.unwrap()
}

async fn to_awaiting_result(
    fixture: &Fixture,
    project: ProjectConfig,
    task_title: &str,
    rel: &'static str,
    content: &'static str,
) -> Run {
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json(task_title, "Hazlo.", &[rel])],
    );
    let run = to_awaiting_spec(fixture, draft, project).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![(rel, content)]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    done
}

#[tokio::test]
async fn dos_tareas_en_orden_con_un_commit_cada_una() {
    let fixture = Fixture::with_config();
    let project = fixture.project();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![
            task_json("Primera tarea", "Haz lo primero.", &["src/app.js"]),
            task_json("Segunda tarea", "Haz lo segundo.", &["src/otra.js"]),
        ],
    );
    let run = to_awaiting_spec(&fixture, draft, project).await;
    let id = run.id.clone();
    let base = run.base_commit.clone().unwrap();
    approve(&fixture.engine, &id).await;
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(req.prompt.contains("TAREA 1 DE 2: Primera tarea"));
            write_file(&req.cwd, "src/app.js", "uno\n");
        }),
    );
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(req.prompt.contains("TAREA 2 DE 2: Segunda tarea"));
            write_file(&req.cwd, "src/otra.js", "dos\n");
        }),
    );
    fixture.push_happy_diff();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let change = done.change.as_ref().unwrap();
    assert_eq!(change.tasks.len(), 2);
    let first = change.tasks[0].commit.clone().unwrap();
    let second = change.tasks[1].commit.clone().unwrap();
    assert_ne!(first, second);
    assert_eq!(done.head.as_deref(), Some(second.as_str()));
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);

    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        commit_subjects(&work, &base),
        vec![
            "Segunda tarea".to_owned(),
            "Primera tarea".to_owned(),
            "docs(openspec): Cambio".to_owned()
        ]
    );
    let tasks = fs::read_to_string(work.join("openspec/changes/cambio/tasks.md")).unwrap();
    assert!(tasks.contains("- [x] 1.1 Primera tarea"), "{tasks}");
    assert!(tasks.contains("- [x] 1.2 Segunda tarea"), "{tasks}");
    let result = done.result.unwrap();
    for path in ["src/app.js", "src/otra.js"] {
        assert!(
            result.files.iter().any(|file| file.path == path),
            "{}",
            result.files.len()
        );
    }
}

#[tokio::test]
async fn test_roto_reintento_conserva_ediciones_y_recibe_salida() {
    let fixture = Fixture::with_config();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "tests".to_owned(),
        command: "grep -q export src/app.js || { echo FALLO-DEL-TEST; exit 1; }".to_owned(),
    }];
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Arreglar", "Arregla el test.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, project).await;
    let id = run.id.clone();
    let base = run.base_commit.clone().unwrap();
    approve(&fixture.engine, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "broken\n")]));
    let seen = Arc::new(Mutex::new(false));
    let seen_clone = seen.clone();
    fixture.runner.push(
        "implementer",
        action_step(move |req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "broken\n"
            );
            assert!(
                req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"),
                "{}",
                req.prompt
            );
            assert!(req.prompt.contains("FALLO-DEL-TEST"), "{}", req.prompt);
            write_file(&req.cwd, "src/app.js", "export fixed\n");
            *seen_clone.lock().unwrap() = true;
        }),
    );
    fixture.push_happy_diff();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(*seen.lock().unwrap());
    let requests = fixture.runner.requests_for("implementer");
    assert_eq!(requests.len(), 2);
    assert!(!requests[0].prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
    let change = done.change.as_ref().unwrap();
    assert!(change.tasks[0].commit.is_some());
    assert_eq!(change.tasks[0].last_failure, None);
    let result = done.result.as_ref().unwrap();
    assert_eq!(result.checks.len(), 1);
    assert!(result.checks[0].passed);
    assert!(!result.checks[0].failed_before);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "export fixed\n"
    );
    assert_eq!(commit_subjects(&work, &base).len(), 2);
}

#[tokio::test]
async fn dos_fallos_piden_ayuda_sin_commit_y_retry_parte_de_limpio() {
    let fixture = Fixture::with_config();
    let allow = fixture.tmp_path().join("permitir");
    let allow_text = allow.display().to_string();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "tests".to_owned(),
        command: format!(
            "if [ -f '{allow_text}' ]; then exit 0; fi; grep -q export src/app.js || {{ echo ROTO-SIEMPRE; exit 1; }}"
        ),
    }];
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Corregir", "Corrige.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, project).await;
    let id = run.id.clone();
    let base = run.base_commit.clone().unwrap();
    approve(&fixture.engine, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "malo1\n")]));
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "malo1\n"
            );
            assert!(req.prompt.contains("ROTO-SIEMPRE"), "{}", req.prompt);
            write_file(&req.cwd, "src/app.js", "malo2\n");
        }),
    );

    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.clone().unwrap();
    assert_eq!(
        help.resume_phase,
        Phase::Implementing {
            task: 0,
            attempt: 2
        }
    );
    assert!(help.detail.contains("ROTO-SIEMPRE"), "{help:?}");
    let change = failed.change.as_ref().unwrap();
    assert!(change.tasks[0].commit.is_none());
    assert!(change.tasks[0]
        .last_failure
        .as_deref()
        .is_some_and(|text| text.contains("ROTO-SIEMPRE")));
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        git_ok(&work, &["rev-parse", "HEAD"]).trim(),
        failed.head.clone().unwrap()
    );
    assert_eq!(
        commit_subjects(&work, &base),
        vec!["docs(openspec): Cambio".to_owned()]
    );

    write_file(fixture.tmp_path(), "permitir", "ok\n");
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "export const total = 10;\n"
            );
            assert!(
                !req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"),
                "{}",
                req.prompt
            );
            write_file(&req.cwd, "src/app.js", "bueno\n");
        }),
    );
    fixture.push_happy_diff();

    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert_eq!(
        retried.phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    assert!(retried.help.is_none());
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "bueno\n"
    );
    assert_eq!(fixture.runner.requests_for("implementer").len(), 3);
    assert!(done.change.unwrap().tasks[0].commit.is_some());
}

#[tokio::test]
async fn comprobacion_ya_fallaba_no_bloquea_y_queda_senalada() {
    let fixture = Fixture::with_config();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "vieja".to_owned(),
        command: "echo fallo-viejo; exit 1".to_owned(),
    }];
    let run = to_awaiting_result(&fixture, project, "Cambio", "src/app.js", "nuevo\n").await;
    let result = run.result.as_ref().unwrap();
    assert_eq!(result.checks.len(), 1);
    assert!(!result.checks[0].passed);
    assert!(result.checks[0].failed_before);
    assert!(result.checks[0].output_tail.contains("fallo-viejo"));
    assert!(run.change.unwrap().tasks[0].commit.is_some());
}

#[tokio::test]
async fn agente_sin_cambios_cuenta_como_fallo() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture
        .runner
        .push("implementer", FakeStep::Reply(text_reply()));
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(
                req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"),
                "{}",
                req.prompt
            );
            assert!(
                req.prompt.contains("no modificó ningún archivo"),
                "{}",
                req.prompt
            );
            write_file(&req.cwd, "src/app.js", "hecho\n");
        }),
    );
    fixture.push_happy_diff();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
    assert!(done.change.unwrap().tasks[0].commit.is_some());
}

#[tokio::test]
async fn agente_que_solo_toca_openspec_no_cambia_nada_y_resto_se_conserva() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            write_file(
                &req.cwd,
                "openspec/changes/cambio/proposal.md",
                "ALTERADO\n",
            );
        }),
    );
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(
                fs::read_to_string(req.cwd.join("openspec/changes/cambio/proposal.md"))
                    .unwrap()
                    .contains("Hace falta una mejora."),
                "la propuesta debía estar restaurada"
            );
            assert!(req.prompt.contains("no modificó ningún archivo"));
            write_file(
                &req.cwd,
                "openspec/changes/cambio/proposal.md",
                "ALTERADO-2\n",
            );
            write_file(&req.cwd, "openspec/nota-ajena.txt", "fuera\n");
            write_file(&req.cwd, "src/app.js", "bien\n");
        }),
    );
    fixture.push_happy_diff();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let events = fixture.store.events(&id).unwrap();
    let protected_events: Vec<&str> = events
        .iter()
        .filter(|event| event.message.contains("Ruta protegida"))
        .map(|event| event.message.as_str())
        .collect();
    assert!(
        protected_events
            .iter()
            .any(|message| message.contains("openspec/changes/cambio/proposal.md")),
        "{protected_events:?}"
    );
    assert!(
        protected_events
            .iter()
            .any(|message| message.contains("openspec/nota-ajena.txt")),
        "{protected_events:?}"
    );
    assert!(protected_events.len() >= 3, "{protected_events:?}");
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "bien\n"
    );
    assert!(
        fs::read_to_string(work.join("openspec/changes/cambio/proposal.md"))
            .unwrap()
            .contains("Hace falta una mejora.")
    );
    assert!(!work.join("openspec/nota-ajena.txt").exists());
}

#[tokio::test]
async fn archivos_generados_por_comprobaciones_fuera_del_commit() {
    let fixture = Fixture::with_config();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "genera".to_owned(),
        command: "echo temporal > generado-check.txt; echo ok".to_owned(),
    }];
    let run = to_awaiting_result(&fixture, project, "Cambio", "src/app.js", "implementado\n").await;
    let id = run.id.clone();
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(!work.join("generado-check.txt").exists());
    let tree = git_ok(&work, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(!tree.contains("generado-check.txt"), "{tree}");
    assert!(tree.contains("src/app.js"), "{tree}");
    let task_commit = run.change.unwrap().tasks[0].commit.clone().unwrap();
    let files = git_ok(&work, &["show", "--name-only", "--format=", &task_commit]);
    assert!(!files.contains("generado-check.txt"), "{files}");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "implementado\n"
    );
}

#[tokio::test]
async fn aislamiento_del_implementador_y_restauracion_en_exito_error_y_cancelacion() {
    let fixture = Fixture::new(&[("openspec/config.yaml", "schema: spec-driven\n")]);
    let outside_dir = tempdir_in_fixture(&fixture);
    let outside_file = outside_dir.join("secreto-externo.txt");
    write_file(&outside_dir, "secreto-externo.txt", "no debe leerse\n");
    write_file(&fixture.repo, ".env", "SECRETO=no-visible\n");
    std::os::unix::fs::symlink(&outside_file, fixture.repo.join("enlace")).unwrap();
    commit_all(&fixture.repo, "archivos protegidos");

    let check_hidden = |req: &AgentRequest| {
        assert!(!req.cwd.join(".git").exists());
        assert!(!req.cwd.join(".env").exists());
        assert!(fs::symlink_metadata(req.cwd.join("enlace")).is_err());
    };

    // Éxito.
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture.runner.push(
        "implementer",
        action_step(move |req| {
            check_hidden(req);
            write_file(&req.cwd, "src/app.js", "bien\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    let work = workspace.join("work");
    assert!(work.join(".git").exists());
    assert_eq!(
        fs::read_to_string(work.join(".env")).unwrap(),
        "SECRETO=no-visible\n"
    );
    assert_eq!(fs::read_link(work.join("enlace")).unwrap(), outside_file);
    assert!(!workspace.join("shield.json").exists());

    // Error del agente.
    let draft = draft_json(
        "cambio2",
        "Cambio 2",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id2 = run.id.clone();
    approve(&fixture.engine, &id2).await;
    fixture.runner.push(
        "implementer",
        FakeStep::Act {
            action: Arc::new(move |req| check_hidden(req)),
            reply: Err(AgentError::Failed("fallo del agente".to_owned())),
        },
    );
    let failed = advance_ok(&fixture.engine, &id2).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    assert_eq!(
        failed.help.unwrap().resume_phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    let workspace2 = fixture.store.workspace_dir(&id2).unwrap();
    assert!(workspace2.join("work/.git").exists());
    assert_eq!(
        fs::read_to_string(workspace2.join("work/.env")).unwrap(),
        "SECRETO=no-visible\n"
    );
    assert!(fs::symlink_metadata(workspace2.join("work/enlace"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(!workspace2.join("shield.json").exists());

    // Cancelación durante el agente.
    let draft = draft_json(
        "cambio3",
        "Cambio 3",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id3 = run.id.clone();
    approve(&fixture.engine, &id3).await;
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "implementer",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id3.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    started.notified().await;
    let workspace3 = fixture.store.workspace_dir(&id3).unwrap();
    assert!(workspace3.join("shield.json").exists());
    assert!(!workspace3.join("work/.git").exists());
    assert!(!workspace3.join("work/.env").exists());
    assert!(fs::symlink_metadata(workspace3.join("work/enlace")).is_err());
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    assert_eq!(
        fixture.store.load(&id3).unwrap().phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    assert!(workspace3.join("work/.git").exists());
    assert_eq!(
        fs::read_to_string(workspace3.join("work/.env")).unwrap(),
        "SECRETO=no-visible\n"
    );
    assert!(fs::symlink_metadata(workspace3.join("work/enlace"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(!workspace3.join("shield.json").exists());
}

fn tempdir_in_fixture(fixture: &Fixture) -> std::path::PathBuf {
    let path = fixture.tmp_path().join("fuera");
    fs::create_dir_all(&path).unwrap();
    fs::canonicalize(&path).unwrap()
}

#[tokio::test]
async fn cierre_en_intento_1_descarta_ediciones_parciales() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    let base = run.base_commit.clone().unwrap();
    let head_before = run.head.clone().unwrap();
    approve(&fixture.engine, &id).await;
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "implementer",
        FakeStep::Park {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    started.notified().await;
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    write_file(&workspace.join("work"), "src/app.js", "parcial\n");
    assert!(workspace.join("shield.json").exists());
    handle.abort();
    let _ = handle.await;

    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(
        saved.phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    assert_eq!(saved.head.as_deref(), Some(head_before.as_str()));
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "export const total = 10;\n"
            );
            assert!(!req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "final\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let work = workspace.join("work");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "final\n"
    );
    assert_eq!(commit_subjects(&work, &base).len(), 2);
    assert!(!workspace.join("shield.json").exists());
    assert!(work.join(".git").exists());
}

#[tokio::test]
async fn cierre_en_intento_2_resetea_y_lleva_ultimo_fallo_en_el_prompt() {
    let fixture = Fixture::with_config();
    let allow = fixture.tmp_path().join("permitir2");
    let allow_text = allow.display().to_string();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "tests".to_owned(),
        command: format!(
            "if [ -f '{allow_text}' ]; then exit 0; fi; grep -q export src/app.js || {{ echo FALLO-INTENTO-UNO; exit 1; }}"
        ),
    }];
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, project).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "parcial1\n")]));
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "implementer",
        FakeStep::Park {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    started.notified().await;
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    let saved_while_running = fixture.store.load(&id).unwrap();
    assert_eq!(
        saved_while_running.phase,
        Phase::Implementing {
            task: 0,
            attempt: 2
        }
    );
    assert!(saved_while_running.change.as_ref().unwrap().tasks[0]
        .last_failure
        .as_deref()
        .is_some_and(|text| text.contains("FALLO-INTENTO-UNO")));
    write_file(&workspace.join("work"), "src/app.js", "parcial2\n");
    handle.abort();
    let _ = handle.await;

    write_file(fixture.tmp_path(), "permitir2", "ok\n");
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "export const total = 10;\n"
            );
            assert!(req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            assert!(req.prompt.contains("FALLO-INTENTO-UNO"));
            write_file(&req.cwd, "src/app.js", "bueno\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 3);
    let work = workspace.join("work");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "bueno\n"
    );
    assert!(!workspace.join("shield.json").exists());
}

#[tokio::test]
async fn cierre_en_segunda_tarea_conserva_el_primer_commit() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![
            task_json("Primera", "Haz lo primero.", &["src/app.js"]),
            task_json("Segunda", "Haz lo segundo.", &["src/otra.js"]),
        ],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    let base = run.base_commit.clone().unwrap();
    approve(&fixture.engine, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "uno\n")]));
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "implementer",
        FakeStep::Park {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    started.notified().await;
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(
        saved.phase,
        Phase::Implementing {
            task: 1,
            attempt: 1
        }
    );
    assert!(saved.change.as_ref().unwrap().tasks[0].commit.is_some());
    write_file(&workspace.join("work"), "src/otra.js", "parcial\n");
    handle.abort();
    let _ = handle.await;

    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "uno\n"
            );
            assert!(fs::symlink_metadata(req.cwd.join("src/otra.js")).is_err());
            assert!(req.prompt.contains("TAREA 2 DE 2: Segunda"));
            write_file(&req.cwd, "src/otra.js", "dos\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let work = workspace.join("work");
    assert_eq!(
        commit_subjects(&work, &base),
        vec![
            "Segunda".to_owned(),
            "Primera".to_owned(),
            "docs(openspec): Cambio".to_owned()
        ]
    );
    assert_eq!(fixture.runner.requests_for("implementer").len(), 3);
}

#[tokio::test]
async fn cierre_entre_commit_y_guardado_descarta_commit_no_anotado() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Tarea", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    let base = run.base_commit.clone().unwrap();
    approve(&fixture.engine, &id).await;
    let stale = fixture.store.load(&id).unwrap();
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "primera\n")]));
    fixture.push_happy_diff();
    let first = advance_ok(&fixture.engine, &id).await;
    assert_eq!(first.phase, Phase::AwaitingResult);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(commit_subjects(&work, &base).len(), 2);

    fixture.store.save(&stale).unwrap();
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "segunda\n")]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let subjects = commit_subjects(&work, &base);
    assert_eq!(
        subjects,
        vec!["Tarea".to_owned(), "docs(openspec): Cambio".to_owned()]
    );
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "segunda\n"
    );
}

#[tokio::test]
async fn cancelacion_durante_implementador_conserva_fase_y_registros() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    let head_before = run.head.clone().unwrap();
    approve(&fixture.engine, &id).await;
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "implementer",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    started.notified().await;
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(
        saved.phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    assert!(saved.help.is_none());
    assert_eq!(saved.head.as_deref(), Some(head_before.as_str()));
    let record = saved
        .calls
        .iter()
        .find(|record| record.role == Role::Implementer)
        .unwrap();
    assert!(!record.ok);
    assert_eq!(record.usage.cost_usd, None);
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    assert!(workspace.join("work/.git").exists());
    assert!(!workspace.join("shield.json").exists());

    fixture.runner.push(
        "implementer",
        edit_step(vec![("src/app.js", "reanudado\n")]),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
}

#[tokio::test]
async fn cancelacion_durante_comprobaciones_conserva_fase() {
    let fixture = Fixture::with_config();
    let allow = fixture.tmp_path().join("permitir-check");
    let allow_text = allow.display().to_string();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "larga".to_owned(),
        command: format!(
            "if grep -q listo src/app.js; then if [ -f '{allow_text}' ]; then echo ok; else touch empezado-check; sleep 30; fi; else exit 0; fi"
        ),
    }];
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, project).await;
    let id = run.id.clone();
    let head_before = run.head.clone().unwrap();
    approve(&fixture.engine, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "listo\n")]));
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    let marker = fixture
        .store
        .workspace_dir(&id)
        .unwrap()
        .join("work/empezado-check");
    wait_for_path(&marker).await;
    let started = Instant::now();
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(
        saved.phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    assert_eq!(saved.head.as_deref(), Some(head_before.as_str()));
    assert!(saved
        .calls
        .iter()
        .any(|record| record.role == Role::Implementer && record.ok));

    write_file(fixture.tmp_path(), "permitir-check", "ok\n");
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "listo\n")]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
}

#[tokio::test]
async fn revision_del_diff_carpeta_env_y_cita_valida_en_cambios_diff() {
    let fixture = Fixture::with_config();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "ok".to_owned(),
        command: "echo ok".to_owned(),
    }];
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, project).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    fs::create_dir_all(reviews_root.join("1-diff")).unwrap();
    fs::write(reviews_root.join("1-diff/viejo.txt"), "stale").unwrap();

    fixture.runner.push(
        "implementer",
        edit_step(vec![
            ("src/app.js", "export const total = 20;\n"),
            (".env", "TOKEN=secreto\n"),
        ]),
    );
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Hay un bloqueante.",
            vec![finding_json(true, "+export const total = 20;")],
        ),
    );
    fixture.runner.push(
        "implementer",
        edit_step(vec![(
            "src/app.js",
            "export const total = 20;\n// corregido\n",
        )]),
    );
    fixture.push_happy_diff();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(done.diff_reviews.len(), 2);
    assert!(done.diff_reviews[0].findings[0].blocking);
    assert_eq!(done.diff_reviews[0].round, 1);
    assert_eq!(done.diff_reviews[1].round, 2);
    assert!(done.diff_fixed);
    let change = done.change.as_ref().unwrap();
    assert_eq!(change.tasks.len(), 2);
    assert_eq!(change.tasks[1].title, "Corregir la revisión");
    assert!(change.tasks[1]
        .instructions
        .contains("+export const total = 20;"));
    assert!(change.tasks[1].instructions.contains("Problema detectado"));
    assert!(change.tasks[1].instructions.contains("Arreglo mínimo"));
    assert_eq!(
        change.tasks[1].files,
        vec![".env".to_owned(), "src/app.js".to_owned()]
    );

    let folder = reviews_root.join("1-diff");
    let files = list_files(&folder);
    assert!(files.contains(&"proposal.md".to_owned()), "{files:?}");
    assert!(files.contains(&"tasks.md".to_owned()), "{files:?}");
    assert!(files.contains(&"cambios.diff".to_owned()), "{files:?}");
    assert!(files.contains(&"codigo/src/app.js".to_owned()), "{files:?}");
    assert!(files.iter().all(|path| !path.contains(".env")), "{files:?}");
    assert!(!folder.join("viejo.txt").exists());
    let patch = fs::read_to_string(folder.join("cambios.diff")).unwrap();
    assert!(!patch.contains("TOKEN=secreto"), "{patch}");
    assert!(!patch.contains("diff --git a/.env"), "{patch}");
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("Archivo de entorno excluido de la revisión: .env"),
        "{events}"
    );
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    let tasks = fs::read_to_string(work.join("openspec/changes/cambio/tasks.md")).unwrap();
    assert!(tasks.contains("- [x] 1.2 Corregir la revisión"), "{tasks}");
    let result = done.result.unwrap();
    assert_eq!(result.checks.len(), 1);
    assert!(result.checks[0].passed);
}

#[tokio::test]
async fn revision_del_diff_sin_bloqueantes_y_cita_falsa() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "nuevo\n")]));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Parece bien.",
            vec![finding_json(true, "esto no existe en ningun archivo")],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(!done.diff_fixed);
    assert_eq!(done.diff_reviews.len(), 1);
    assert!(!done.diff_reviews[0].findings[0].blocking);
    assert_eq!(done.change.as_ref().unwrap().tasks.len(), 1);
}

#[tokio::test]
async fn segunda_ronda_bloqueante_no_crea_otra_correccion() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step(vec![("src/app.js", "total = 20\n")]),
    );
    fixture.runner.reply_json(
        "diff",
        review_json("Bloqueante.", vec![finding_json(true, "total = 20")]),
    );
    fixture.runner.push(
        "implementer",
        edit_step(vec![("src/app.js", "total = 30\n")]),
    );
    fixture.runner.reply_json(
        "diff",
        review_json("Sigue bloqueante.", vec![finding_json(true, "total = 30")]),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(done.diff_fixed);
    assert_eq!(done.change.as_ref().unwrap().tasks.len(), 2);
    assert_eq!(done.diff_reviews.len(), 2);
    assert!(done
        .diff_reviews
        .iter()
        .all(|review| review.findings[0].blocking));
}

#[tokio::test]
async fn revisor_del_diff_reintenta_invalid_reply_una_vez() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "x\n")]));
    fixture
        .runner
        .reply_error("diff", AgentError::InvalidReply("rara".to_owned()));
    fixture
        .runner
        .reply_json("diff", review_json("Bien.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("diff").len(), 2);
    let reviewers: Vec<_> = done
        .calls
        .iter()
        .filter(|record| record.role == Role::Reviewer)
        .collect();
    assert_eq!(reviewers.len(), 4);
    let failed_reviewers: Vec<_> = reviewers.iter().filter(|record| !record.ok).collect();
    assert_eq!(failed_reviewers.len(), 1);
    assert_eq!(failed_reviewers[0].usage.cost_usd, None);
    assert_eq!(reviewers.iter().filter(|record| record.ok).count(), 3);

    let fixture2 = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run2 = to_awaiting_spec(&fixture2, draft, fixture2.project()).await;
    let id2 = run2.id.clone();
    approve(&fixture2.engine, &id2).await;
    fixture2
        .runner
        .push("implementer", edit_step(vec![("src/app.js", "x\n")]));
    fixture2
        .runner
        .reply_error("diff", AgentError::InvalidReply("uno".to_owned()));
    fixture2
        .runner
        .reply_error("diff", AgentError::InvalidReply("dos".to_owned()));
    let failed = advance_ok(&fixture2.engine, &id2).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.unwrap();
    assert_eq!(help.resume_phase, Phase::ReviewingDiff);
    assert!(help.detail.contains("dos"), "{help:?}");
}

#[tokio::test]
async fn tests_modificados_se_enumeran_en_el_resultado() {
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        ("tests/otro.test.js", "// otro\n"),
    ]);
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["tests/app.test.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            write_file(&req.cwd, "tests/app.test.js", "// modificado\n");
            fs::remove_file(req.cwd.join("tests/otro.test.js")).unwrap();
            write_file(&req.cwd, "src/app.js", "codigo\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let result = done.result.unwrap();
    assert_eq!(
        result.modified_tests,
        vec![
            "tests/app.test.js".to_owned(),
            "tests/otro.test.js".to_owned()
        ]
    );
}

#[tokio::test]
async fn ajuste_de_codigo_anade_tarea_y_la_implementa() {
    let fixture = Fixture::with_config();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "ok".to_owned(),
        command: "echo ok".to_owned(),
    }];
    let run = to_awaiting_result(&fixture, project, "Inicial", "src/app.js", "primera\n").await;
    let id = run.id.clone();
    let base = run.base_commit.clone().unwrap();
    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    let decided = fixture
        .engine
        .decide(
            &id,
            Decision::RequestChanges {
                tree,
                comment: "Cambia el nombre a total".to_owned(),
                scope: Scope::Code,
                skip_review: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        decided.phase,
        Phase::Implementing {
            task: 1,
            attempt: 1
        }
    );
    assert!(!decided.diff_fixed);
    let change = decided.change.as_ref().unwrap();
    assert_eq!(change.tasks.len(), 2);
    assert_eq!(change.tasks[1].title, "Ajuste pedido");
    assert_eq!(change.tasks[1].instructions, "Cambia el nombre a total");
    assert_eq!(change.tasks[1].files, vec!["src/app.js".to_owned()]);
    assert!(change.tasks[0].commit.is_some());

    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(req.prompt.contains("TAREA 2 DE 2: Ajuste pedido"));
            assert!(req.prompt.contains("Cambia el nombre a total"));
            write_file(&req.cwd, "src/app.js", "revisada\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    let subjects = commit_subjects(&work, &base);
    assert_eq!(
        subjects,
        vec![
            "Ajuste pedido".to_owned(),
            "Inicial".to_owned(),
            "docs(openspec): Cambio".to_owned()
        ]
    );
    let tasks = fs::read_to_string(work.join("openspec/changes/cambio/tasks.md")).unwrap();
    assert!(tasks.contains("- [x] 1.2 Ajuste pedido"), "{tasks}");
    assert_eq!(done.result.unwrap().checks.len(), 1);
}

#[tokio::test]
async fn cambio_de_lo_especificado_conserva_codigo_y_termina_entregado() {
    let fixture = Fixture::with_config();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "ok".to_owned(),
        command: "echo ok".to_owned(),
    }];
    let before = snapshot_repo(&fixture.repo);
    let draft1 = draft_json_with_proposal(
        "cambio",
        "Original",
        "## Why\n\nOriginal.\n",
        vec![task_json("Código inicial", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft1, project).await;
    let id = run.id.clone();
    let base = run.base_commit.clone().unwrap();
    let tree1 = fixture.engine.approval_tree(&id).await.unwrap();
    fixture
        .engine
        .decide(
            &id,
            Decision::Approve {
                tree: tree1.clone(),
            },
        )
        .await
        .unwrap();
    fixture.runner.push(
        "implementer",
        edit_step(vec![("src/app.js", "total = 20\n")]),
    );
    fixture.push_happy_diff();
    let result1 = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        result1.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        result1.help
    );
    let head_after_code = result1.head.clone().unwrap();

    let tree_result = fixture.engine.approval_tree(&id).await.unwrap();
    let decided = fixture
        .engine
        .decide(
            &id,
            Decision::RequestChanges {
                tree: tree_result,
                comment: "Añade envío gratis".to_owned(),
                scope: Scope::Spec,
                skip_review: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(decided.phase, Phase::Drafting);
    assert!(!decided.redrafted);
    assert!(!decided.diff_fixed);
    assert_eq!(decided.head.as_deref(), Some(head_after_code.as_str()));
    let feedback = decided.spec_feedback.clone().unwrap();
    assert_eq!(feedback.comment, "Añade envío gratis");
    assert!(feedback.after_code);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "total = 20\n"
    );

    let draft2 = draft_json_with_proposal(
        "ignorado",
        "Nueva",
        "## Why\n\nCon envío.\n",
        vec![task_json("Añadir envío", "Añade envío.", &["src/app.js"])],
    );
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(|req| {
                assert!(req.prompt.contains("EL USUARIO PIDE ESTOS CAMBIOS"));
                assert!(req.prompt.contains("Añade envío gratis"));
                assert!(req
                    .prompt
                    .contains("El código de las tareas anteriores ya está hecho en esta copia. Las tareas deben cubrir solo lo que falta."));
                assert_eq!(
                    fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                    "total = 20\n"
                );
            }),
            reply: Ok(agent_reply_json(draft2)),
        },
    );
    fixture.push_happy_reviews();
    let waiting2 = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting2.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        waiting2.help
    );
    assert_eq!(waiting2.change.as_ref().unwrap().id, "cambio");
    assert_eq!(waiting2.change.as_ref().unwrap().title, "Nueva");
    let tree2 = fixture.engine.approval_tree(&id).await.unwrap();
    assert!(matches!(
        fixture
            .engine
            .decide(&id, Decision::Approve { tree: tree1 })
            .await,
        Err(CoreError::StaleApproval)
    ));
    assert_eq!(fixture.store.load(&id).unwrap().phase, Phase::AwaitingSpec);
    fixture
        .engine
        .decide(&id, Decision::Approve { tree: tree2 })
        .await
        .unwrap();
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(req.prompt.contains("TAREA 1 DE 1: Añadir envío"));
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "total = 20\n"
            );
            write_file(&req.cwd, "src/app.js", "total = 20\nenvio = 0\n");
        }),
    );
    fixture.push_happy_diff();
    let result2 = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        result2.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        result2.help
    );
    assert_eq!(result2.diff_reviews.len(), 2);
    let subjects = commit_subjects(&work, &base);
    assert_eq!(
        subjects,
        vec![
            "Añadir envío".to_owned(),
            "docs(openspec): Nueva".to_owned(),
            "Código inicial".to_owned(),
            "docs(openspec): Original".to_owned()
        ]
    );
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "total = 20\nenvio = 0\n"
    );
    let tree3 = fixture.engine.approval_tree(&id).await.unwrap();
    fixture
        .engine
        .decide(&id, Decision::Approve { tree: tree3 })
        .await
        .unwrap();
    let delivered = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        delivered.phase,
        Phase::Delivered,
        "help: {:?}",
        delivered.help
    );
    assert!(delivered.archived);
    let branch = format!("harness/{id}");
    let branch_tree = git_ok(&fixture.repo, &["ls-tree", "-r", "--name-only", &branch]);
    assert!(
        branch_tree.contains("openspec/changes/archive/"),
        "{branch_tree}"
    );
    assert!(!branch_tree
        .lines()
        .any(|line| line == "openspec/changes/cambio/proposal.md"));
    let after = snapshot_repo(&fixture.repo);
    assert_eq!(after.head, before.head);
    assert_eq!(after.branch, before.branch);
    assert_eq!(after.config, before.config);
    assert_eq!(after.status, before.status);
    assert_eq!(after.files, before.files);
}

#[tokio::test]
async fn huella_antigua_en_awaiting_result_se_rechaza() {
    let fixture = Fixture::with_config();
    let run = to_awaiting_result(&fixture, fixture.project(), "Uno", "src/app.js", "nuevo\n").await;
    let id = run.id.clone();
    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    let ws = harness_workspace::Workspace::open(fixture.store.workspace_dir(&id).unwrap());
    fs::write(ws.work().join("extra.txt"), "cambia huella\n").unwrap();
    ws.commit("extra").await.unwrap();
    assert!(matches!(
        fixture
            .engine
            .decide(&id, Decision::Approve { tree: tree.clone() })
            .await,
        Err(CoreError::StaleApproval)
    ));
    assert_eq!(
        fixture.store.load(&id).unwrap().phase,
        Phase::AwaitingResult
    );
    let new_tree = fixture.engine.approval_tree(&id).await.unwrap();
    assert_ne!(new_tree, tree);
    let approved = fixture
        .engine
        .decide(&id, Decision::Approve { tree: new_tree })
        .await
        .unwrap();
    assert_eq!(approved.phase, Phase::Delivering);
}

#[tokio::test]
async fn entrega_aprobada_crea_rama_y_origen_intacto() {
    let fixture = Fixture::with_config();
    let before = snapshot_repo(&fixture.repo);
    let run = to_awaiting_result(
        &fixture,
        fixture.project(),
        "Uno",
        "src/app.js",
        "entregado\n",
    )
    .await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    let delivered = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        delivered.phase,
        Phase::Delivered,
        "help: {:?}",
        delivered.help
    );
    assert!(delivered.archived);
    assert_eq!(fixture.archive_calls(), 1);

    let branch = format!("harness/{id}");
    let branch_head = git_ok(&fixture.repo, &["rev-parse", &branch])
        .trim()
        .to_owned();
    assert_eq!(Some(branch_head), delivered.head.clone());
    let after = snapshot_repo(&fixture.repo);
    assert_eq!(after.head, before.head);
    assert_eq!(after.branch, before.branch);
    assert_eq!(after.config, before.config);
    assert_eq!(after.index, before.index);
    assert_eq!(after.status, before.status);
    assert_eq!(after.files, before.files);
    let original_refs: Vec<&str> = before.refs.lines().collect();
    for reference in original_refs {
        assert!(after.refs.contains(reference), "falta {reference}");
    }
    let branch_tree = git_ok(&fixture.repo, &["ls-tree", "-r", "--name-only", &branch]);
    assert!(
        branch_tree.contains("openspec/changes/archive/"),
        "{branch_tree}"
    );
    assert!(!branch_tree
        .lines()
        .any(|line| line.starts_with("openspec/changes/cambio/")));
    assert_eq!(
        git_ok(&fixture.repo, &["show", &format!("{branch}:src/app.js")]),
        "entregado\n"
    );
}

#[tokio::test]
async fn rama_ocupada_se_libera_y_se_reintenta_sin_archivar_dos_veces() {
    let fixture = Fixture::with_config();
    let before = snapshot_repo(&fixture.repo);
    let run = to_awaiting_result(&fixture, fixture.project(), "Uno", "src/app.js", "nuevo\n").await;
    let id = run.id.clone();
    let branch = format!("harness/{id}");
    git_ok(&fixture.repo, &["branch", &branch, &before.head]);

    approve(&fixture.engine, &id).await;
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.clone().unwrap();
    assert_eq!(help.resume_phase, Phase::Delivering);
    assert!(help.detail.contains(&branch), "{help:?}");
    assert!(failed.archived);
    assert!(failed.head.is_some());
    assert_eq!(fixture.archive_calls(), 1);
    assert_eq!(
        git_ok(&fixture.repo, &["rev-parse", &branch]).trim(),
        before.head
    );
    let saved = fixture.store.load(&id).unwrap();
    assert!(saved.archived);
    assert_eq!(saved.head, failed.head);

    git_ok(&fixture.repo, &["branch", "-D", &branch]);
    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert_eq!(retried.phase, Phase::Delivering);
    assert!(retried.help.is_none());
    let delivered = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        delivered.phase,
        Phase::Delivered,
        "help: {:?}",
        delivered.help
    );
    assert_eq!(fixture.archive_calls(), 1);
    assert_eq!(
        git_ok(&fixture.repo, &["rev-parse", &branch]).trim(),
        delivered.head.clone().unwrap()
    );
    let subjects = git_ok(
        &fixture.repo,
        &["log", "--format=%s", &format!("{}..{branch}", before.head)],
    );
    assert_eq!(
        subjects.matches("chore(openspec): archivar cambio").count(),
        1,
        "{subjects}"
    );
}

#[tokio::test]
async fn cierre_tras_archivar_y_antes_de_entregar_no_rearchiva() {
    let fixture = Fixture::with_config();
    let run = to_awaiting_result(&fixture, fixture.project(), "Uno", "src/app.js", "nuevo\n").await;
    let id = run.id.clone();
    let task_head = run.head.clone().unwrap();
    approve(&fixture.engine, &id).await;
    let moved = fixture.repo.with_file_name("repo-movido");
    fs::rename(&fixture.repo, &moved).unwrap();
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.unwrap();
    assert_eq!(help.resume_phase, Phase::Delivering);
    assert!(failed.archived);
    assert_ne!(failed.head.as_deref(), Some(task_head.as_str()));
    assert_eq!(fixture.archive_calls(), 1);
    fs::rename(&moved, &fixture.repo).unwrap();

    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::NeedsHelp);
    assert!(saved.archived);
    assert_eq!(saved.head, failed.head);

    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert_eq!(retried.phase, Phase::Delivering);
    let delivered = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        delivered.phase,
        Phase::Delivered,
        "help: {:?}",
        delivered.help
    );
    assert_eq!(fixture.archive_calls(), 1);
    let branch = format!("harness/{id}");
    assert_eq!(
        git_ok(&fixture.repo, &["rev-parse", &branch]).trim(),
        delivered.head.clone().unwrap()
    );
}

/// El registro de eventos deja de poder escribirse justo tras archivar: el motor
/// termina de golpe, sin pasar por el guardado de fin de fase.
#[tokio::test]
async fn corte_brusco_tras_archivar_ya_tiene_guardado_el_commit() {
    let fixture = Fixture::with_config();
    let run = to_awaiting_result(&fixture, fixture.project(), "Uno", "src/app.js", "nuevo\n").await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture.set_control("archive.cut", "");
    let cut = fixture
        .engine
        .advance(&id, &CancellationToken::new(), &|_| {})
        .await;
    assert!(matches!(cut, Err(CoreError::Io(_))), "{cut:?}");

    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::Delivering);
    assert!(saved.archived);
    assert_ne!(saved.head, run.head);

    let run_dir = fixture.store.run_dir(&id).unwrap();
    fs::remove_dir(run_dir.join("events.jsonl")).unwrap();
    fs::rename(
        run_dir.join("events.guardado"),
        run_dir.join("events.jsonl"),
    )
    .unwrap();
    let delivered = advance_ok(&fixture.engine, &id).await;
    assert_eq!(delivered.phase, Phase::Delivered);
    assert_eq!(delivered.head, saved.head);
    assert_eq!(fixture.archive_calls(), 1);
}

#[tokio::test]
async fn coste_desconocido_queda_como_none() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft, fixture.project()).await;
    let id = run.id.clone();
    approve(&fixture.engine, &id).await;
    fixture.runner.push(
        "implementer",
        FakeStep::Act {
            action: Arc::new(|req| write_file(&req.cwd, "src/app.js", "nuevo\n")),
            reply: Ok(AgentReply {
                text: "hecho".to_owned(),
                json: None,
                usage: Usage {
                    cost_usd: None,
                    input_tokens: Some(15),
                    output_tokens: None,
                    model: None,
                },
                duration_ms: 5,
            }),
        },
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let record = done
        .calls
        .iter()
        .find(|record| record.role == Role::Implementer)
        .unwrap();
    assert!(record.ok);
    assert_eq!(record.usage.cost_usd, None);
    assert_eq!(record.usage.input_tokens, Some(15));
    assert_eq!(record.usage.output_tokens, None);
}
