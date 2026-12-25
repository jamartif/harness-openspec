mod common;
use common::*;

use std::fs;
use std::sync::Arc;

use harness_agents::{AgentError, AgentReply, Usage};
use harness_core::{
    dismissed_findings, merge_findings, review, review_agent_diff, review_agent_diff_with_context,
    review_agent_spec, review_agent_spec_with_context, review_design_full_with_context,
    review_with_context, AgentKind, CoreError, Decision, Depth, Finding, FindingRef, Models,
    NewRun, Phase, Review, ReviewKind, ReviewStage, Run, RunAgent, RunKind, Scope, ScopeChoice,
    ScopeDecision, Snapshot,
};
use serde_json::{json, Value};

const SPEC_QUOTE: &str = "El sistema SHALL aplicar una mejora.";
const PROPOSAL_1: &str = "## Why\n\nPrimera propuesta.\n";
const PROPOSAL_2: &str = "## Why\n\nSegunda propuesta corregida.\n";
const PROPOSAL_3: &str = "## Why\n\nTercera propuesta corregida.\n";
const DIFF_QUOTE: &str = "export const total = 20;";
const CODE_INITIAL: &str = "export const total = 20;\n";
const CODE_ADJUST_1: &str = "export const total = 20;\n// ajuste uno\n";
const CODE_ADJUST_2: &str = "export const total = 20;\n// ajuste dos\n";
const CODE_CORRECTION: &str = "export const total = 20;\n// correccion\n";
const DISMISSED_NOTICE: &str = "En descartados.md hay hallazgos de revisiones anteriores que quien pidió el cambio ha decidido que no son un problema. No los repitas, tampoco con otras palabras, ni los menciones en el resumen.";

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

fn agent(id: &str, name: &str, stages: &[ReviewStage]) -> (RunAgent, Snapshot) {
    let snapshot = Snapshot {
        name: name.to_owned(),
        description: String::new(),
        instructions: "Revisa con cuidado.".to_owned(),
        documents: Vec::new(),
    };
    let run_agent = RunAgent {
        id: id.to_owned(),
        name: name.to_owned(),
        kind: AgentKind::Reviewer,
        paths: Vec::new(),
        stages: stages.to_vec(),
        choice: None,
        skills: Vec::new(),
        hash: snapshot.hash(),
    };
    (run_agent, snapshot)
}

fn start_with(fixture: &Fixture, depth: Depth, agents: Vec<(RunAgent, Snapshot)>) -> Run {
    fixture
        .engine
        .start(NewRun {
            request: "Petición".to_owned(),
            project: fixture.project(),
            models: Models::default(),
            kind: RunKind::Change,
            depth,
            skills: Vec::new(),
            agents,
            corrects: None,
        })
        .unwrap()
}

fn scope_json() -> Value {
    json!({
        "goal": "Mejorar el cambio",
        "included": ["Una cosa"],
        "excluded": [],
        "alternatives": [
            {"name": "Simple", "description": "Hacerlo simple", "tradeoffs": "Menos trabajo"}
        ],
        "recommended": 0,
        "questions": []
    })
}

fn spec_finding(blocking: bool, problem: &str) -> Value {
    json!({
        "blocking": blocking,
        "quote": SPEC_QUOTE,
        "problem": problem,
        "suggestion": "Detalla",
    })
}

fn code_finding(blocking: bool, quote: &str, problem: &str) -> Value {
    json!({
        "blocking": blocking,
        "quote": quote,
        "problem": problem,
        "suggestion": "Arregla",
    })
}

fn push_spec_round(fixture: &Fixture, title: &str, proposal: &str, design: Value) {
    fixture.runner.reply_json(
        "drafter",
        draft_json_with_proposal(
            "mejorar-carrito",
            title,
            proposal,
            vec![task_json("Haz la tarea.", "Haz la tarea.", &["src/app.js"])],
        ),
    );
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture.runner.reply_json("design", design);
}

fn push_code_draft(fixture: &Fixture) {
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
}

async fn approve(fixture: &Fixture, id: &str) {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(id, Decision::Approve { tree })
        .await
        .unwrap();
}

async fn request_changes(fixture: &Fixture, id: &str, scope: Scope, comment: &str) -> Run {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(
            id,
            Decision::RequestChanges {
                tree,
                comment: comment.to_owned(),
                scope,
                skip_review: false,
            },
        )
        .await
        .unwrap()
}

fn reviews_of(run: &Run, stage: ReviewStage) -> &[Review] {
    match stage {
        ReviewStage::Spec => &run.spec_reviews,
        ReviewStage::Diff => &run.diff_reviews,
    }
}

fn latest_round(run: &Run, stage: ReviewStage) -> u8 {
    reviews_of(run, stage)
        .iter()
        .map(|review| review.round)
        .max()
        .unwrap()
}

fn latest_finding(run: &Run, stage: ReviewStage, kind: ReviewKind) -> &Finding {
    let round = latest_round(run, stage);
    &reviews_of(run, stage)
        .iter()
        .rev()
        .find(|review| review.round == round && review.kind == kind)
        .unwrap()
        .findings[0]
}

fn finding_ref(finding: &Finding) -> FindingRef {
    FindingRef {
        quote: finding.quote.clone(),
        problem: finding.problem.clone(),
    }
}

fn active_blockers(run: &Run, stage: ReviewStage) -> usize {
    let round = latest_round(run, stage);
    let reviews: Vec<_> = reviews_of(run, stage)
        .iter()
        .filter(|review| review.round == round)
        .collect();
    let keys: Vec<String> = reviews
        .iter()
        .map(|review| {
            format!(
                "{:?}:{}",
                review.kind,
                review.agent.as_deref().unwrap_or("")
            )
        })
        .collect();
    merge_findings(
        keys.iter()
            .map(String::as_str)
            .zip(reviews.iter().map(|review| review.findings.as_slice())),
    )
    .into_iter()
    .filter(|finding| finding.blocking && !finding.dismissed)
    .count()
}

fn last_event(fixture: &Fixture, id: &str) -> String {
    fixture
        .store
        .events(id)
        .unwrap()
        .last()
        .unwrap()
        .message
        .clone()
}

async fn goto_awaiting_spec(fixture: &Fixture, design: Value) -> Run {
    push_spec_round(fixture, "Primera", PROPOSAL_1, design);
    let run = fixture.start("Petición", fixture.project());
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    done
}

async fn goto_awaiting_result(fixture: &Fixture, diff_findings: Vec<Value>) -> Run {
    push_code_draft(fixture);
    let run = fixture.start("Petición", fixture.project());
    let spec = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(spec.phase, Phase::AwaitingSpec, "help: {:?}", spec.help);
    approve(fixture, &run.id).await;
    fixture.runner.push("implementer", edit_step(CODE_INITIAL));
    fixture
        .runner
        .reply_json("diff", review_json("Revisión.", diff_findings));
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    done
}

#[tokio::test]
async fn descartar_bloqueante_de_la_propuesta_lo_conserva_y_no_cambia_el_arbol() {
    let fixture = Fixture::with_config();
    push_spec_round(
        &fixture,
        "Primera",
        PROPOSAL_1,
        review_json(
            "Hay un bloqueante.",
            vec![spec_finding(true, "Falta precisión")],
        ),
    );
    push_spec_round(
        &fixture,
        "Segunda",
        PROPOSAL_2,
        review_json("Sigue pendiente.", vec![]),
    );
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(active_blockers(&done, ReviewStage::Spec), 1);
    let target = finding_ref(latest_finding(&done, ReviewStage::Spec, ReviewKind::Design));
    let tree = fixture.engine.approval_tree(&id).await.unwrap();

    let dismissed = fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &[target], true)
        .await
        .unwrap();
    assert_eq!(dismissed.phase, Phase::AwaitingSpec);
    let latest = latest_finding(&dismissed, ReviewStage::Spec, ReviewKind::Design);
    assert!(latest.dismissed);
    assert!(latest.blocking, "se conserva el hallazgo como descartado");
    assert_eq!(active_blockers(&dismissed, ReviewStage::Spec), 0);
    assert_eq!(last_event(&fixture, &id), "Hallazgo descartado");
    assert_eq!(fixture.store.load(&id).unwrap(), dismissed);
    assert_eq!(
        fixture.engine.approval_tree(&id).await.unwrap(),
        tree,
        "lo que se aprueba no cambia"
    );
    let stored = fs::read_to_string(fixture.store.run_dir(&id).unwrap().join("run.json")).unwrap();
    assert!(stored.contains("\"dismissed\": true"));
}

#[tokio::test]
async fn descartar_bloqueante_del_codigo_lo_conserva_y_no_cambia_el_arbol() {
    let fixture = Fixture::with_config();
    push_code_draft(&fixture);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let spec = advance_ok(&fixture.engine, &id).await;
    assert_eq!(spec.phase, Phase::AwaitingSpec, "help: {:?}", spec.help);
    approve(&fixture, &id).await;
    fixture.runner.push("implementer", edit_step(CODE_INITIAL));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Bloqueante.",
            vec![code_finding(true, DIFF_QUOTE, "Problema grave")],
        ),
    );
    fixture
        .runner
        .push("implementer", edit_step(CODE_CORRECTION));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Sigue bloqueante.",
            vec![code_finding(true, DIFF_QUOTE, "Problema grave")],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(active_blockers(&done, ReviewStage::Diff), 1);
    let target = finding_ref(latest_finding(&done, ReviewStage::Diff, ReviewKind::Diff));
    let tree = fixture.engine.approval_tree(&id).await.unwrap();

    let dismissed = fixture
        .engine
        .dismiss(&id, ReviewStage::Diff, &[target], true)
        .await
        .unwrap();
    assert_eq!(dismissed.phase, Phase::AwaitingResult);
    let latest = latest_finding(&dismissed, ReviewStage::Diff, ReviewKind::Diff);
    assert!(latest.dismissed);
    assert!(latest.blocking);
    assert_eq!(active_blockers(&dismissed, ReviewStage::Diff), 0);
    assert_eq!(last_event(&fixture, &id), "Hallazgo descartado");
    assert_eq!(fixture.engine.approval_tree(&id).await.unwrap(), tree);
}

#[tokio::test]
async fn se_repite_en_otra_ronda_en_la_propuesta() {
    let fixture = Fixture::with_config();
    push_spec_round(
        &fixture,
        "Primera",
        PROPOSAL_1,
        review_json(
            "Hay un bloqueante.",
            vec![spec_finding(true, "Falta precisión")],
        ),
    );
    push_spec_round(
        &fixture,
        "Segunda",
        PROPOSAL_2,
        review_json("Sigue pendiente.", vec![]),
    );
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let target = finding_ref(latest_finding(&done, ReviewStage::Spec, ReviewKind::Design));
    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &[target], true)
        .await
        .unwrap();

    request_changes(&fixture, &id, Scope::Spec, "Cambia la propuesta").await;
    push_spec_round(
        &fixture,
        "Tercera",
        PROPOSAL_3,
        review_json("Lo repito.", vec![spec_finding(true, "Falta precisión")]),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let repeated = latest_finding(&done, ReviewStage::Spec, ReviewKind::Design);
    assert!(repeated.dismissed);
    assert!(repeated.blocking);
    let anteriores = fs::read_to_string(
        fixture
            .store
            .reviews_dir(&id)
            .unwrap()
            .join("3-design/anteriores.md"),
    )
    .unwrap();
    assert!(!anteriores.contains("Falta precisión"), "{anteriores}");
}

#[tokio::test]
async fn se_repite_en_otra_ronda_en_el_codigo() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_result(
        &fixture,
        vec![code_finding(false, DIFF_QUOTE, "Problema menor")],
    )
    .await;
    let id = run.id.clone();
    let target = finding_ref(latest_finding(&run, ReviewStage::Diff, ReviewKind::Diff));
    fixture
        .engine
        .dismiss(&id, ReviewStage::Diff, &[target], true)
        .await
        .unwrap();
    request_changes(&fixture, &id, Scope::Code, "Ajusta el código").await;
    fixture.runner.push("implementer", edit_step(CODE_ADJUST_1));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Lo repito.",
            vec![code_finding(false, DIFF_QUOTE, "Problema menor")],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let repeated = latest_finding(&done, ReviewStage::Diff, ReviewKind::Diff);
    assert!(repeated.dismissed);
    assert!(!repeated.blocking);
    assert_eq!(done.change.as_ref().unwrap().tasks.len(), 2);
}

#[tokio::test]
async fn un_aviso_menor_vuelve_como_bloqueante_en_la_propuesta() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(
        &fixture,
        review_json(
            "Un aviso menor.",
            vec![spec_finding(false, "Problema menor")],
        ),
    )
    .await;
    let id = run.id.clone();
    let target = finding_ref(latest_finding(&run, ReviewStage::Spec, ReviewKind::Design));
    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &[target], true)
        .await
        .unwrap();
    request_changes(&fixture, &id, Scope::Spec, "Cambia la propuesta").await;
    push_spec_round(
        &fixture,
        "Segunda",
        PROPOSAL_2,
        review_json("Ahora bloquea.", vec![spec_finding(true, "Problema menor")]),
    );
    push_spec_round(
        &fixture,
        "Tercera",
        PROPOSAL_3,
        review_json("Sigue bloqueando.", vec![]),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let round2 = done
        .spec_reviews
        .iter()
        .find(|review| review.round == 2 && review.kind == ReviewKind::Design)
        .unwrap();
    assert!(!round2.findings[0].dismissed);
    assert!(round2.findings[0].blocking);
    let round3 = done
        .spec_reviews
        .iter()
        .find(|review| review.round == 3 && review.kind == ReviewKind::Design)
        .unwrap();
    assert!(!round3.findings[0].dismissed);
    assert!(round3.findings[0].blocking);
}

#[tokio::test]
async fn un_aviso_menor_vuelve_como_bloqueante_en_el_codigo() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_result(
        &fixture,
        vec![code_finding(false, DIFF_QUOTE, "Problema menor")],
    )
    .await;
    let id = run.id.clone();
    let target = finding_ref(latest_finding(&run, ReviewStage::Diff, ReviewKind::Diff));
    fixture
        .engine
        .dismiss(&id, ReviewStage::Diff, &[target], true)
        .await
        .unwrap();
    request_changes(&fixture, &id, Scope::Code, "Ajusta el código").await;
    fixture.runner.push("implementer", edit_step(CODE_ADJUST_1));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Ahora bloquea.",
            vec![code_finding(true, DIFF_QUOTE, "Problema menor")],
        ),
    );
    fixture.runner.push("implementer", edit_step(CODE_ADJUST_2));
    fixture
        .runner
        .reply_json("diff", review_json("Bien.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let round2 = done
        .diff_reviews
        .iter()
        .find(|review| review.round == 2 && review.kind == ReviewKind::Diff)
        .unwrap();
    assert!(!round2.findings[0].dismissed);
    assert!(round2.findings[0].blocking);
    let tasks = &done.change.as_ref().unwrap().tasks;
    assert_eq!(tasks.len(), 3);
    assert_eq!(tasks[2].title, "Corregir la revisión");
    assert!(tasks[2].instructions.contains(DIFF_QUOTE));
}

#[tokio::test]
async fn deshacer_en_la_propuesta_vuelve_a_contar_y_no_se_descarta_solo() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(
        &fixture,
        review_json(
            "Un aviso menor.",
            vec![spec_finding(false, "Problema menor")],
        ),
    )
    .await;
    let id = run.id.clone();
    let target = finding_ref(latest_finding(&run, ReviewStage::Spec, ReviewKind::Design));
    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, std::slice::from_ref(&target), true)
        .await
        .unwrap();
    request_changes(&fixture, &id, Scope::Spec, "Cambia la propuesta").await;
    push_spec_round(
        &fixture,
        "Segunda",
        PROPOSAL_2,
        review_json("Lo repito.", vec![spec_finding(false, "Problema menor")]),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(done
        .spec_reviews
        .iter()
        .filter(|review| review.kind == ReviewKind::Design)
        .all(|review| review.findings[0].dismissed));

    let undone = fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &[target], false)
        .await
        .unwrap();
    assert!(undone
        .spec_reviews
        .iter()
        .filter(|review| review.kind == ReviewKind::Design)
        .all(|review| !review.findings[0].dismissed));
    assert_eq!(last_event(&fixture, &id), "Hallazgo recuperado");
    assert_eq!(
        dismissed_findings(
            undone
                .spec_reviews
                .iter()
                .flat_map(|review| &review.findings)
        )
        .len(),
        0
    );

    request_changes(&fixture, &id, Scope::Spec, "Otra vez").await;
    push_spec_round(
        &fixture,
        "Tercera",
        PROPOSAL_3,
        review_json("Lo repito.", vec![spec_finding(false, "Problema menor")]),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let round3 = done
        .spec_reviews
        .iter()
        .find(|review| review.round == 3 && review.kind == ReviewKind::Design)
        .unwrap();
    assert!(!round3.findings[0].dismissed);
}

#[tokio::test]
async fn deshacer_en_el_codigo_vuelve_a_contar_y_no_se_descarta_solo() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_result(
        &fixture,
        vec![code_finding(false, DIFF_QUOTE, "Problema menor")],
    )
    .await;
    let id = run.id.clone();
    let target = finding_ref(latest_finding(&run, ReviewStage::Diff, ReviewKind::Diff));
    fixture
        .engine
        .dismiss(&id, ReviewStage::Diff, std::slice::from_ref(&target), true)
        .await
        .unwrap();
    request_changes(&fixture, &id, Scope::Code, "Ajusta el código").await;
    fixture.runner.push("implementer", edit_step(CODE_ADJUST_1));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Lo repito.",
            vec![code_finding(false, DIFF_QUOTE, "Problema menor")],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert!(done
        .diff_reviews
        .iter()
        .filter(|review| review.kind == ReviewKind::Diff)
        .all(|review| review.findings[0].dismissed));

    let undone = fixture
        .engine
        .dismiss(&id, ReviewStage::Diff, &[target], false)
        .await
        .unwrap();
    assert!(undone
        .diff_reviews
        .iter()
        .filter(|review| review.kind == ReviewKind::Diff)
        .all(|review| !review.findings[0].dismissed));
    assert_eq!(last_event(&fixture, &id), "Hallazgo recuperado");

    request_changes(&fixture, &id, Scope::Code, "Ajusta otra vez").await;
    fixture.runner.push("implementer", edit_step(CODE_ADJUST_2));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Lo repito.",
            vec![code_finding(false, DIFF_QUOTE, "Problema menor")],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let round3 = done
        .diff_reviews
        .iter()
        .find(|review| review.round == 3 && review.kind == ReviewKind::Diff)
        .unwrap();
    assert!(!round3.findings[0].dismissed);
}

#[tokio::test]
async fn descartar_fuera_de_una_decision_no_modifica_nada() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let reference = FindingRef {
        quote: SPEC_QUOTE.to_owned(),
        problem: "Falta precisión".to_owned(),
    };
    let before = fixture.store.load(&id).unwrap();
    assert!(matches!(
        fixture
            .engine
            .dismiss(
                &id,
                ReviewStage::Spec,
                std::slice::from_ref(&reference),
                true
            )
            .await,
        Err(CoreError::WrongPhase)
    ));
    assert_eq!(fixture.store.load(&id).unwrap(), before);
    assert!(fixture.store.events(&id).unwrap().is_empty());

    let running = goto_awaiting_spec(
        &fixture,
        review_json(
            "Un aviso menor.",
            vec![spec_finding(false, "Problema menor")],
        ),
    )
    .await;
    let id = running.id.clone();
    let before = fixture.store.load(&id).unwrap();
    let events_before = fixture.store.events(&id).unwrap().len();
    assert!(matches!(
        fixture
            .engine
            .dismiss(
                &id,
                ReviewStage::Diff,
                std::slice::from_ref(&reference),
                true
            )
            .await,
        Err(CoreError::WrongPhase)
    ));
    assert_eq!(fixture.store.load(&id).unwrap(), before);
    assert!(matches!(
        fixture
            .engine
            .dismiss(&id, ReviewStage::Spec, &[], true)
            .await,
        Err(CoreError::NotFound(_))
    ));
    let invalid = FindingRef {
        quote: SPEC_QUOTE.to_owned(),
        problem: "No existe".to_owned(),
    };
    assert!(matches!(
        fixture
            .engine
            .dismiss(&id, ReviewStage::Spec, std::slice::from_ref(&invalid), true)
            .await,
        Err(CoreError::NotFound(_))
    ));
    let valid = finding_ref(latest_finding(
        &running,
        ReviewStage::Spec,
        ReviewKind::Design,
    ));
    assert!(matches!(
        fixture
            .engine
            .dismiss(&id, ReviewStage::Spec, &[valid, invalid], true)
            .await,
        Err(CoreError::NotFound(_))
    ));
    assert_eq!(fixture.store.load(&id).unwrap(), before);
    assert_eq!(fixture.store.events(&id).unwrap().len(), events_before);

    let lock = fixture.store.lock(&id).unwrap();
    assert!(matches!(
        fixture
            .engine
            .dismiss(&id, ReviewStage::Spec, &[reference], true)
            .await,
        Err(CoreError::Busy)
    ));
    drop(lock);
    assert_eq!(fixture.store.load(&id).unwrap(), before);
}

#[tokio::test]
async fn descartar_fuera_de_una_decision_en_el_codigo_no_modifica_nada() {
    let fixture = Fixture::with_config();
    push_code_draft(&fixture);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let spec = advance_ok(&fixture.engine, &id).await;
    assert_eq!(spec.phase, Phase::AwaitingSpec, "help: {:?}", spec.help);
    approve(&fixture, &id).await;
    let before = fixture.store.load(&id).unwrap();
    let reference = FindingRef {
        quote: DIFF_QUOTE.to_owned(),
        problem: "Problema menor".to_owned(),
    };
    assert!(matches!(
        fixture
            .engine
            .dismiss(
                &id,
                ReviewStage::Diff,
                std::slice::from_ref(&reference),
                true
            )
            .await,
        Err(CoreError::WrongPhase)
    ));
    assert_eq!(fixture.store.load(&id).unwrap(), before);

    fixture.runner.push("implementer", edit_step(CODE_INITIAL));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Un aviso menor.",
            vec![code_finding(false, DIFF_QUOTE, "Problema menor")],
        ),
    );
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        awaiting.help
    );
    let before = fixture.store.load(&id).unwrap();
    assert!(matches!(
        fixture
            .engine
            .dismiss(&id, ReviewStage::Spec, &[reference], true)
            .await,
        Err(CoreError::WrongPhase)
    ));
    assert_eq!(fixture.store.load(&id).unwrap(), before);
}

#[tokio::test]
async fn eventos_de_descartar_y_recuperar_indican_cantidad() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(
        &fixture,
        review_json(
            "Dos avisos.",
            vec![
                spec_finding(false, "Problema uno"),
                spec_finding(false, "Problema dos"),
            ],
        ),
    )
    .await;
    let id = run.id.clone();
    let design = run
        .spec_reviews
        .iter()
        .find(|review| review.kind == ReviewKind::Design)
        .unwrap();
    let refs: Vec<FindingRef> = design.findings.iter().map(finding_ref).collect();

    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &refs, true)
        .await
        .unwrap();
    assert_eq!(last_event(&fixture, &id), "Hallazgos descartados: 2");
    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &refs, false)
        .await
        .unwrap();
    assert_eq!(last_event(&fixture, &id), "Hallazgos recuperados: 2");
    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &refs[..1], true)
        .await
        .unwrap();
    assert_eq!(last_event(&fixture, &id), "Hallazgo descartado");
    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &refs[..1], false)
        .await
        .unwrap();
    assert_eq!(last_event(&fixture, &id), "Hallazgo recuperado");
}

#[tokio::test]
async fn sin_descartados_encargos_y_carpetas_no_cambian() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(&fixture, review_json("Se puede implementar.", vec![])).await;
    let id = run.id.clone();
    assert_eq!(
        fixture.runner.requests_for("comprehension")[0].prompt,
        review(ReviewKind::Comprehension).unwrap()
    );
    assert_eq!(
        fixture.runner.requests_for("design")[0].prompt,
        review(ReviewKind::Design).unwrap()
    );
    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    for folder in ["1-comprehension", "1-design"] {
        let files = list_files(&reviews_root.join(folder));
        assert!(!files.contains(&"descartados.md".to_owned()), "{files:?}");
    }
    assert!(fixture
        .runner
        .requests()
        .iter()
        .all(|request| !request.prompt.contains(DISMISSED_NOTICE)));

    approve(&fixture, &id).await;
    fixture.runner.push("implementer", edit_step(CODE_INITIAL));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(
        fixture.runner.requests_for("diff")[0].prompt,
        review(ReviewKind::Diff).unwrap()
    );
    let files = list_files(&reviews_root.join("1-diff"));
    assert!(!files.contains(&"descartados.md".to_owned()), "{files:?}");
}

#[tokio::test]
async fn todos_los_revisores_de_la_etapa_reciben_descartados_y_la_otra_no() {
    let fixture = Fixture::with_config();
    let (run_agent, snapshot) = agent(
        "revisor",
        "Revisor",
        &[ReviewStage::Spec, ReviewStage::Diff],
    );
    push_spec_round(
        &fixture,
        "Primera",
        PROPOSAL_1,
        review_json("Un aviso.", vec![spec_finding(false, "Problema uno")]),
    );
    fixture
        .runner
        .reply_json("simplicity", review_json("Simple.", vec![]));
    fixture
        .runner
        .reply_json("readiness", review_json("Listo.", vec![]));
    fixture
        .runner
        .reply_json("agent-spec-1", review_json("Bien.", vec![]));
    fixture.runner.reply_json("scope", scope_json());
    let run = start_with(&fixture, Depth::Full, vec![(run_agent, snapshot)]);
    let id = run.id.clone();
    let scoping = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        scoping.phase,
        Phase::AwaitingScope,
        "help: {:?}",
        scoping.help
    );
    fixture
        .engine
        .decide_scope(
            &id,
            ScopeChoice::Approve {
                revision: 1,
                decision: ScopeDecision {
                    alternative: 0,
                    answers: Vec::new(),
                    comment: String::new(),
                },
            },
        )
        .await
        .unwrap();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let target = finding_ref(latest_finding(&done, ReviewStage::Spec, ReviewKind::Design));
    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    for folder in [
        "1-comprehension",
        "1-simplicity",
        "1-design",
        "1-readiness",
        "1-agente-1",
    ] {
        let files = list_files(&reviews_root.join(folder));
        assert!(
            !files.contains(&"descartados.md".to_owned()),
            "{folder}: {files:?}"
        );
    }
    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &[target], true)
        .await
        .unwrap();

    request_changes(&fixture, &id, Scope::Spec, "Cambia la propuesta").await;
    push_spec_round(
        &fixture,
        "Segunda",
        PROPOSAL_2,
        review_json("Bien.", vec![]),
    );
    fixture
        .runner
        .reply_json("simplicity", review_json("Simple.", vec![]));
    fixture
        .runner
        .reply_json("readiness", review_json("Listo.", vec![]));
    fixture
        .runner
        .reply_json("agent-spec-1", review_json("Bien.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    for folder in [
        "2-comprehension",
        "2-simplicity",
        "2-design",
        "2-readiness",
        "2-agente-1",
    ] {
        let files = list_files(&reviews_root.join(folder));
        assert!(
            files.contains(&"descartados.md".to_owned()),
            "{folder}: {files:?}"
        );
    }
    let markdown = fs::read_to_string(reviews_root.join("2-design/descartados.md")).unwrap();
    assert!(
        markdown.starts_with("# Hallazgos descartados\n"),
        "{markdown}"
    );
    assert!(
        markdown.contains("Cita: «El sistema SHALL aplicar una mejora.»"),
        "{markdown}"
    );
    assert!(markdown.contains("Problema uno"), "{markdown}");
    assert!(markdown.contains("Sugerencia: Detalla"), "{markdown}");
    assert!(!markdown.contains("Bloqueante"), "{markdown}");
    assert!(!markdown.contains("## 1"), "{markdown}");
    assert!(list_files(&reviews_root.join("2-design")).contains(&"anteriores.md".to_owned()));

    for (function, expected) in [
        (
            "comprehension",
            review_with_context(ReviewKind::Comprehension, false, true).unwrap(),
        ),
        (
            "simplicity",
            review_with_context(ReviewKind::Simplicity, false, true).unwrap(),
        ),
        (
            "design",
            review_design_full_with_context(true, true).unwrap(),
        ),
        (
            "readiness",
            review_with_context(ReviewKind::Readiness, false, true).unwrap(),
        ),
        (
            "agent-spec-1",
            review_agent_spec_with_context(true).unwrap(),
        ),
    ] {
        let requests = fixture.runner.requests_for(function);
        assert_eq!(requests.len(), 2, "{function}");
        assert!(!requests[0].prompt.contains(DISMISSED_NOTICE), "{function}");
        if function.starts_with("agent-") {
            assert!(
                requests[1].prompt.starts_with(&expected),
                "{function}: {}",
                requests[1].prompt
            );
        } else {
            assert_eq!(requests[1].prompt, expected, "{function}");
        }
    }
    assert!(fixture.runner.requests_for("agent-spec-1")[0]
        .prompt
        .starts_with(&review_agent_spec().unwrap()));

    approve(&fixture, &id).await;
    fixture.runner.push("implementer", edit_step(CODE_INITIAL));
    fixture.push_happy_diff();
    fixture
        .runner
        .reply_json("agent-diff-1", review_json("Bien.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    for folder in ["1-diff", "1-diff-agente-1"] {
        let files = list_files(&reviews_root.join(folder));
        assert!(
            !files.contains(&"descartados.md".to_owned()),
            "{folder}: {files:?}"
        );
    }
    assert_eq!(
        fixture.runner.requests_for("diff")[0].prompt,
        review(ReviewKind::Diff).unwrap()
    );
    assert!(fixture.runner.requests_for("agent-diff-1")[0]
        .prompt
        .starts_with(&review_agent_diff().unwrap()));
}

#[tokio::test]
async fn descartados_del_diff_solo_van_a_sus_revisores() {
    let fixture = Fixture::with_config();
    let (run_agent, snapshot) = agent("revisor-diff", "Seguro", &[ReviewStage::Diff]);
    push_code_draft(&fixture);
    let run = start_with(&fixture, Depth::Quick, vec![(run_agent, snapshot)]);
    let id = run.id.clone();
    let spec = advance_ok(&fixture.engine, &id).await;
    assert_eq!(spec.phase, Phase::AwaitingSpec, "help: {:?}", spec.help);
    approve(&fixture, &id).await;
    fixture.runner.push("implementer", edit_step(CODE_INITIAL));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Un aviso.",
            vec![code_finding(false, DIFF_QUOTE, "Problema menor")],
        ),
    );
    fixture
        .runner
        .reply_json("agent-diff-1", review_json("Bien.", vec![]));
    let run = advance_ok(&fixture.engine, &id).await;
    assert_eq!(run.phase, Phase::AwaitingResult, "help: {:?}", run.help);
    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    let target = finding_ref(latest_finding(&run, ReviewStage::Diff, ReviewKind::Diff));
    fixture
        .engine
        .dismiss(&id, ReviewStage::Diff, &[target], true)
        .await
        .unwrap();

    request_changes(&fixture, &id, Scope::Code, "Ajusta el código").await;
    fixture.runner.push("implementer", edit_step(CODE_ADJUST_1));
    fixture
        .runner
        .reply_json("diff", review_json("Bien.", vec![]));
    fixture
        .runner
        .reply_json("agent-diff-1", review_json("Bien.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    for folder in ["2-diff", "2-diff-agente-1"] {
        let files = list_files(&reviews_root.join(folder));
        assert!(
            files.contains(&"descartados.md".to_owned()),
            "{folder}: {files:?}"
        );
    }
    assert!(
        fs::read_to_string(reviews_root.join("2-diff/descartados.md"))
            .unwrap()
            .contains("Problema menor")
    );
    for folder in ["1-comprehension", "1-design", "1-diff", "1-diff-agente-1"] {
        let files = list_files(&reviews_root.join(folder));
        assert!(
            !files.contains(&"descartados.md".to_owned()),
            "{folder}: {files:?}"
        );
    }
    assert_eq!(
        fixture.runner.requests_for("diff")[1].prompt,
        review_with_context(ReviewKind::Diff, false, true).unwrap()
    );
    assert!(fixture.runner.requests_for("agent-diff-1")[1]
        .prompt
        .starts_with(&review_agent_diff_with_context(true).unwrap()));
    assert!(fixture.runner.requests_for("agent-diff-1")[1]
        .prompt
        .contains(DISMISSED_NOTICE));
}

#[tokio::test]
async fn cita_solo_en_descartados_no_vale_en_la_propuesta() {
    let fixture = Fixture::with_config();
    let old_proposal = "## Why\n\nLa propuesta vieja dice TEXTO-VIEJO-DE-LA-PROPUESTA y más.\n";
    push_spec_round(
        &fixture,
        "Primera",
        old_proposal,
        review_json(
            "Un aviso.",
            vec![json!({
                "blocking": false,
                "quote": "TEXTO-VIEJO-DE-LA-PROPUESTA",
                "problem": "Comportamiento viejo",
                "suggestion": "Cambia",
            })],
        ),
    );
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let target = finding_ref(latest_finding(&done, ReviewStage::Spec, ReviewKind::Design));
    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &[target], true)
        .await
        .unwrap();

    request_changes(&fixture, &id, Scope::Spec, "Reescribe la propuesta").await;
    let new_proposal = format!(
        "## Why\n\n{}\n",
        "La propuesta nueva lo explica todo de otra manera. ".repeat(200)
    );
    push_spec_round(
        &fixture,
        "Segunda",
        &new_proposal,
        review_json(
            "Cita vieja.",
            vec![json!({
                "blocking": true,
                "quote": "TEXTO-VIEJO-DE-LA-PROPUESTA",
                "problem": "Rompe interfaz",
                "suggestion": "Arregla",
            })],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let finding = latest_finding(&done, ReviewStage::Spec, ReviewKind::Design);
    assert!(!finding.blocking, "cita que solo está en descartados.md");
    assert!(!finding.dismissed);
    let folder = fixture.store.reviews_dir(&id).unwrap().join("2-design");
    let files = list_files(&folder);
    assert!(files.contains(&"descartados.md".to_owned()), "{files:?}");
    assert!(!files.contains(&"anteriores.md".to_owned()), "{files:?}");
    assert!(!files.contains(&"cambios.diff".to_owned()), "{files:?}");
    assert!(fs::read_to_string(folder.join("descartados.md"))
        .unwrap()
        .contains("TEXTO-VIEJO-DE-LA-PROPUESTA"));
    let proposal = fs::read_to_string(folder.join("proposal.md")).unwrap();
    assert!(!proposal.contains("TEXTO-VIEJO-DE-LA-PROPUESTA"));
}

#[tokio::test]
async fn cita_solo_en_descartados_no_vale_en_el_codigo() {
    let fixture = Fixture::with_config();
    push_code_draft(&fixture);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let spec = advance_ok(&fixture.engine, &id).await;
    assert_eq!(spec.phase, Phase::AwaitingSpec, "help: {:?}", spec.help);
    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step("export const total = 20;\n// MARCA-INTERMEDIA\n"),
    );
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Un aviso.",
            vec![code_finding(
                false,
                "// MARCA-INTERMEDIA",
                "Comportamiento viejo",
            )],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let target = finding_ref(latest_finding(&done, ReviewStage::Diff, ReviewKind::Diff));
    fixture
        .engine
        .dismiss(&id, ReviewStage::Diff, &[target], true)
        .await
        .unwrap();

    request_changes(&fixture, &id, Scope::Code, "Cambia el código").await;
    fixture.runner.push("implementer", edit_step(CODE_ADJUST_1));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Cita vieja.",
            vec![code_finding(true, "// MARCA-INTERMEDIA", "Rompe interfaz")],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let finding = latest_finding(&done, ReviewStage::Diff, ReviewKind::Diff);
    assert!(!finding.blocking);
    assert!(!finding.dismissed);
    assert_eq!(
        done.change
            .as_ref()
            .unwrap()
            .tasks
            .iter()
            .filter(|task| task.title == "Corregir la revisión")
            .count(),
        0
    );
    let folder = fixture.store.reviews_dir(&id).unwrap().join("2-diff");
    let files = list_files(&folder);
    assert!(files.contains(&"descartados.md".to_owned()), "{files:?}");
    let descartados = fs::read_to_string(folder.join("descartados.md")).unwrap();
    assert!(descartados.contains("// MARCA-INTERMEDIA"), "{descartados}");
    let code = fs::read_to_string(folder.join("codigo/src/app.js")).unwrap();
    assert!(!code.contains("MARCA-INTERMEDIA"), "{code}");
    let cambios = fs::read_to_string(folder.join("cambios.diff")).unwrap();
    assert!(!cambios.contains("MARCA-INTERMEDIA"), "{cambios}");
}

#[tokio::test]
async fn seguimiento_numera_sin_descartados_y_no_los_conserva_ni_resuelve() {
    let fixture = Fixture::with_config();
    let run = goto_awaiting_spec(
        &fixture,
        review_json(
            "Dos avisos.",
            vec![
                spec_finding(false, "Problema uno"),
                json!({
                    "blocking": false,
                    "quote": "Primera propuesta.",
                    "problem": "Problema dos",
                    "suggestion": "Detalla",
                }),
            ],
        ),
    )
    .await;
    let id = run.id.clone();
    let design = run
        .spec_reviews
        .iter()
        .find(|review| review.kind == ReviewKind::Design)
        .unwrap();
    let target = FindingRef {
        quote: SPEC_QUOTE.to_owned(),
        problem: "Problema uno".to_owned(),
    };
    assert_eq!(finding_ref(&design.findings[0]), target);
    fixture
        .engine
        .dismiss(&id, ReviewStage::Spec, &[target], true)
        .await
        .unwrap();

    request_changes(&fixture, &id, Scope::Spec, "Cambia la propuesta").await;
    let mut second = review_json("Resuelto.", vec![]);
    second["previous"] = json!([
        {"number": 1, "resolved": true, "note": "Ya está."}
    ]);
    push_spec_round(
        &fixture,
        "Segunda",
        "## Why\n\nPrimera propuesta.\n\nAjuste.\n",
        second,
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let round2 = done
        .spec_reviews
        .iter()
        .find(|review| review.round == 2 && review.kind == ReviewKind::Design)
        .unwrap();
    assert!(round2.findings.is_empty());
    assert_eq!(round2.resolved.len(), 1);
    assert_eq!(round2.resolved[0].problem, "Problema dos");
    let folder = fixture.store.reviews_dir(&id).unwrap().join("2-design");
    let anteriores = fs::read_to_string(folder.join("anteriores.md")).unwrap();
    assert!(anteriores.contains("## 1. No bloqueante"), "{anteriores}");
    assert!(anteriores.contains("Problema dos"), "{anteriores}");
    assert!(!anteriores.contains("Problema uno"), "{anteriores}");
    let descartados = fs::read_to_string(folder.join("descartados.md")).unwrap();
    assert!(descartados.contains("Problema uno"), "{descartados}");
    assert!(!descartados.contains("Problema dos"), "{descartados}");
}
