mod common;
use common::*;

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use harness_agents::{AgentError, AgentReply, ExecCli, ModelChoice, Usage};
use harness_core::{
    Check, CoreError, Decision, Depth, Models, NewRun, Phase, ProjectConfig, Run, RunKind,
};
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const TEST_FILE: &str = "// test nuevo\nassert_falla_el_total();\n";
const FIX_FILE: &str = "export const total = 0; // FIXED\n";
const HAPPY_CHECK: &str = "if [ ! -f tests/bug.test.js ]; then exit 0; fi; if grep -q FIXED src/app.js; then exit 0; fi; echo FALLO-BUG-ESPERADO; exit 1";

fn quote_path(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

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

fn edit_step(rel: &'static str, content: &'static str) -> FakeStep {
    FakeStep::Act {
        action: Arc::new(move |req| write_file(&req.cwd, rel, content)),
        reply: text_reply(),
    }
}

fn action_step<F>(action: F) -> FakeStep
where
    F: Fn(&harness_agents::AgentRequest) + Send + Sync + 'static,
{
    FakeStep::Act {
        action: Arc::new(action),
        reply: text_reply(),
    }
}

fn check(name: &str, command: impl Into<String>, fix: Option<&str>) -> Check {
    Check {
        name: name.to_owned(),
        command: command.into(),
        fix: fix.map(str::to_owned),
    }
}

fn project_with_checks(fixture: &Fixture, checks: Vec<Check>) -> ProjectConfig {
    let mut project = fixture.project();
    project.checks = checks;
    project
}

fn draft_one_task() -> Value {
    draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    )
}

async fn to_awaiting_spec(fixture: &Fixture, project: ProjectConfig, models: Models) -> Run {
    fixture.runner.reply_json("drafter", draft_one_task());
    fixture.push_happy_reviews();
    let run = fixture
        .engine
        .start(NewRun {
            request: "Petición".to_owned(),
            project,
            models,
            kind: RunKind::Change,
            depth: Depth::Quick,
            skills: Vec::new(),
            agents: Vec::new(),
            corrects: None,
        })
        .unwrap();
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    done
}

async fn approve(fixture: &Fixture, id: &str) {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(id, Decision::Approve { tree })
        .await
        .unwrap();
}

fn bug_draft_json() -> Value {
    json!({
        "changeId": "corregir-total",
        "title": "Corregir el total",
        "proposal": "## Why\n\nEl total queda negativo.\n",
        "design": null,
        "skipSpecs": true,
        "specs": [],
        "tasks": [task_json("Corregir el bug", "Arregla src/app.js.", &["src/app.js"])],
        "openQuestions": [],
        "diagnosis": {
            "expected": "El total nunca es negativo",
            "observed": "El total queda negativo",
            "cause": "src/app.js resta sin limite"
        },
        "reproduction": {
            "checks": ["tests"],
            "instructions": "Añade tests/bug.test.js con un test que falla por el total negativo.",
            "files": ["tests/bug.test.js"]
        },
        "noReproductionReason": null
    })
}

async fn stop_task_with_check(
    fixture: &Fixture,
    check_command: impl Into<String>,
    first: &'static str,
    second: &'static str,
) -> String {
    let project = project_with_checks(fixture, vec![check("tests", check_command, None)]);
    let run = to_awaiting_spec(fixture, project, Models::default()).await;
    let id = run.id.clone();
    approve(fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", first));
    fixture.runner.push(
        "implementer",
        action_step(move |req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                first
            );
            assert!(req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", second);
        }),
    );
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp, "help: {:?}", failed.help);
    assert_eq!(
        failed.help.as_ref().unwrap().resume_phase,
        Phase::Implementing {
            task: 0,
            attempt: 2
        }
    );
    id
}

#[tokio::test]
async fn solo_falla_el_formato_y_la_orden_lo_arregla_entra_en_el_commit_y_no_gasta_otro_intento() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(
        &fixture,
        vec![check(
            "formato",
            "if grep -q '^ ' src/app.js; then echo FORMATO-MAL; exit 1; fi; exit 0",
            Some("sed 's/^ *//' src/app.js > src/app.tmp && mv src/app.tmp src/app.js"),
        )],
    );
    let run = to_awaiting_spec(&fixture, project, Models::default()).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step("src/app.js", "  export const total = 20;\n"),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 1);
    assert_eq!(done.attempts.len(), 1);
    assert!(done.attempts[0].passed);
    assert!(done
        .result
        .as_ref()
        .unwrap()
        .checks
        .iter()
        .all(|result| result.passed));
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "export const total = 20;\n"
    );
    let commit = done.change.as_ref().unwrap().tasks[0]
        .commit
        .clone()
        .unwrap();
    assert_eq!(
        git_ok(&work, &["show", &format!("{commit}:src/app.js")]),
        "export const total = 20;\n"
    );
    assert!(events_text(&fixture.store, &id).contains("Arreglado automáticamente: formato"));
}

#[tokio::test]
async fn si_ya_fallaba_en_el_estado_de_partida_no_ejecuta_su_arreglo() {
    let fixture = Fixture::with_config();
    let marker = fixture.tmp_path().join("arreglo-ejecutado");
    let fix = format!(
        "printf x > {}; printf 'export const total = LISTO;\\n' > src/app.js",
        quote_path(&marker)
    );
    let project = project_with_checks(
        &fixture,
        vec![check("rota", "grep -q LISTO src/app.js", Some(&fix))],
    );
    let run = to_awaiting_spec(&fixture, project, Models::default()).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", "cambio\n"));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(!marker.exists());
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "cambio\n"
    );
    let result = done.result.as_ref().unwrap();
    assert!(result.checks[0].failed_before);
    assert!(!result.checks[0].passed);
    let events = events_text(&fixture.store, &id);
    assert!(
        !events.contains("Arreglado automáticamente: rota"),
        "{events}"
    );
    assert!(!events.contains("No se pudo arreglar «rota»"), "{events}");
}

#[tokio::test]
async fn orden_que_falla_avisa_y_las_comprobaciones_deciden() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(
        &fixture,
        vec![check(
            "formato",
            "grep -q export src/app.js",
            Some("echo fallo-arreglo >&2; exit 3"),
        )],
    );
    let run = to_awaiting_spec(&fixture, project, Models::default()).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step("src/app.js", "export const total = 20;\n"),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("No se pudo arreglar «formato» automáticamente"),
        "{events}"
    );
    assert!(!events.contains("Arreglado automáticamente"), "{events}");
    assert!(done
        .result
        .as_ref()
        .unwrap()
        .checks
        .iter()
        .all(|result| result.passed));
}

#[tokio::test]
async fn orden_que_agota_el_tiempo_avisa_y_las_comprobaciones_deciden() {
    let fixture = Fixture::with_config();
    let mut project = project_with_checks(
        &fixture,
        vec![check(
            "formato",
            "grep -q export src/app.js",
            Some("sleep 30"),
        )],
    );
    project.check_timeout_secs = 1;
    let run = to_awaiting_spec(&fixture, project, Models::default()).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step("src/app.js", "export const total = 20;\n"),
    );
    fixture.push_happy_diff();
    let started = Instant::now();
    let done = advance_ok(&fixture.engine, &id).await;
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("No se pudo arreglar «formato» automáticamente"),
        "{events}"
    );
    assert!(done
        .result
        .as_ref()
        .unwrap()
        .checks
        .iter()
        .all(|result| result.passed));
}

#[tokio::test]
async fn orden_que_toca_openspec_pasa_por_las_mismas_protecciones_que_el_agente() {
    let fixture = Fixture::with_config();
    let fix = "printf 'ALTERADO\\n' > openspec/changes/cambio/proposal.md; \
               printf 'export const total = 20;\\n' > src/app.js; \
               printf 'nota\\n' > openspec/nota-arreglo.txt";
    let project = project_with_checks(
        &fixture,
        vec![check("formato", "grep -q export src/app.js", Some(fix))],
    );
    let run = to_awaiting_spec(&fixture, project, Models::default()).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", "mal\n"));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    let proposal = fs::read_to_string(work.join("openspec/changes/cambio/proposal.md")).unwrap();
    assert!(proposal.contains("Hace falta una mejora."), "{proposal}");
    assert!(!proposal.contains("ALTERADO"), "{proposal}");
    assert!(!work.join("openspec/nota-arreglo.txt").exists());
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "export const total = 20;\n"
    );
    let events = events_text(&fixture.store, &id);
    assert!(events.contains("Ruta protegida"), "{events}");
}

#[tokio::test]
async fn orden_que_toca_el_test_de_la_reproduccion_se_restaura_y_falla_como_el_agente() {
    let fixture = Fixture::with_config();
    let marker = fixture.tmp_path().join("fix-toco-test");
    let fix = format!(
        "if grep -q FIXED src/app.js && [ ! -f {} ]; then \
           printf x > {}; \
           printf '// debilitado\\n' > tests/bug.test.js; \
         fi",
        quote_path(&marker),
        quote_path(&marker)
    );
    let project = project_with_checks(
        &fixture,
        vec![
            check("tests", HAPPY_CHECK, None),
            check("formato", "grep -q export src/app.js", Some(&fix)),
        ],
    );
    fixture.runner.reply_json("drafter", bug_draft_json());
    fixture.push_happy_reviews();
    let run = fixture.start_bug("El total queda negativo", project);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    approve(&fixture, &id).await;

    fixture
        .runner
        .push("implementer", edit_step("tests/bug.test.js", TEST_FILE));
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", FIX_FILE));
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", FIX_FILE));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let implementers = fixture.runner.requests_for("implementer");
    assert_eq!(implementers.len(), 3);
    assert!(
        implementers[2].prompt.contains(
            "El arreglo no puede cambiar el test que reproduce el bug: tests/bug.test.js. Ya se ha restaurado. Si hacen falta más tests, ponlos en otro archivo."
        ),
        "{}",
        implementers[2].prompt
    );
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("tests/bug.test.js")).unwrap(),
        TEST_FILE
    );
    let commit = done.change.as_ref().unwrap().tasks[1]
        .commit
        .clone()
        .unwrap();
    let files = git_ok(&work, &["show", "--name-only", "--format=", &commit]);
    assert!(!files.contains("tests/bug.test.js"), "{files}");
    assert!(files.contains("src/app.js"), "{files}");
}

#[tokio::test]
async fn reintento_usa_el_arreglo_anadido_al_proyecto_y_termina_sin_agente() {
    let fixture = Fixture::with_config();
    let command = "if grep -q '^ ' src/app.js; then echo FORMATO-MAL; exit 1; fi; exit 0";
    let project = project_with_checks(&fixture, vec![check("formato", command, None)]);
    let run = to_awaiting_spec(&fixture, project.clone(), Models::default()).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step("src/app.js", "  export const total = 20;\n"),
    );
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(req.prompt.contains("FORMATO-MAL"), "{}", req.prompt);
            write_file(&req.cwd, "src/app.js", "  export const total = 30;\n");
        }),
    );
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.clone().unwrap();
    assert_eq!(
        failed.change.as_ref().unwrap().tasks[0]
            .last_failure
            .as_deref(),
        Some(help.detail.as_str())
    );

    let fix = "sed 's/^ *//' src/app.js > src/app.tmp && mv src/app.tmp src/app.js";
    let mut updated = project.clone();
    updated.checks[0].fix = Some(fix.to_owned());
    let retried = fixture
        .engine
        .retry(&id, None, Some(updated.clone()), None)
        .await
        .unwrap();
    assert!(retried.retry_edits);
    assert!(fixture.store.load(&id).unwrap().retry_edits);
    assert_eq!(retried.project.checks[0].fix.as_deref(), Some(fix));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "export const total = 30;\n"
    );
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("Arreglado automáticamente: formato"),
        "{events}"
    );
    assert!(
        events.contains("Tarea 1: lo que había ya pasa las comprobaciones"),
        "{events}"
    );
    let last = done.attempts.last().unwrap();
    assert!(last.passed);
    assert_eq!(last.attempt, 1);
    assert!(!last.escalated);
    let commit = done.change.as_ref().unwrap().tasks[0]
        .commit
        .clone()
        .unwrap();
    assert_eq!(
        git_ok(&work, &["show", &format!("{commit}:src/app.js")]),
        "export const total = 30;\n"
    );
}

#[tokio::test]
async fn reintento_con_precheck_fallido_llama_al_agente_en_intento_1_con_el_fallo_nuevo() {
    let fixture = Fixture::with_config();
    let marker = fixture.tmp_path().join("marca-previo");
    let marker_text = quote_path(&marker);
    let command = format!(
        "if grep -q MALO src/app.js; then \
           if [ -f {marker_text} ]; then echo FALLO-PREVIO-NUEVO; else echo FALLO-VIEJO; fi; \
           exit 1; \
         fi; exit 0"
    );
    let id = stop_task_with_check(&fixture, command, "MALO1\n", "MALO2\n").await;
    let failed = fixture.store.load(&id).unwrap();
    assert!(failed.help.as_ref().unwrap().detail.contains("FALLO-VIEJO"));
    write_file(fixture.tmp_path(), "marca-previo", "x");
    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert!(retried.retry_edits);

    let store = fixture.store.clone();
    let saved_id = id.clone();
    fixture.runner.push(
        "implementer",
        action_step(move |req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "MALO2\n"
            );
            assert!(
                req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"),
                "{}",
                req.prompt
            );
            assert!(req.prompt.contains("FALLO-PREVIO-NUEVO"), "{}", req.prompt);
            assert!(req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            assert!(!req.prompt.contains("FALLO-VIEJO\n"), "{}", req.prompt);
            let saved = store.load(&saved_id).unwrap();
            assert!(!saved.retry_edits);
            assert!(saved.change.as_ref().unwrap().tasks[0]
                .last_failure
                .as_deref()
                .is_some_and(|text| text.contains("FALLO-PREVIO-NUEVO")));
            write_file(&req.cwd, "src/app.js", "OK\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 3);
    let last = done.attempts.last().unwrap();
    assert!(last.passed);
    assert_eq!(last.attempt, 1);
}

#[tokio::test]
async fn reintento_por_error_del_agente_descarta_las_ediciones() {
    let fixture = Fixture::with_config();
    let run = to_awaiting_spec(&fixture, fixture.project(), Models::default()).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        FakeStep::Act {
            action: Arc::new(|req| write_file(&req.cwd, "src/app.js", "parcial\n")),
            reply: Err(AgentError::Failed("fallo del agente".to_owned())),
        },
    );
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.clone().unwrap();
    assert!(help.detail.contains("fallo del agente"), "{help:?}");
    assert!(failed.change.as_ref().unwrap().tasks[0]
        .last_failure
        .is_none());
    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert!(!retried.retry_edits);
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "export const total = 10;\n"
            );
            assert!(!req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "BIEN\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
}

#[tokio::test]
async fn reintento_por_limite_de_tokens_no_conserva_ediciones() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, vec![check("ok", "exit 0", None)]);
    let run = to_awaiting_spec(&fixture, project, Models::default()).await;
    let id = run.id.clone();
    let mut lowered = fixture.store.load(&id).unwrap();
    lowered.project.token_limit = Some(1);
    fixture.store.save(&lowered).unwrap();
    approve(&fixture, &id).await;
    let limited = advance_ok(&fixture.engine, &id).await;
    assert_eq!(limited.phase, Phase::NeedsHelp);
    let help = limited.help.clone().unwrap();
    assert!(help.token_limit);
    assert_eq!(
        help.resume_phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );

    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    write_file(&work, "src/app.js", "parcial\n");
    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert!(!retried.retry_edits);
    assert!(!fixture.store.load(&id).unwrap().retry_edits);

    let mut cleared = fixture.store.load(&id).unwrap();
    cleared.project.token_limit = None;
    fixture.store.save(&cleared).unwrap();
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "export const total = 10;\n"
            );
            assert!(!req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "BIEN\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
}

#[tokio::test]
async fn reintento_de_ejecucion_antigua_sin_retry_edits_conserva_con_el_mismo_fallo() {
    let fixture = Fixture::with_config();
    let command = "if grep -q MALO src/app.js; then echo FALLO; exit 1; fi; exit 0";
    let id = stop_task_with_check(&fixture, command, "MALO1\n", "MALO2\n").await;
    let run_json = fixture.store.run_dir(&id).unwrap().join("run.json");
    let text = fs::read_to_string(&run_json).unwrap();
    assert!(!text.contains("retryEdits"), "{text}");
    let saved = fixture.store.load(&id).unwrap();
    let help = saved.help.clone().unwrap();
    assert_eq!(
        saved.change.as_ref().unwrap().tasks[0]
            .last_failure
            .as_deref(),
        Some(help.detail.as_str())
    );

    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert!(retried.retry_edits);
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "MALO2\n"
            );
            assert!(req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            assert!(req.prompt.contains("FALLO"));
            write_file(&req.cwd, "src/app.js", "BIEN\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelar_durante_el_precheck_conserva_retry_edits_y_al_reanudar_se_repite() {
    let fixture = Fixture::with_config();
    let started = fixture.tmp_path().join("precheck-empezado");
    let sleeping = fixture.tmp_path().join("precheck-durmiendo");
    let allow = fixture.tmp_path().join("precheck-permitir");
    let command = format!(
        "if grep -q malo src/app.js; then \
           if [ -f {started} ]; then \
             if [ -f {allow} ]; then exit 0; fi; \
             touch {sleeping}; sleep 30; \
           else echo FALLO-PREVIO; exit 1; fi; \
         else exit 0; fi",
        started = quote_path(&started),
        sleeping = quote_path(&sleeping),
        allow = quote_path(&allow),
    );
    let id = stop_task_with_check(&fixture, command, "malo\n", "malo\n").await;
    write_file(fixture.tmp_path(), "precheck-empezado", "x");
    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert!(retried.retry_edits);

    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let advance_id = id.clone();
    let token = cancel.clone();
    let handle = tokio::spawn(async move { engine.advance(&advance_id, &token, &|_| {}).await });
    wait_for_path(&sleeping).await;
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
    assert!(saved.retry_edits);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);

    write_file(fixture.tmp_path(), "precheck-permitir", "x");
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "malo\n"
    );
    assert!(done.attempts.last().unwrap().passed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelar_durante_el_agente_tras_precheck_fallido_descarta_al_reanudar() {
    let fixture = Fixture::with_config();
    let command = "if grep -q MALO src/app.js; then echo FALLO; exit 1; fi; exit 0";
    let id = stop_task_with_check(&fixture, command, "MALO1\n", "MALO2\n").await;
    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert!(retried.retry_edits);
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "implementer",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let advance_id = id.clone();
    let token = cancel.clone();
    let handle = tokio::spawn(async move { engine.advance(&advance_id, &token, &|_| {}).await });
    started.notified().await;
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(
        saved.phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    assert!(!saved.retry_edits);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    write_file(&work, "src/app.js", "parcial-agente\n");
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    assert!(!fixture.store.load(&id).unwrap().retry_edits);

    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "export const total = 10;\n"
            );
            assert!(!req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "BIEN\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
}

#[tokio::test]
async fn reintento_conserva_numeros_de_intento_y_modelo_de_refuerzo() {
    let fixture = Fixture::with_config();
    let strong = ModelChoice {
        cli: ExecCli::Claude,
        model: "claude-fuerte".to_owned(),
        effort: None,
    };
    let models = Models {
        escalation: Some(strong.clone()),
        ..Models::default()
    };
    let project = project_with_checks(
        &fixture,
        vec![check(
            "tests",
            "if grep -q MALO src/app.js; then echo FALLO; exit 1; fi; exit 0",
            None,
        )],
    );
    let run = to_awaiting_spec(&fixture, project, models).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", "MALO1\n"));
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "MALO2\n");
        }),
    );
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert!(req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "MALO3\n");
        }),
    );
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    fixture.engine.retry(&id, None, None, None).await.unwrap();

    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "MALO3\n"
            );
            assert!(req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "MALO4\n");
        }),
    );
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "MALO4\n"
            );
            assert!(req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "MALO5\n");
        }),
    );
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "MALO5\n"
            );
            assert!(req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "BIEN\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let requests = fixture.runner.requests_for("implementer");
    assert_eq!(requests.len(), 6);
    assert_eq!(requests[2].choice, strong);
    assert_eq!(requests[5].choice, strong);
    assert_eq!(requests[4].choice, Models::default().implementer);
    assert_eq!(done.attempts.len(), 6);
    let last = done.attempts.last().unwrap();
    assert_eq!(last.attempt, 3);
    assert!(last.escalated);
    assert!(last.passed);
    assert_eq!(last.choice, strong);
}

#[tokio::test]
async fn reintento_conserva_archivos_nuevos_sin_seguimiento() {
    let fixture = Fixture::with_config();
    let command = "if grep -q MALO src/app.js; then echo FALLO; exit 1; fi; exit 0";
    let project = project_with_checks(&fixture, vec![check("tests", command, None)]);
    let run = to_awaiting_spec(&fixture, project, Models::default()).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            write_file(&req.cwd, "nuevo-1.txt", "uno\n");
            write_file(&req.cwd, "src/app.js", "MALO1\n");
        }),
    );
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("nuevo-1.txt")).unwrap(),
                "uno\n"
            );
            write_file(&req.cwd, "nuevo-2.txt", "dos\n");
            write_file(&req.cwd, "src/app.js", "MALO2\n");
        }),
    );
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    write_file(&work, "nuevo-3.txt", "tres\n");
    fixture.engine.retry(&id, None, None, None).await.unwrap();
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("nuevo-1.txt")).unwrap(),
                "uno\n"
            );
            assert_eq!(
                fs::read_to_string(req.cwd.join("nuevo-2.txt")).unwrap(),
                "dos\n"
            );
            assert_eq!(
                fs::read_to_string(req.cwd.join("nuevo-3.txt")).unwrap(),
                "tres\n"
            );
            write_file(&req.cwd, "src/app.js", "BIEN\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let commit = done.change.as_ref().unwrap().tasks[0]
        .commit
        .clone()
        .unwrap();
    let files = git_ok(&work, &["show", "--name-only", "--format=", &commit]);
    for path in ["src/app.js", "nuevo-1.txt", "nuevo-2.txt", "nuevo-3.txt"] {
        assert!(files.contains(path), "{path}: {files}");
    }
}

#[tokio::test]
async fn la_tarea_de_reproduccion_tambien_aplica_su_orden_de_arreglo() {
    let fixture = Fixture::with_config();
    let check_command = "if [ ! -f tests/bug.test.js ]; then exit 0; fi; \
                         if grep -q ' $' tests/bug.test.js; then echo FORMATO-ROTO; exit 1; fi; \
                         if grep -q FIXED src/app.js; then exit 0; fi; \
                         echo FALLO-BUG-ESPERADO; exit 1";
    let fix =
        "sed 's/ *$//' tests/bug.test.js > tests/bug.tmp && mv tests/bug.tmp tests/bug.test.js";
    let project = project_with_checks(&fixture, vec![check("tests", check_command, Some(fix))]);
    fixture.runner.reply_json("drafter", bug_draft_json());
    fixture.push_happy_reviews();
    let run = fixture.start_bug("El total queda negativo", project);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step(
            "tests/bug.test.js",
            "// test nuevo\nassert_falla_el_total();   \n",
        ),
    );
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", FIX_FILE));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("Arreglado automáticamente: tests"),
        "{events}"
    );
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    let reproduction = done.reproduction.clone().unwrap();
    assert_eq!(
        git_ok(
            &work,
            &[
                "show",
                &format!("{}:tests/bug.test.js", reproduction.commit)
            ]
        ),
        TEST_FILE
    );
    assert!(
        reproduction.checks[0]
            .output_tail
            .contains("FALLO-BUG-ESPERADO"),
        "{:?}",
        reproduction.checks[0].output_tail
    );
    assert!(!reproduction.checks[0].output_tail.contains("FORMATO-ROTO"));
    assert!(done
        .result
        .as_ref()
        .unwrap()
        .checks
        .iter()
        .all(|result| result.passed));
}

#[tokio::test]
async fn reintento_sin_cambios_que_comprobar_llama_al_agente_directamente() {
    let fixture = Fixture::with_config();
    let command = "if grep -q MALO src/app.js; then echo FALLO; exit 1; fi; exit 0";
    let id = stop_task_with_check(&fixture, command, "MALO1\n", "MALO2\n").await;
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    let head = fixture.store.load(&id).unwrap().head.clone().unwrap();
    git_ok(&work, &["reset", "--hard", &head]);
    git_ok(&work, &["clean", "-ffd"]);
    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert!(retried.retry_edits);
    fixture.runner.push(
        "implementer",
        action_step(|req| {
            assert_eq!(
                fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                "export const total = 10;\n"
            );
            assert!(!req.prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
            write_file(&req.cwd, "src/app.js", "BIEN\n");
        }),
    );
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 3);
    assert!(!events_text(&fixture.store, &id).contains("lo que había ya pasa las comprobaciones"));
}
