mod common;
use common::*;

use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use harness_agents::{AgentError, AgentReply, Usage};
use harness_core::{Check, CoreError, Decision, Phase, ProjectConfig, Run, Scope};
use serde_json::{json, Value};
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

fn delete_step(rel: &'static str) -> FakeStep {
    FakeStep::Act {
        action: Arc::new(move |req| {
            fs::remove_file(req.cwd.join(rel)).unwrap();
        }),
        reply: text_reply(),
    }
}

const HAPPY_CHECK: &str = "if [ ! -f tests/bug.test.js ]; then exit 0; fi; if grep -q FIXED src/app.js; then exit 0; fi; echo FALLO-BUG-ESPERADO; exit 1";
const TEST_FILE: &str = "// test nuevo\nassert_falla_el_total();\n";
const FIX_FILE: &str = "export const total = 0; // FIXED\n";
const WEAK_TEST: &str = "// test debilitado\n";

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

fn bug_draft_json(id: &str, title: &str, checks: &[&str]) -> Value {
    json!({
        "changeId": id,
        "title": title,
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
            "checks": checks,
            "instructions": "Añade tests/bug.test.js con un test que falla por el total negativo.",
            "files": ["tests/bug.test.js"]
        },
        "noReproductionReason": null
    })
}

fn bug_reproduced_draft_json(id: &str, title: &str) -> Value {
    json!({
        "changeId": id,
        "title": title,
        "proposal": "## Why\n\nEl total queda negativo.\n",
        "design": null,
        "skipSpecs": true,
        "specs": [],
        "tasks": [task_json("Corregir el bug", "Ajusta src/app.js.", &["src/app.js"])],
        "openQuestions": [],
        "diagnosis": {
            "expected": "El total nunca es negativo",
            "observed": "El total queda negativo",
            "cause": "src/app.js resta sin limite"
        },
        "reproduction": null,
        "noReproductionReason": null
    })
}

async fn to_awaiting_spec(fixture: &Fixture, project: ProjectConfig, draft: Value) -> Run {
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();
    let run = fixture.start_bug("El total queda negativo al aplicar un descuento", project);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    done
}

async fn approve(fixture: &Fixture, id: &str) -> Run {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(id, Decision::Approve { tree })
        .await
        .unwrap()
}

async fn bug_hasta_resultado(fixture: &Fixture, project: ProjectConfig, draft: Value) -> Run {
    let run = to_awaiting_spec(fixture, project, draft).await;
    let id = run.id.clone();
    approve(fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
    );
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", FIX_FILE)]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    done
}

async fn ayuda_tras_arreglo_fallido(fixture: &Fixture, project: ProjectConfig) -> String {
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(fixture, project, draft).await;
    let id = run.id.clone();
    approve(fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
    );
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture.runner.push(
        "implementer",
        edit_step(vec![("src/app.js", "// sigue roto 1\n")]),
    );
    fixture.runner.push(
        "implementer",
        edit_step(vec![("src/app.js", "// sigue roto 2\n")]),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::NeedsHelp, "help: {:?}", done.help);
    assert_eq!(
        done.help.as_ref().unwrap().resume_phase,
        Phase::Implementing {
            task: 1,
            attempt: 2
        }
    );
    assert!(done.reproduction.is_some());
    assert!(done.result.is_some());
    assert!(done
        .result
        .as_ref()
        .unwrap()
        .checks
        .iter()
        .any(|check| !check.passed && check.output_tail.contains("FALLO-BUG-ESPERADO")));
    assert!(done.change.as_ref().unwrap().tasks[1].commit.is_none());
    assert_eq!(
        done.head,
        done.reproduction.as_ref().unwrap().commit.clone().into()
    );
    id
}

#[tokio::test]
async fn test_reproduce_el_bug_y_arreglo_en_commits_distintos() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK)]);
    let mut draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    draft["noReproductionReason"] = json!("  ");
    let run = to_awaiting_spec(&fixture, project, draft).await;
    assert_eq!(run.change.as_ref().unwrap().no_reproduction_reason, None);
    let id = run.id.clone();
    let draft_head = run.head.clone().unwrap();
    approve(&fixture, &id).await;

    fixture.runner.push(
        "implementer",
        edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
    );
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", FIX_FILE)]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(done.help.is_none());

    let reproduction = done.reproduction.clone().expect("reproducción guardada");
    assert_eq!(reproduction.checks.len(), 1);
    assert_eq!(reproduction.checks[0].name, "tests");
    assert!(!reproduction.checks[0].passed);
    assert!(
        reproduction.checks[0]
            .output_tail
            .contains("FALLO-BUG-ESPERADO"),
        "{}",
        reproduction.checks[0].output_tail
    );
    assert_eq!(
        reproduction.test_files,
        vec!["tests/bug.test.js".to_owned()]
    );
    assert_eq!(reproduction.files, vec!["tests/bug.test.js".to_owned()]);

    let result = done.result.clone().expect("resultado");
    assert!(!result.reproduction_changed);
    assert!(result.checks.iter().all(|check| check.passed));

    let change = done.change.as_ref().unwrap();
    assert_eq!(change.id, "corregir-total");
    assert_eq!(change.tasks[0].title, "Reproducir el bug con un test");
    assert_eq!(change.tasks[0].reproduces, vec!["tests".to_owned()]);
    assert_eq!(change.tasks[1].title, "Corregir el bug");
    assert_eq!(reproduction.commit, change.tasks[0].commit.clone().unwrap());
    assert_ne!(change.tasks[0].commit, change.tasks[1].commit);

    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        commit_subjects(&work, &draft_head),
        vec![
            "Corregir el bug".to_owned(),
            "Reproducir el bug con un test".to_owned()
        ]
    );
    assert_eq!(
        fs::read_to_string(work.join("tests/bug.test.js")).unwrap(),
        TEST_FILE
    );

    // Carpeta del revisor de reproducción: índice, salida y primera tarea de HEAD.
    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    let folder = reviews_root.join("1-reproduccion");
    let files = list_files(&folder);
    for expected in [
        "proposal.md",
        "tasks.md",
        "reproduccion.diff",
        "salida.txt",
        "codigo/tests/bug.test.js",
        "codigo/src/app.js",
    ] {
        assert!(
            files.contains(&expected.to_owned()),
            "falta {expected}: {files:?}"
        );
    }
    assert_eq!(
        fs::read_to_string(folder.join("codigo/tests/bug.test.js")).unwrap(),
        TEST_FILE,
        "los archivos tocados se leen del índice, no de HEAD"
    );
    assert_eq!(
        fs::read_to_string(folder.join("codigo/src/app.js")).unwrap(),
        "export const total = 10;\n"
    );
    let salida = fs::read_to_string(folder.join("salida.txt")).unwrap();
    assert!(salida.contains("tests:"), "{salida}");
    assert!(salida.contains("FALLO-BUG-ESPERADO"), "{salida}");
    let reproduccion_diff = fs::read_to_string(folder.join("reproduccion.diff")).unwrap();
    assert!(reproduccion_diff.contains("tests/bug.test.js"));
    assert!(reproduccion_diff.contains("+// test nuevo"));

    let diff_folder = reviews_root.join("1-diff");
    let diff_files = list_files(&diff_folder);
    assert!(
        diff_files.contains(&"reproduccion.diff".to_owned()),
        "{diff_files:?}"
    );
    assert!(diff_files.contains(&"cambios.diff".to_owned()));
    assert!(diff_files.contains(&"codigo/tests/bug.test.js".to_owned()));
    let diff_reproduccion = fs::read_to_string(diff_folder.join("reproduccion.diff")).unwrap();
    assert!(diff_reproduccion.contains("tests/bug.test.js"));
    assert!(diff_reproduccion.contains("+// test nuevo"));
    let diff_requests = fixture.runner.requests_for("diff");
    assert_eq!(diff_requests.len(), 1);
    assert!(diff_requests[0].prompt.contains(
        "Si hay reproduccion.diff: ¿sigue ese test comprobando lo mismo y ejecutándose (configuración de tests, scripts, exclusiones)? Si no, es bloqueante."
    ));

    let reproduction_requests = fixture.runner.requests_for("reproduction");
    assert_eq!(reproduction_requests.len(), 1);
    assert!(reproduction_requests[0].prompt.contains("salida.txt"));
    assert_eq!(done.spec_reviews.len(), 2);
    assert_eq!(done.diff_reviews.len(), 1);
    assert!(done
        .calls
        .iter()
        .any(|call| call.role == harness_core::Role::Reviewer));

    let implementers = fixture.runner.requests_for("implementer");
    assert_eq!(implementers.len(), 2);
    assert!(implementers[0]
        .prompt
        .contains("Esperado: El total nunca es negativo"));
    assert!(implementers[0].prompt.contains("No arregles el bug"));
    assert!(implementers[0]
        .prompt
        .contains("Se espera que fallen estas comprobaciones: tests"));
    assert!(implementers[1]
        .prompt
        .contains("El bug se reprodujo con un test en «tests»"));
    assert!(implementers[1].prompt.contains(
        "No cambies ese test. No toques estos archivos, ni para añadir otros tests: tests/bug.test.js."
    ));
    assert!(implementers[1].prompt.contains("Ahora falla:"));
    assert!(implementers[1].prompt.contains("FALLO-BUG-ESPERADO"));
}

#[tokio::test]
async fn test_pasa_sin_arreglar_cuenta_como_intento_fallido() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", "exit 0")]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    let draft_head = run.head.clone().unwrap();
    approve(&fixture, &id).await;
    for _ in 0..2 {
        fixture.runner.push(
            "implementer",
            edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
        );
    }
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::NeedsHelp, "{:?}", done.help);
    let help = done.help.unwrap();
    assert!(
        help.detail
            .contains("El test nuevo pasa con el código actual en «tests»: no reproduce el bug."),
        "{}",
        help.detail
    );
    assert!(done.reproduction.is_none());
    assert!(done.change.as_ref().unwrap().tasks[0].commit.is_none());
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(commit_subjects(&work, &draft_head).is_empty());
    assert!(fixture.runner.requests_for("reproduction").is_empty());
}

#[tokio::test]
async fn una_comprobacion_indicada_pasa_y_otra_falla() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK), ("lint", "exit 0")]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests", "lint"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    for _ in 0..2 {
        fixture.runner.push(
            "implementer",
            edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
        );
    }
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::NeedsHelp);
    let help = done.help.unwrap();
    assert!(
        help.detail
            .contains("El test nuevo pasa con el código actual en «lint»: no reproduce el bug."),
        "{}",
        help.detail
    );
    assert!(done.reproduction.is_none());
}

#[tokio::test]
async fn test_nuevo_rompe_otra_comprobacion_falla_con_su_salida() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(
        &fixture,
        &[
            ("tests", HAPPY_CHECK),
            (
                "lint",
                "if [ -f tests/bug.test.js ]; then echo FALLO-LINT; exit 1; fi; exit 0",
            ),
        ],
    );
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    for _ in 0..2 {
        fixture.runner.push(
            "implementer",
            edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
        );
    }
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::NeedsHelp);
    let help = done.help.unwrap();
    assert!(help.detail.contains("FALLO-LINT"), "{}", help.detail);
    assert!(help.detail.contains("lint"), "{}", help.detail);
    assert!(
        fixture.runner.requests_for("reproduction").is_empty(),
        "no debe llegar al revisor de reproducción"
    );
}

#[tokio::test]
async fn revisor_bloqueante_sin_cita_valida_hace_fallar_el_intento() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK)]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    for _ in 0..2 {
        fixture.runner.push(
            "implementer",
            edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
        );
        fixture.runner.reply_json(
            "reproduction",
            review_json(
                "Falla por algo distinto.",
                vec![finding_json(true, "cita inventada inexistente")],
            ),
        );
    }
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::NeedsHelp);
    let help = done.help.unwrap();
    assert!(
        help.detail.contains("Problema detectado"),
        "{}",
        help.detail
    );
    assert!(
        help.detail.contains("cita inventada inexistente"),
        "{}",
        help.detail
    );
    assert!(done.reproduction.is_none());
    assert!(done
        .spec_reviews
        .iter()
        .all(|review| review.kind != harness_core::ReviewKind::Diff));
    assert_eq!(done.spec_reviews.len(), 2);
    assert!(done.diff_reviews.is_empty());
    assert_eq!(
        done.calls
            .iter()
            .filter(|call| call.role == harness_core::Role::Reviewer)
            .count(),
        4,
        "dos revisores de propuesta y dos llamadas del revisor de reproducción"
    );
    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    assert!(reviews_root.join("1-reproduccion").is_dir());
    assert!(reviews_root.join("2-reproduccion").is_dir());
}

#[tokio::test]
async fn borrador_de_bug_sin_diagnostico_pide_correccion_y_luego_ayuda() {
    let fixture = Fixture::with_config();
    let project = fixture.project();
    let mut missing = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    missing["diagnosis"] = json!({
        "expected": "El total nunca es negativo",
        "observed": "   ",
        "cause": "src/app.js resta sin limite"
    });
    fixture.runner.reply_json("drafter", missing.clone());
    fixture.runner.reply_json("drafter", missing);
    let run = fixture.start_bug("El total queda negativo", project);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::NeedsHelp);
    let help = done.help.unwrap();
    assert_eq!(help.resume_phase, Phase::Drafting);
    assert!(
        help.detail.contains("el diagnóstico no tiene observed"),
        "{}",
        help.detail
    );
    let drafts = fixture.runner.requests_for("drafter");
    assert_eq!(drafts.len(), 2);
    assert!(
        drafts[1]
            .prompt
            .contains("el diagnóstico no tiene observed"),
        "{}",
        drafts[1].prompt
    );
    assert!(done.change.is_none());
    assert!(fixture.runner.requests_for("implementer").is_empty());

    let fixture2 = Fixture::with_config();
    let mut missing_cause = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    missing_cause["diagnosis"] = json!({
        "expected": "El total nunca es negativo",
        "observed": "El total queda negativo",
        "cause": ""
    });
    let good = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    fixture2.runner.reply_json("drafter", missing_cause);
    fixture2.runner.reply_json("drafter", good);
    fixture2.push_happy_reviews();
    let project2 = project_with_checks(&fixture2, &[("tests", "exit 0")]);
    let run2 = fixture2.start_bug("El total queda negativo", project2);
    let id2 = run2.id.clone();
    let done2 = advance_ok(&fixture2.engine, &id2).await;
    assert_eq!(done2.phase, Phase::AwaitingSpec, "help: {:?}", done2.help);
    let drafts2 = fixture2.runner.requests_for("drafter");
    assert_eq!(drafts2.len(), 2);
    assert!(drafts2[1].prompt.contains("el diagnóstico no tiene cause"));
}

#[tokio::test]
async fn bug_sin_test_posible_implementa_sin_reproduccion() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK)]);
    let mut draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    draft["reproduction"] = Value::Null;
    draft["noReproductionReason"] = json!("Es un defecto visual sin comprobación automática.");
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    let draft_head = run.head.clone().unwrap();
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", FIX_FILE)]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(done.reproduction.is_none());
    let change = done.change.as_ref().unwrap();
    assert_eq!(
        change.no_reproduction_reason.as_deref(),
        Some("Es un defecto visual sin comprobación automática.")
    );
    assert_eq!(change.tasks.len(), 1);
    assert_eq!(change.tasks[0].title, "Corregir el bug");
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    let proposal =
        fs::read_to_string(work.join("openspec/changes/corregir-total/proposal.md")).unwrap();
    assert!(
        proposal.contains(
            "**No automated reproduction:** Es un defecto visual sin comprobación automática."
        ),
        "{proposal}"
    );
    assert_eq!(
        commit_subjects(&work, &draft_head),
        vec!["Corregir el bug".to_owned()]
    );
    let implementers = fixture.runner.requests_for("implementer");
    assert_eq!(implementers.len(), 1);
    assert!(!implementers[0].prompt.contains("No cambies ese test."));
    assert!(!implementers[0].prompt.contains("El bug se reprodujo"));
}

#[tokio::test]
async fn arreglo_que_edita_el_test_falla_se_restaura_y_reintenta() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK)]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
    );
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture.runner.push(
        "implementer",
        edit_step(vec![("tests/bug.test.js", WEAK_TEST)]),
    );
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", FIX_FILE)]));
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
    assert!(done
        .result
        .as_ref()
        .unwrap()
        .checks
        .iter()
        .all(|c| c.passed));
}

#[tokio::test]
async fn arreglo_que_borra_el_test_falla_y_se_restaura() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK)]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    let draft_head = run.head.clone().unwrap();
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
    );
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture
        .runner
        .push("implementer", delete_step("tests/bug.test.js"));
    fixture
        .runner
        .push("implementer", delete_step("tests/bug.test.js"));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::NeedsHelp);
    let help = done.help.unwrap();
    assert!(
        help.detail.contains(
            "El arreglo no puede cambiar el test que reproduce el bug: tests/bug.test.js. Ya se ha restaurado. Si hacen falta más tests, ponlos en otro archivo."
        ),
        "{}",
        help.detail
    );
    assert!(done.reproduction.is_some());
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("tests/bug.test.js")).unwrap(),
        TEST_FILE
    );
    assert_eq!(
        commit_subjects(&work, &draft_head),
        vec!["Reproducir el bug con un test".to_owned()]
    );
}

#[tokio::test]
async fn ajuste_pide_cambiar_test_y_correccion_no_falla_por_ello() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK)]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let done = bug_hasta_resultado(&fixture, project, draft).await;
    let id = done.id.clone();
    assert!(!done.result.as_ref().unwrap().reproduction_changed);

    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    let adjusted = fixture
        .engine
        .decide(
            &id,
            Decision::RequestChanges {
                tree,
                comment: "Amplía el test con otro caso".to_owned(),
                scope: Scope::Code,
                skip_review: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        adjusted.phase,
        Phase::Implementing {
            task: 2,
            attempt: 1
        }
    );
    let tasks = &adjusted.change.as_ref().unwrap().tasks;
    assert_eq!(tasks[2].title, "Ajuste pedido");
    assert!(tasks[2].may_edit_reproduction);

    fixture.runner.push(
        "implementer",
        edit_step(vec![(
            "tests/bug.test.js",
            "// test nuevo\nassert_falla_el_total();\n// ajustado-por-usuario\n",
        )]),
    );
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Añade un comentario.",
            vec![finding_json(true, "ajustado-por-usuario")],
        ),
    );
    fixture.runner.push(
        "implementer",
        edit_step(vec![(
            "src/app.js",
            "export const total = 0; // FIXED\n// corregido\n",
        )]),
    );
    fixture.push_happy_diff();
    let final_run = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        final_run.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        final_run.help
    );
    assert!(final_run.help.is_none());
    let tasks = &final_run.change.as_ref().unwrap().tasks;
    assert_eq!(tasks.len(), 4);
    assert_eq!(tasks[3].title, "Corregir la revisión");
    assert!(!tasks[3].may_edit_reproduction);
    assert!(final_run.diff_fixed);
    let result = final_run.result.as_ref().unwrap();
    assert!(
        result.reproduction_changed,
        "el test cambió tras reproducir"
    );
    assert!(result.checks.iter().all(|check| check.passed));
    assert!(!events_text(&fixture.store, &id).contains("falló en el primer intento"));

    let implementers = fixture.runner.requests_for("implementer");
    assert_eq!(implementers.len(), 4);
    assert!(!implementers[2].prompt.contains("No cambies ese test."));
    assert!(implementers[3].prompt.contains("No cambies ese test."));
    assert!(implementers[3]
        .prompt
        .contains("El bug se reprodujo con un test en «tests»"));
    assert!(!implementers[3].prompt.contains("no puede cambiar el test"));
}

#[tokio::test]
async fn revise_en_fase_invalida_y_ayuda_sin_propuesta() {
    let fixture = Fixture::with_config();
    let run = fixture.start_bug("Petición", fixture.project());
    assert!(matches!(
        fixture.engine.revise(&run.id, "comentario").await,
        Err(CoreError::WrongPhase)
    ));

    let fixture2 = Fixture::with_config();
    let run = fixture2.start_bug("Petición", fixture2.project());
    let id = run.id.clone();
    fixture2
        .runner
        .reply_error("drafter", AgentError::InvalidReply("primera".to_owned()));
    fixture2
        .runner
        .reply_error("drafter", AgentError::InvalidReply("segunda".to_owned()));
    let helped = advance_ok(&fixture2.engine, &id).await;
    assert_eq!(helped.phase, Phase::NeedsHelp);
    assert_eq!(helped.help.as_ref().unwrap().resume_phase, Phase::Drafting);
    assert!(matches!(
        fixture2.engine.revise(&id, "comentario").await,
        Err(CoreError::WrongPhase)
    ));
}

#[tokio::test]
async fn diagnostico_equivocado_revise_con_comentario_y_sin_implementar() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", "exit 0")]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    for _ in 0..2 {
        fixture.runner.push(
            "implementer",
            edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
        );
    }
    let helped = advance_ok(&fixture.engine, &id).await;
    assert_eq!(helped.phase, Phase::NeedsHelp);
    let help = helped.help.clone().unwrap();
    assert_eq!(
        help.resume_phase,
        Phase::Implementing {
            task: 0,
            attempt: 2
        }
    );
    let failure = "El test nuevo pasa con el código actual en «tests»: no reproduce el bug.";
    assert!(help.detail.contains(failure));

    let revised = fixture
        .engine
        .revise(&id, "El test debe comprobar el total")
        .await
        .unwrap();
    assert_eq!(revised.phase, Phase::Drafting);
    assert!(revised.help.is_none());
    assert!(!revised.redrafted);
    assert!(!revised.diff_fixed);
    let feedback = revised.spec_feedback.as_ref().unwrap();
    assert!(!feedback.after_code);
    assert!(
        feedback.comment.starts_with(
            "El test debe comprobar el total\n\nLa implementación se detuvo: La tarea 1 falló en el segundo intento\n"
        ),
        "{}",
        feedback.comment
    );
    assert!(feedback.comment.contains(failure), "{}", feedback.comment);
    assert!(events_text(&fixture.store, &id).contains("Corrección de la propuesta solicitada"));

    fixture.runner.reply_json(
        "drafter",
        bug_draft_json("corregir-total", "Corregir el total", &["tests"]),
    );
    fixture.push_happy_reviews();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    let drafts = fixture.runner.requests_for("drafter");
    assert_eq!(drafts.len(), 2);
    assert!(drafts[1].prompt.contains("El test debe comprobar el total"));
    assert!(drafts[1].prompt.contains(failure));
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
}

#[tokio::test]
async fn revise_sin_comentario_y_con_codigo_hecho() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK)]);
    let id = ayuda_tras_arreglo_fallido(&fixture, project).await;
    let revised = fixture.engine.revise(&id, "   ").await.unwrap();
    assert_eq!(revised.phase, Phase::Drafting);
    assert!(revised.help.is_none());
    let feedback = revised.spec_feedback.as_ref().unwrap();
    assert!(feedback.after_code);
    assert!(
        feedback
            .comment
            .starts_with("La implementación se detuvo: La tarea 2 falló en el segundo intento\n"),
        "{}",
        feedback.comment
    );
    assert!(!feedback.comment.starts_with(' '));
    assert!(feedback.comment.contains("FALLO-BUG-ESPERADO"));

    let fixture2 = Fixture::with_config();
    let project2 = project_with_checks(&fixture2, &[("tests", HAPPY_CHECK)]);
    let id2 = ayuda_tras_arreglo_fallido(&fixture2, project2).await;
    let revised2 = fixture2
        .engine
        .revise(&id2, "El arreglo no basta")
        .await
        .unwrap();
    assert_eq!(revised2.phase, Phase::Drafting);
    let feedback2 = revised2.spec_feedback.as_ref().unwrap();
    assert!(feedback2.after_code);
    assert!(
        feedback2
            .comment
            .starts_with("El arreglo no basta\n\nLa implementación se detuvo: La tarea 2 falló en el segundo intento\n"),
        "{}",
        feedback2.comment
    );
    assert!(feedback2.comment.contains("FALLO-BUG-ESPERADO"));

    fixture2.runner.reply_json(
        "drafter",
        bug_reproduced_draft_json("corregir-total", "Corregir el total"),
    );
    fixture2.push_happy_reviews();
    let awaiting = advance_ok(&fixture2.engine, &id2).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    let drafts = fixture2.runner.requests_for("drafter");
    assert_eq!(drafts.len(), 2);
    assert!(drafts[1].prompt.contains("El arreglo no basta"));
    assert!(drafts[1].prompt.contains("FALLO-BUG-ESPERADO"));
    assert!(drafts[1].prompt.contains(
        "El bug ya está reproducido por un test en esta copia: reproduction y noReproductionReason deben ser null."
    ));
    assert_eq!(fixture2.runner.requests_for("implementer").len(), 3);
    let change = awaiting.change.as_ref().unwrap();
    assert_eq!(change.tasks.len(), 1);
    assert_eq!(change.tasks[0].title, "Corregir el bug");
    assert!(change.tasks[0].may_edit_reproduction);
    assert!(change.tasks[0].reproduces.is_empty());
    assert!(awaiting.reproduction.is_some());
    assert!(awaiting.result.is_some());
}

#[tokio::test]
async fn cancelacion_durante_implementador_de_reproduccion_y_reanudacion() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK)]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    let draft_head = run.head.clone().unwrap();
    approve(&fixture, &id).await;

    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "implementer",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let id_clone = id.clone();
    let cancel_clone = cancel.clone();
    let handle =
        tokio::spawn(async move { engine.advance(&id_clone, &cancel_clone, &|_| {}).await });
    tokio::time::timeout(Duration::from_secs(5), started.notified())
        .await
        .expect("no arrancó el implementador");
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
    assert!(saved.reproduction.is_none());
    assert!(saved.result.is_none());
    assert_eq!(saved.head.as_deref(), Some(draft_head.as_str()));
    assert!(saved.change.as_ref().unwrap().tasks[0].commit.is_none());
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(commit_subjects(&work, &draft_head).is_empty());

    fixture.runner.push(
        "implementer",
        edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
    );
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", FIX_FILE)]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(done.reproduction.is_some());
    assert_eq!(
        commit_subjects(&work, &draft_head),
        vec![
            "Corregir el bug".to_owned(),
            "Reproducir el bug con un test".to_owned()
        ]
    );
}

#[tokio::test]
async fn cancelacion_durante_revisor_de_reproduccion_y_reanudacion() {
    let fixture = Fixture::with_config();
    let project = project_with_checks(&fixture, &[("tests", HAPPY_CHECK)]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    let draft_head = run.head.clone().unwrap();
    approve(&fixture, &id).await;

    fixture.runner.push(
        "implementer",
        edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
    );
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "reproduction",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let id_clone = id.clone();
    let cancel_clone = cancel.clone();
    let handle =
        tokio::spawn(async move { engine.advance(&id_clone, &cancel_clone, &|_| {}).await });
    tokio::time::timeout(Duration::from_secs(5), started.notified())
        .await
        .expect("no arrancó el revisor de reproducción");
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
    assert!(saved.reproduction.is_none());
    assert!(saved.result.is_none());
    assert_eq!(saved.head.as_deref(), Some(draft_head.as_str()));
    assert!(saved.change.as_ref().unwrap().tasks[0].commit.is_none());
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(commit_subjects(&work, &draft_head).is_empty());
    assert!(work.join("tests/bug.test.js").exists());
    assert!(fixture
        .store
        .reviews_dir(&id)
        .unwrap()
        .join("1-reproduccion")
        .is_dir());

    let saw_clean = Arc::new(Mutex::new(false));
    let saw_clean_clone = saw_clean.clone();
    fixture.runner.push(
        "implementer",
        FakeStep::Act {
            action: Arc::new(move |req| {
                let clean = !req.cwd.join("tests/bug.test.js").exists();
                *saw_clean_clone.lock().unwrap() = clean;
                write_file(&req.cwd, "tests/bug.test.js", "// reanudado\n");
            }),
            reply: text_reply(),
        },
    );
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", FIX_FILE)]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(
        *saw_clean.lock().unwrap(),
        "la reanudación debe limpiar la copia"
    );
    assert!(done.reproduction.is_some());
    assert_eq!(
        commit_subjects(&work, &draft_head),
        vec![
            "Corregir el bug".to_owned(),
            "Reproducir el bug con un test".to_owned()
        ]
    );
    let reviews = fixture.runner.requests_for("reproduction");
    assert_eq!(reviews.len(), 2);
    assert!(reviews[1]
        .cwd
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("2-reproduccion"));
}

#[tokio::test]
async fn salida_con_mucho_stderr_conserva_final_de_stdout_en_la_reproduccion() {
    let fixture = Fixture::with_config();
    let loud_check = "if [ -f tests/bug.test.js ]; then if grep -q FIXED src/app.js; then exit 0; fi; printf 'linea-final-del-test\\n'; i=0; while [ $i -lt 8000 ]; do printf 'e'; i=$((i+1)); done >&2; printf '\\nfin-error\\n' >&2; exit 1; fi; exit 0";
    let project = project_with_checks(&fixture, &[("tests", loud_check)]);
    let draft = bug_draft_json("corregir-total", "Corregir el total", &["tests"]);
    let run = to_awaiting_spec(&fixture, project, draft).await;
    let id = run.id.clone();
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step(vec![("tests/bug.test.js", TEST_FILE)]),
    );
    fixture
        .runner
        .reply_json("reproduction", review_json("Reproduce el bug.", vec![]));
    fixture
        .runner
        .push("implementer", edit_step(vec![("src/app.js", FIX_FILE)]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let reproduction = done.reproduction.as_ref().unwrap();
    assert!(
        reproduction.checks[0]
            .output_tail
            .contains("linea-final-del-test"),
        "{}",
        reproduction.checks[0].output_tail
    );
    assert!(reproduction.checks[0].output_tail.contains("fin-error"));
    assert!(
        reproduction.checks[0]
            .output_tail
            .find("linea-final-del-test")
            .unwrap()
            < reproduction.checks[0]
                .output_tail
                .find("fin-error")
                .unwrap()
    );
}
