mod common;
use common::*;

use std::fs;
use std::sync::Arc;

use harness_agents::{AgentError, AgentReply, Usage};
use harness_core::{CoreError, Decision, Phase, ReviewKind, Run, Scope};
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const PROPOSAL_1: &str = "## Why\n\nPrimera propuesta.\n";
const PROPOSAL_2: &str = "## Why\n\nSegunda propuesta.\n\nLINEA-SEGUNDA-REDACCION.\n";
const PROPOSAL_3: &str =
    "## Why\n\nTercera propuesta.\n\nLINEA-SEGUNDA-REDACCION.\n\nLINEA-TERCERA-REDACCION.\n";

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

fn edit_step(content: &'static str) -> FakeStep {
    FakeStep::Act {
        action: Arc::new(move |req| write_file(&req.cwd, "src/app.js", content)),
        reply: text_reply(),
    }
}

fn push_draft(fixture: &Fixture, title: &str, proposal: &str) {
    fixture.runner.reply_json(
        "drafter",
        draft_json_with_proposal(
            "mejorar-carrito",
            title,
            proposal,
            vec![task_json("Haz la tarea.", "Haz la tarea.", &["src/app.js"])],
        ),
    );
}

fn push_spec_round(fixture: &Fixture, title: &str, proposal: &str, design: Value) {
    push_draft(fixture, title, proposal);
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture.runner.reply_json("design", design);
}

async fn approve(fixture: &Fixture, id: &str) -> Run {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(id, Decision::Approve { tree })
        .await
        .unwrap()
}

async fn request_changes(fixture: &Fixture, id: &str, skip_review: bool, comment: &str) -> Run {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(
            id,
            Decision::RequestChanges {
                tree,
                comment: comment.to_owned(),
                scope: Scope::Spec,
                skip_review,
            },
        )
        .await
        .unwrap()
}

async fn review(fixture: &Fixture, id: &str) -> Run {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(id, Decision::Review { tree })
        .await
        .unwrap()
}

async fn goto_awaiting_spec(fixture: &Fixture, design: Value) -> Run {
    push_spec_round(fixture, "Primera", PROPOSAL_1, design);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    done
}

fn schema_requires_previous(schema: &Value) -> bool {
    schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .any(|value| value == "previous")
}

fn files_state(fixture: &Fixture, id: &str) -> (Vec<u8>, Option<Vec<u8>>) {
    let dir = fixture.store.run_dir(id).unwrap();
    (
        fs::read(dir.join("run.json")).unwrap(),
        fs::read(dir.join("events.jsonl")).ok(),
    )
}

macro_rules! error_sin_cambios {
    ($fixture:expr, $id:expr, $decision:expr, $pattern:pat) => {{
        let id = $id;
        let before = files_state(&$fixture, id);
        let result = $fixture.engine.decide(id, $decision).await;
        assert!(matches!(result, $pattern), "{result:?}");
        assert_eq!(files_state(&$fixture, id), before);
    }};
}

fn bug_draft_json(title: &str, proposal: &str) -> Value {
    json!({
        "changeId": "corregir-total",
        "title": title,
        "proposal": proposal,
        "design": null,
        "skipSpecs": true,
        "specs": [],
        "tasks": [task_json("Corregir el bug", "Ajusta src/app.js.", &["src/app.js"])],
        "openQuestions": [],
        "diagnosis": {
            "expected": "El total nunca es negativo",
            "observed": "El total queda negativo",
            "cause": "Resta sin límite"
        },
        "reproduction": null,
        "noReproductionReason": "No hay prueba automática"
    })
}

#[tokio::test]
async fn saltar_la_revision_no_llama_a_revisores_y_lo_deja_anotado() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(&fixture, review_json("Se puede implementar.", vec![])).await;
    let id = run.id.clone();
    let head_before = run.head.clone();

    let decided = request_changes(&fixture, &id, true, "Cambia el nombre").await;
    assert_eq!(decided.phase, Phase::Drafting);
    assert!(decided.spec_unreviewed);
    assert!(!decided.redrafted);
    let feedback = decided.spec_feedback.as_ref().unwrap();
    assert_eq!(feedback.comment, "Cambia el nombre");
    assert!(!feedback.after_code);
    assert_eq!(decided.spec_reviews.len(), 2);
    assert_eq!(fixture.runner.requests_for("comprehension").len(), 1);
    assert_eq!(fixture.runner.requests_for("design").len(), 1);

    push_draft(&fixture, "Segunda", PROPOSAL_2);
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(done.spec_unreviewed);
    assert_ne!(done.head, head_before);
    assert_eq!(done.spec_reviews.len(), 2, "no se añaden revisiones");
    assert!(done.spec_reviews.iter().all(|review| review.round == 1));
    assert_eq!(fixture.runner.requests_for("comprehension").len(), 1);
    assert_eq!(fixture.runner.requests_for("design").len(), 1);
    assert_eq!(fixture.runner.requests_for("drafter").len(), 2);
    assert!(fixture.runner.requests_for("drafter")[1]
        .prompt
        .contains("Cambia el nombre"));
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("Propuesta sin revisar, como pediste"),
        "{events}"
    );
    assert_eq!(fixture.store.load(&id).unwrap(), done);
    let stored = fs::read_to_string(fixture.store.run_dir(&id).unwrap().join("run.json")).unwrap();
    assert!(stored.contains("\"specUnreviewed\": true"), "{stored}");
}

#[tokio::test]
async fn sin_saltar_la_revision_se_revisa_como_hoy() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(&fixture, review_json("Se puede implementar.", vec![])).await;
    let id = run.id.clone();

    let decided = request_changes(&fixture, &id, false, "Cambia el nombre").await;
    assert_eq!(decided.phase, Phase::Drafting);
    assert!(!decided.spec_unreviewed);

    push_draft(&fixture, "Segunda", PROPOSAL_2);
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(!done.spec_unreviewed);
    assert_eq!(done.spec_reviews.len(), 4);
    assert!(done.spec_reviews.iter().any(|review| review.round == 2));
    assert_eq!(fixture.runner.requests_for("comprehension").len(), 2);
    assert_eq!(fixture.runner.requests_for("design").len(), 2);
    assert!(
        !events_text(&fixture.store, &id).contains("Propuesta sin revisar, como pediste"),
        "{}",
        events_text(&fixture.store, &id)
    );
}

#[tokio::test]
async fn pausa_o_fallo_durante_la_redaccion_conserva_la_decision() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(&fixture, review_json("Se puede implementar.", vec![])).await;
    let id = run.id.clone();
    request_changes(&fixture, &id, true, "Cambia el nombre").await;

    fixture.runner.reply_error(
        "drafter",
        AgentError::ModelUnavailable("sin modelo".to_owned()),
    );
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp, "help: {:?}", failed.help);
    assert!(failed.spec_unreviewed);
    assert_eq!(failed.help.as_ref().unwrap().resume_phase, Phase::Drafting);
    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert_eq!(retried.phase, Phase::Drafting);
    assert!(retried.spec_unreviewed);
    push_draft(&fixture, "Segunda", PROPOSAL_2);
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(done.spec_unreviewed);
    assert_eq!(done.spec_reviews.len(), 2);
    assert_eq!(fixture.runner.requests_for("comprehension").len(), 1);
    assert_eq!(fixture.runner.requests_for("design").len(), 1);

    let fixture2 = Fixture::with_config();
    let run2 = goto_awaiting_spec(&fixture2, review_json("Se puede implementar.", vec![])).await;
    let id2 = run2.id.clone();
    request_changes(&fixture2, &id2, true, "Cambia el nombre").await;
    let started = Arc::new(Notify::new());
    fixture2.runner.push(
        "drafter",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture2.engine.clone();
    let handle = tokio::spawn({
        let id = id2.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    started.notified().await;
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture2.store.load(&id2).unwrap();
    assert_eq!(saved.phase, Phase::Drafting);
    assert!(saved.spec_unreviewed);
    push_draft(&fixture2, "Segunda", PROPOSAL_2);
    let done2 = advance_ok(&fixture2.engine, &id2).await;
    assert_eq!(done2.phase, Phase::AwaitingSpec, "help: {:?}", done2.help);
    assert!(done2.spec_unreviewed);
    assert_eq!(done2.spec_reviews.len(), 2);
    assert_eq!(fixture2.runner.requests_for("design").len(), 1);
}

#[tokio::test]
async fn pedir_la_revision_despues_usa_la_ronda_siguiente_y_todo_lo_cambiado() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(
        &fixture,
        review_json(
            "Hay un detalle.",
            vec![finding_json(false, "El sistema SHALL aplicar una mejora.")],
        ),
    )
    .await;
    let id = run.id.clone();

    request_changes(&fixture, &id, true, "Primer retoque").await;
    push_draft(&fixture, "Segunda", PROPOSAL_2);
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        waiting.help
    );
    assert!(waiting.spec_unreviewed);

    request_changes(&fixture, &id, true, "Segundo retoque").await;
    push_draft(&fixture, "Tercera", PROPOSAL_3);
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        waiting.help
    );
    assert!(waiting.spec_unreviewed);
    assert_eq!(waiting.spec_reviews.len(), 2);
    assert_eq!(fixture.runner.requests_for("comprehension").len(), 1);
    assert_eq!(fixture.runner.requests_for("design").len(), 1);
    assert_eq!(fixture.runner.requests_for("drafter").len(), 3);

    let requested = review(&fixture, &id).await;
    assert_eq!(requested.phase, Phase::ReviewingSpec);
    assert!(!requested.spec_unreviewed);
    assert!(!requested.redrafted);
    assert!(
        events_text(&fixture.store, &id).contains("Revisión de la propuesta pedida"),
        "{}",
        events_text(&fixture.store, &id)
    );
    assert_eq!(fixture.store.load(&id).unwrap(), requested);
    assert_eq!(fixture.runner.requests_for("design").len(), 1);

    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(!done.spec_unreviewed);
    assert_eq!(done.spec_reviews.len(), 4);
    assert!(done
        .spec_reviews
        .iter()
        .any(|review| review.round == 2 && review.kind == ReviewKind::Design));
    let design_requests = fixture.runner.requests_for("design");
    assert_eq!(design_requests.len(), 2);
    assert!(schema_requires_previous(
        design_requests[1].schema.as_ref().unwrap()
    ));
    let folder = fixture.store.reviews_dir(&id).unwrap().join("2-design");
    let files = list_files(&folder);
    assert!(files.contains(&"anteriores.md".to_owned()), "{files:?}");
    assert!(files.contains(&"cambios.diff".to_owned()), "{files:?}");
    let anteriores = fs::read_to_string(folder.join("anteriores.md")).unwrap();
    assert!(
        anteriores.contains("El sistema SHALL aplicar una mejora."),
        "{anteriores}"
    );
    let diff = fs::read_to_string(folder.join("cambios.diff")).unwrap();
    assert!(diff.contains("+LINEA-SEGUNDA-REDACCION."), "{diff}");
    assert!(diff.contains("+LINEA-TERCERA-REDACCION."), "{diff}");
}

#[tokio::test]
async fn bloqueante_en_la_revision_pedida_corrige_una_vez_y_se_revisa() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(&fixture, review_json("Se puede implementar.", vec![])).await;
    let id = run.id.clone();
    request_changes(&fixture, &id, true, "Cambia el nombre").await;
    push_draft(&fixture, "Segunda", PROPOSAL_2);
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        waiting.help
    );
    assert!(waiting.spec_unreviewed);

    let requested = review(&fixture, &id).await;
    assert_eq!(requested.phase, Phase::ReviewingSpec);
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture.runner.reply_json(
        "design",
        review_json(
            "Hay un bloqueante.",
            vec![finding_json(true, "El sistema SHALL aplicar una mejora.")],
        ),
    );
    push_draft(
        &fixture,
        "Corregida",
        "## Why\n\nCorregida tras la revisión.\n",
    );
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(!done.spec_unreviewed);
    assert!(done.redrafted);
    assert_eq!(fixture.runner.requests_for("drafter").len(), 3);
    assert_eq!(fixture.runner.requests_for("comprehension").len(), 3);
    assert_eq!(fixture.runner.requests_for("design").len(), 3);
    assert_eq!(done.spec_reviews.len(), 6);
    for round in [1, 2, 3] {
        assert_eq!(
            done.spec_reviews
                .iter()
                .filter(|review| review.round == round)
                .count(),
            2,
            "ronda {round}"
        );
    }
}

#[tokio::test]
async fn aprobar_sin_revisar_funciona_y_revisa_el_codigo() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(&fixture, review_json("Se puede implementar.", vec![])).await;
    let id = run.id.clone();
    request_changes(&fixture, &id, true, "Cambia el nombre").await;
    push_draft(&fixture, "Segunda", PROPOSAL_2);
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        waiting.help
    );
    assert!(waiting.spec_unreviewed);

    let approved = approve(&fixture, &id).await;
    assert_eq!(
        approved.phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    assert!(approved.spec_unreviewed);
    assert_eq!(fixture.runner.requests_for("comprehension").len(), 1);
    assert_eq!(fixture.runner.requests_for("design").len(), 1);

    fixture
        .runner
        .push("implementer", edit_step("export const total = 20;\n"));
    fixture.push_happy_diff();
    let result = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        result.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        result.help
    );
    assert_eq!(fixture.runner.requests_for("diff").len(), 1);
    assert_eq!(result.diff_reviews.len(), 1);
    assert!(result.spec_unreviewed);

    let delivered = {
        approve(&fixture, &id).await;
        advance_ok(&fixture.engine, &id).await
    };
    assert_eq!(
        delivered.phase,
        Phase::Delivered,
        "help: {:?}",
        delivered.help
    );
}

#[tokio::test]
async fn los_errores_de_decidir_no_cambian_archivos_ni_eventos() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(&fixture, review_json("Se puede implementar.", vec![])).await;
    let id = run.id.clone();
    let stale = "0".repeat(40);
    let tree = fixture.engine.approval_tree(&id).await.unwrap();

    error_sin_cambios!(
        fixture,
        &id,
        Decision::Review { tree: tree.clone() },
        Err(CoreError::WrongPhase)
    );
    error_sin_cambios!(
        fixture,
        &id,
        Decision::Review {
            tree: stale.clone()
        },
        Err(CoreError::WrongPhase)
    );

    request_changes(&fixture, &id, true, "Cambia el nombre").await;
    push_draft(&fixture, "Segunda", PROPOSAL_2);
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        waiting.help
    );
    assert!(waiting.spec_unreviewed);

    error_sin_cambios!(
        fixture,
        &id,
        Decision::Review {
            tree: stale.clone()
        },
        Err(CoreError::StaleApproval)
    );

    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("export const total = 20;\n"));
    fixture.push_happy_diff();
    let result = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        result.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        result.help
    );
    let tree = fixture.engine.approval_tree(&id).await.unwrap();

    error_sin_cambios!(
        fixture,
        &id,
        Decision::RequestChanges {
            tree: tree.clone(),
            comment: "Cambia la propuesta".to_owned(),
            scope: Scope::Spec,
            skip_review: true,
        },
        Err(CoreError::WrongPhase)
    );
    error_sin_cambios!(
        fixture,
        &id,
        Decision::RequestChanges {
            tree: stale.clone(),
            comment: "Cambia la propuesta".to_owned(),
            scope: Scope::Spec,
            skip_review: true,
        },
        Err(CoreError::WrongPhase)
    );
    error_sin_cambios!(
        fixture,
        &id,
        Decision::Review { tree: tree.clone() },
        Err(CoreError::WrongPhase)
    );
    error_sin_cambios!(
        fixture,
        &id,
        Decision::Review {
            tree: stale.clone()
        },
        Err(CoreError::WrongPhase)
    );
    error_sin_cambios!(
        fixture,
        &id,
        Decision::Approve {
            tree: stale.clone()
        },
        Err(CoreError::StaleApproval)
    );
    error_sin_cambios!(
        fixture,
        &id,
        Decision::RequestChanges {
            tree: stale,
            comment: "Ajusta el código".to_owned(),
            scope: Scope::Code,
            skip_review: false,
        },
        Err(CoreError::StaleApproval)
    );
    let after = fixture.store.load(&id).unwrap();
    assert_eq!(after.phase, Phase::AwaitingResult);
    assert!(after.spec_unreviewed);
}

#[tokio::test]
async fn cambios_de_lo_especificado_desde_el_resultado_devuelven_el_campo_a_falso() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(&fixture, review_json("Se puede implementar.", vec![])).await;
    let id = run.id.clone();
    request_changes(&fixture, &id, true, "Cambia el nombre").await;
    push_draft(&fixture, "Segunda", PROPOSAL_2);
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        waiting.help
    );
    assert!(waiting.spec_unreviewed);

    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("export const total = 20;\n"));
    fixture.push_happy_diff();
    let result = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        result.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        result.help
    );
    assert!(result.spec_unreviewed);

    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    let decided = fixture
        .engine
        .decide(
            &id,
            Decision::RequestChanges {
                tree,
                comment: "Ajusta la propuesta".to_owned(),
                scope: Scope::Spec,
                skip_review: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(decided.phase, Phase::Drafting);
    assert!(!decided.spec_unreviewed);
    assert!(!decided.redrafted);
    assert!(!decided.diff_fixed);
    assert!(decided.spec_feedback.as_ref().unwrap().after_code);

    push_draft(&fixture, "Tercera", PROPOSAL_3);
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(!done.spec_unreviewed);
    assert_eq!(done.spec_reviews.len(), 4);
    assert!(done.spec_reviews.iter().any(|review| review.round == 2));
    assert_eq!(fixture.runner.requests_for("design").len(), 2);
}

#[tokio::test]
async fn revise_devuelve_el_campo_a_falso() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(&fixture, review_json("Se puede implementar.", vec![])).await;
    let id = run.id.clone();
    request_changes(&fixture, &id, true, "Cambia el nombre").await;
    push_draft(&fixture, "Segunda", PROPOSAL_2);
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        waiting.help
    );
    assert!(waiting.spec_unreviewed);

    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", FakeStep::Reply(text_reply()));
    fixture
        .runner
        .push("implementer", FakeStep::Reply(text_reply()));
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp, "help: {:?}", failed.help);
    assert!(failed.spec_unreviewed);
    assert_eq!(
        failed.help.as_ref().unwrap().resume_phase,
        Phase::Implementing {
            task: 0,
            attempt: 2
        }
    );

    let revised = fixture.engine.revise(&id, "Corrígelo").await.unwrap();
    assert_eq!(revised.phase, Phase::Drafting);
    assert!(!revised.spec_unreviewed);
    assert!(revised.help.is_none());

    push_draft(&fixture, "Tercera", PROPOSAL_3);
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(!done.spec_unreviewed);
    assert_eq!(done.spec_reviews.len(), 4);
    assert!(done.spec_reviews.iter().any(|review| review.round == 2));
    assert_eq!(fixture.runner.requests_for("design").len(), 2);
}

#[tokio::test]
async fn peticion_de_tipo_bug_salta_la_revision_y_luego_se_puede_revisar() {
    let fixture = Fixture::with_config();
    fixture.runner.reply_json(
        "drafter",
        bug_draft_json("Corregir el total", "## Why\n\nEl total queda negativo.\n"),
    );
    fixture.push_happy_reviews();
    let run = fixture.start_bug("El total queda negativo", fixture.project());
    let id = run.id.clone();
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        waiting.help
    );
    assert!(!waiting.spec_unreviewed);
    assert_eq!(waiting.spec_reviews.len(), 2);

    request_changes(&fixture, &id, true, "Cambia el límite").await;
    fixture.runner.reply_json(
        "drafter",
        bug_draft_json(
            "Corregir el total bien",
            "## Why\n\nEl total nunca debe quedar negativo.\n",
        ),
    );
    let skipped = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        skipped.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        skipped.help
    );
    assert!(skipped.spec_unreviewed);
    assert_eq!(
        skipped.change.as_ref().unwrap().title,
        "Corregir el total bien"
    );
    assert_eq!(skipped.spec_reviews.len(), 2);
    assert_eq!(fixture.runner.requests_for("comprehension").len(), 1);
    assert_eq!(fixture.runner.requests_for("design").len(), 1);
    assert!(
        events_text(&fixture.store, &id).contains("Propuesta sin revisar, como pediste"),
        "{}",
        events_text(&fixture.store, &id)
    );

    let requested = review(&fixture, &id).await;
    assert_eq!(requested.phase, Phase::ReviewingSpec);
    assert!(!requested.spec_unreviewed);
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
    let reviewed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        reviewed.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        reviewed.help
    );
    assert!(!reviewed.spec_unreviewed);
    assert_eq!(reviewed.spec_reviews.len(), 4);
    assert_eq!(fixture.runner.requests_for("design").len(), 2);
}

#[tokio::test]
async fn run_json_antiguo_sin_spec_unreviewed_se_lee() {
    let fixture = Fixture::with_config();
    let id = "20261224-101112-a1b2";
    let run_dir = fixture.store.run_dir(id).unwrap();
    fs::create_dir_all(&run_dir).unwrap();
    let literal = r#"{
        "id": "20261224-101112-a1b2",
        "createdAt": "2026-12-24T10:11:12Z",
        "request": "Petición antigua",
        "project": {"repo": "/tmp/proyecto", "baseBranch": "main"},
        "models": {
            "drafter": {"cli": "claude", "model": "claude-opus-5-6"},
            "reviewer": {"cli": "claude", "model": "claude-opus-5-6"},
            "implementer": {"cli": "opencode", "model": "opencode-go/deepseek-v4.1-flash"}
        },
        "phase": {"name": "awaitingSpec"}
    }"#;
    fs::write(run_dir.join("run.json"), literal).unwrap();

    let run = fixture.store.load(id).unwrap();
    assert!(!run.spec_unreviewed);
    let value = serde_json::to_value(&run).unwrap();
    assert!(value.get("specUnreviewed").is_none());
}
