mod common;
use common::*;

use std::path::Path;
use std::sync::Arc;

use harness_agents::{AgentError, AgentReply, Usage};
use harness_core::{
    Check, CoreError, Decision, Depth, Models, NewRun, Phase, ProjectConfig, Run, RunKind, Scope,
};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

fn quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

fn reply() -> Result<AgentReply, AgentError> {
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

fn edit_step(rel: &'static str, content: &'static str) -> FakeStep {
    FakeStep::Act {
        action: Arc::new(move |req| write_file(&req.cwd, rel, content)),
        reply: reply(),
    }
}

fn action_step<F>(action: F) -> FakeStep
where
    F: Fn(&harness_agents::AgentRequest) + Send + Sync + 'static,
{
    FakeStep::Act {
        action: Arc::new(action),
        reply: reply(),
    }
}

fn check_json(name: &str, command: &str, fix: Option<&str>) -> Value {
    json!({"name": name, "command": command, "fix": fix})
}

fn project_draft(setup: Vec<&str>, checks: Vec<Value>) -> Value {
    let mut draft = draft_json(
        "proyecto",
        "Primera versión",
        vec![task_json(
            "Esqueleto",
            "Crea el esqueleto.",
            &["src/app.js"],
        )],
    );
    draft["commands"] = json!({"setup": setup, "checks": checks});
    draft
}

fn start_project(fixture: &Fixture, project: ProjectConfig, depth: Depth) -> Run {
    fixture
        .engine
        .start(NewRun {
            request: "Quiero una calculadora".to_owned(),
            project,
            models: Models::default(),
            kind: RunKind::Project,
            depth,
            skills: Vec::new(),
            agents: Vec::new(),
            corrects: None,
        })
        .unwrap()
}

async fn approve(fixture: &Fixture, id: &str) {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(id, Decision::Approve { tree })
        .await
        .unwrap();
}

fn scope_json() -> Value {
    json!({
        "goal": "Una calculadora sencilla",
        "included": ["Sumar y restar"],
        "excluded": ["Funciones científicas"],
        "alternatives": [
            {"name": "Web", "description": "HTML y JavaScript", "tradeoffs": "Simple"}
        ],
        "recommended": 0,
        "questions": []
    })
}

#[tokio::test]
async fn proyecto_completo_hasta_entregado_con_preparacion_en_el_commit() {
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        (".gitignore", "node_modules/\n"),
    ]);
    let project = fixture.project();
    let draft = project_draft(
        vec![
            "echo 'dependencias' > versiones.lock",
            "mkdir -p node_modules && echo 'generado' > node_modules/paquete.txt",
        ],
        vec![check_json(
            "tests",
            "grep -q LISTO src/app.js && test -f versiones.lock",
            None,
        )],
    );
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();
    let run = start_project(&fixture, project, Depth::Quick);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(
        done.project.setup,
        vec![
            "echo 'dependencias' > versiones.lock".to_owned(),
            "mkdir -p node_modules && echo 'generado' > node_modules/paquete.txt".to_owned(),
        ]
    );
    assert_eq!(done.project.checks[0].name, "tests");
    assert_eq!(done.project.checks[0].fix, None);
    let drafter = fixture.runner.requests_for("drafter").remove(0);
    assert!(
        drafter
            .prompt
            .contains("HERRAMIENTAS INSTALADAS EN SU EQUIPO"),
        "{}",
        drafter.prompt
    );
    assert!(
        drafter.prompt.contains("Quiero una calculadora"),
        "{}",
        drafter.prompt
    );

    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(!work.join("versiones.lock").exists());
    assert!(!work.join("node_modules").exists());

    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", "LISTO\n"));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let commit = done.change.as_ref().unwrap().tasks[0]
        .commit
        .clone()
        .unwrap();
    let files = git_ok(&work, &["show", "--name-only", "--format=", &commit]);
    assert!(files.contains("versiones.lock"), "{files}");
    assert!(files.contains("src/app.js"), "{files}");
    assert!(!files.contains("node_modules"), "{files}");
    assert!(done
        .result
        .as_ref()
        .unwrap()
        .checks
        .iter()
        .all(|result| result.passed));

    approve(&fixture, &id).await;
    let delivered = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        delivered.phase,
        Phase::Delivered,
        "help: {:?}",
        delivered.help
    );
}

#[tokio::test]
async fn no_se_ejecuta_ningun_comando_propuesto_antes_de_aprobar() {
    let fixture = Fixture::with_config();
    let setup_marker = fixture.tmp_path().join("marca-preparacion");
    let check_marker = fixture.tmp_path().join("marca-comprobacion");
    let setup = format!("printf x > {}", quote(&setup_marker));
    let check = format!("printf x > {}; exit 0", quote(&check_marker));
    let draft = project_draft(
        vec![setup.as_str()],
        vec![check_json("tests", &check, None)],
    );
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();
    let run = start_project(&fixture, fixture.project(), Depth::Quick);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(
        !setup_marker.exists(),
        "se ejecutó la preparación antes de aprobar"
    );
    assert!(
        !check_marker.exists(),
        "se ejecutó la comprobación antes de aprobar"
    );

    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", "LISTO\n"));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(setup_marker.exists());
    assert!(check_marker.exists());
}

#[tokio::test]
async fn preparacion_fallida_llega_al_agente_en_el_segundo_intento() {
    let fixture = Fixture::with_config();
    let draft = project_draft(
        vec!["if [ ! -f listo-preparacion ]; then echo SALIDA-PREPARACION-ROTA >&2; exit 1; fi"],
        vec![check_json("tests", "test -f listo-preparacion", None)],
    );
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();
    let run = start_project(&fixture, fixture.project(), Depth::Quick);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", "MALO\n"));
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(
                req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"),
                "{}",
                req.prompt
            );
            assert!(
                req.prompt
                    .contains("La preparación «if [ ! -f listo-preparacion ]"),
                "{}",
                req.prompt
            );
            assert!(req.prompt.contains("falló:"), "{}", req.prompt);
            assert!(
                req.prompt.contains("SALIDA-PREPARACION-ROTA"),
                "{}",
                req.prompt
            );
            write_file(&req.cwd, "listo-preparacion", "x\n");
            write_file(&req.cwd, "src/app.js", "LISTO\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
}

#[tokio::test]
async fn borrador_de_proyecto_sin_commands_se_rechaza_y_se_repite() {
    let fixture = Fixture::with_config();
    let mut invalid = draft_json(
        "proyecto",
        "Primera versión",
        vec![task_json(
            "Esqueleto",
            "Crea el esqueleto.",
            &["src/app.js"],
        )],
    );
    invalid.as_object_mut().unwrap().remove("commands");
    fixture.runner.reply_json("drafter", invalid);
    fixture.runner.reply_json(
        "drafter",
        project_draft(vec![], vec![check_json("tests", "exit 0", None)]),
    );
    fixture.push_happy_reviews();
    let run = start_project(&fixture, fixture.project(), Depth::Quick);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let requests = fixture.runner.requests_for("drafter");
    assert_eq!(requests.len(), 2);
    assert!(requests[1]
        .prompt
        .contains("TU RESPUESTA ANTERIOR NO ES VÁLIDA"));
    assert!(requests[1].prompt.contains("commands"));
}

#[tokio::test]
async fn rehacer_la_propuesta_sustituye_los_comandos() {
    let fixture = Fixture::with_config();
    fixture.runner.reply_json(
        "drafter",
        project_draft(
            vec!["echo uno > viejo.txt"],
            vec![check_json("tests", "exit 0", None)],
        ),
    );
    fixture.push_happy_reviews();
    let run = start_project(&fixture, fixture.project(), Depth::Quick);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(done.project.setup, vec!["echo uno > viejo.txt".to_owned()]);
    assert_eq!(done.project.checks[0].name, "tests");

    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    fixture
        .engine
        .decide(
            &id,
            Decision::RequestChanges {
                tree,
                comment: "Cambia los comandos".to_owned(),
                scope: Scope::Spec,
                skip_review: true,
            },
        )
        .await
        .unwrap();
    fixture.runner.reply_json(
        "drafter",
        project_draft(
            vec!["echo dos > nuevo.txt"],
            vec![check_json("lint", "echo revisar", Some("echo arreglo"))],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(done.project.setup, vec!["echo dos > nuevo.txt".to_owned()]);
    assert_eq!(done.project.checks.len(), 1);
    assert_eq!(done.project.checks[0].name, "lint");
    assert_eq!(done.project.checks[0].command, "echo revisar");
    assert_eq!(done.project.checks[0].fix.as_deref(), Some("echo arreglo"));
    let requests = fixture.runner.requests_for("drafter");
    assert!(requests[1].prompt.contains("EL USUARIO PIDE ESTOS CAMBIOS"));
    assert!(requests[1].prompt.contains("Cambia los comandos"));
}

#[tokio::test]
async fn reintentar_en_implementing_no_cambia_los_comandos() {
    let fixture = Fixture::with_config();
    fixture.runner.reply_json(
        "drafter",
        project_draft(
            vec!["echo original"],
            vec![check_json("tests", "test -f listo.txt", None)],
        ),
    );
    fixture.push_happy_reviews();
    let run = start_project(&fixture, fixture.project(), Depth::Quick);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", "MALO\n"));
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", "MALO\n"));
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    assert_eq!(
        failed.help.as_ref().unwrap().resume_phase,
        Phase::Implementing {
            task: 0,
            attempt: 2
        }
    );
    let original = failed.project.clone();

    let mut changed = original.clone();
    changed.setup = vec!["echo cambiado".to_owned()];
    changed.checks = vec![Check {
        name: "otra".to_owned(),
        command: "exit 0".to_owned(),
        fix: Some("echo arreglo".to_owned()),
    }];
    let retried = fixture
        .engine
        .retry(&id, None, Some(changed), None)
        .await
        .unwrap();
    assert_eq!(retried.project, original);
    assert_eq!(fixture.store.load(&id).unwrap().project, original);
}

#[tokio::test]
async fn preparacion_de_proyecto_no_ejecuta_setup_ni_comprobaciones_ni_avisa() {
    let fixture = Fixture::with_config();
    let setup_marker = fixture.tmp_path().join("marca-setup-inicial");
    let check_marker = fixture.tmp_path().join("marca-check-inicial");
    let mut project = fixture.project();
    project.setup = vec![format!("printf x > {}", quote(&setup_marker))];
    project.checks = vec![Check {
        name: "rota".to_owned(),
        command: format!("printf x > {}; exit 1", quote(&check_marker)),
        fix: None,
    }];
    fixture.runner.reply_json(
        "drafter",
        project_draft(vec![], vec![check_json("tests", "exit 0", None)]),
    );
    fixture.push_happy_reviews();
    let run = start_project(&fixture, project, Depth::Quick);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(!setup_marker.exists());
    assert!(!check_marker.exists());
    assert!(done.baseline.is_empty());
    assert!(!done.baseline_pending);
    let events = events_text(&fixture.store, &id);
    assert!(
        !events.contains("El proyecto no define comprobaciones"),
        "{events}"
    );
    assert!(
        !events.contains("Comprobaciones que ya fallaban"),
        "{events}"
    );
}

#[tokio::test]
async fn proyecto_usa_el_alcance_de_proyecto_y_respeta_la_profundidad() {
    let fixture = Fixture::with_config();
    fixture.runner.reply_json("scope", scope_json());
    let run = start_project(&fixture, fixture.project(), Depth::Full);
    assert_eq!(run.depth, Depth::Full);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingScope, "help: {:?}", done.help);
    let request = fixture.runner.requests_for("scope").remove(0);
    assert!(request.prompt.contains("Quiero una calculadora"));
    assert!(
        request
            .prompt
            .contains("HERRAMIENTAS INSTALADAS EN SU EQUIPO"),
        "{}",
        request.prompt
    );
    assert!(!request.prompt.contains("RAMA DE PARTIDA"));
}

#[tokio::test]
async fn cancelar_la_preparacion_de_una_tarea_devuelve_cancelado() {
    let fixture = Fixture::with_config();
    let draft = project_draft(
        vec!["touch preparacion-empezada; sleep 30"],
        vec![check_json("tests", "exit 0", None)],
    );
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();
    let run = start_project(&fixture, fixture.project(), Depth::Quick);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", "LISTO\n"));
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let advance_id = id.clone();
    let token = cancel.clone();
    let handle = tokio::spawn(async move { engine.advance(&advance_id, &token, &|_| {}).await });
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    wait_for_path(&work.join("preparacion-empezada")).await;
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    assert_eq!(
        fixture.store.load(&id).unwrap().phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
}
