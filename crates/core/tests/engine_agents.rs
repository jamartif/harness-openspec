mod common;
use common::*;

use std::fs;

use harness_agents::{AgentError, AgentReply, ExecCli, ModelChoice, Usage};
use harness_core::{
    draft_with_scope, format_base, review_agent_diff, review_agent_spec, usage_report, AgentKind,
    AgentOverride, Check, CoreError, Decision, Depth, Models, NewRun, Origin, OriginKind, Phase,
    ProjectConfig, ReviewKind, ReviewStage, Role, Run, RunAgent, RunKind, RunSkill, Snapshot,
};
use serde_json::{json, Value};

const ROTO: &str = "export const total = roto;\n";
const BIEN: &str = "export const total = 20;\n// cambio revisado\n";
const BIEN_CORREGIDO: &str = "export const total = 20;\n// corregido\n";
const FIX_FILE: &str = "export const total = 0; // FIXED\n";
const TEST_FILE: &str = "// test nuevo\nassert_falla_el_total();\n";
const HAPPY_CHECK: &str = "if [ ! -f tests/bug.test.js ]; then exit 0; fi; if grep -q FIXED src/app.js; then exit 0; fi; echo FALLO-BUG-ESPERADO; exit 1";

fn origin() -> Origin {
    Origin {
        kind: OriginKind::Own,
        label: "Tuya".to_owned(),
    }
}

fn model(cli: ExecCli, name: &str) -> ModelChoice {
    ModelChoice {
        cli,
        model: name.to_owned(),
        effort: None,
    }
}

fn skill(id: &str, name: &str, roles: Vec<Role>, instructions: &str) -> (RunSkill, Snapshot) {
    let snapshot = Snapshot {
        name: name.to_owned(),
        description: "Descripción".to_owned(),
        instructions: instructions.to_owned(),
        documents: Vec::new(),
    };
    let run_skill = RunSkill {
        id: id.to_owned(),
        name: name.to_owned(),
        origin: origin(),
        hash: snapshot.hash(),
        roles,
        include_documents: false,
    };
    (run_skill, snapshot)
}

#[allow(clippy::too_many_arguments)]
fn agent(
    id: &str,
    name: &str,
    kind: AgentKind,
    paths: &[&str],
    stages: &[ReviewStage],
    choice: Option<ModelChoice>,
    skills: &[&str],
    instructions: &str,
) -> (RunAgent, Snapshot) {
    let snapshot = Snapshot {
        name: name.to_owned(),
        description: String::new(),
        instructions: instructions.to_owned(),
        documents: Vec::new(),
    };
    let run_agent = RunAgent {
        id: id.to_owned(),
        name: name.to_owned(),
        kind,
        paths: paths.iter().map(|path| (*path).to_owned()).collect(),
        stages: stages.to_vec(),
        choice,
        skills: skills.iter().map(|skill| (*skill).to_owned()).collect(),
        hash: snapshot.hash(),
    };
    (run_agent, snapshot)
}

#[allow(clippy::too_many_arguments)]
fn start(
    fixture: &Fixture,
    project: ProjectConfig,
    models: Models,
    kind: RunKind,
    depth: Depth,
    skills: Vec<(RunSkill, Snapshot)>,
    agents: Vec<(RunAgent, Snapshot)>,
) -> Run {
    fixture
        .engine
        .start(NewRun {
            request: "Petición".to_owned(),
            project,
            models,
            kind,
            depth,
            skills,
            agents,
            corrects: None,
        })
        .unwrap()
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
        action: std::sync::Arc::new(move |req| write_file(&req.cwd, rel, content)),
        reply: text_reply(),
    }
}

async fn approve(fixture: &Fixture, id: &str) {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(id, Decision::Approve { tree })
        .await
        .unwrap();
}

fn project_with_check(fixture: &Fixture) -> ProjectConfig {
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "sin-roto".to_owned(),
        command: "! grep -q roto src/app.js".to_owned(),
        fix: None,
    }];
    project
}

fn scope_json(goal: &str) -> Value {
    json!({
        "goal": goal,
        "included": ["Una cosa"],
        "excluded": [],
        "alternatives": [
            {"name": "Simple", "description": "Hacerlo simple", "tradeoffs": "Menos trabajo"}
        ],
        "recommended": 0,
        "questions": []
    })
}

fn bug_draft() -> Value {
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
            "cause": "src/app.js resta sin límite"
        },
        "reproduction": {
            "checks": ["tests"],
            "instructions": "Añade tests/bug.test.js con un test que falla.",
            "files": ["tests/bug.test.js"]
        },
        "noReproductionReason": null
    })
}

fn push_happy_spec(fixture: &Fixture) {
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
}

#[tokio::test]
async fn reparte_tareas_entre_agente_e_implementador_con_sus_modelos() {
    let fixture = Fixture::with_config();
    let agent_model = model(ExecCli::Claude, "agente-interfaz");
    let (run_agent, snapshot) = agent(
        "ui-agent",
        "Interfaz",
        AgentKind::Implementer,
        &["ui/"],
        &[],
        Some(agent_model.clone()),
        &[],
        "HACES INTERFAZ CON CUIDADO",
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![
                task_json("Interfaz", "Cambia ui.", &["ui/App.svelte"]),
                task_json("Lógica", "Cambia lógica.", &["src/app.js"]),
            ],
        ),
    );
    push_happy_spec(&fixture);
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    let tasks = &awaiting.change.as_ref().unwrap().tasks;
    assert_eq!(tasks[0].agent.as_deref(), Some("ui-agent"));
    assert_eq!(tasks[1].agent, None);

    approve(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step("ui/App.svelte", "export const ui = 1;\n"),
    );
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", BIEN));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);

    let implementers = fixture.runner.requests_for("implementer");
    assert_eq!(implementers.len(), 2);
    assert_eq!(implementers[0].choice, agent_model);
    assert!(implementers[0]
        .prompt
        .contains("HACES INTERFAZ CON CUIDADO"));
    assert!(implementers[0]
        .prompt
        .contains("ESPECIALISTA ELEGIDO POR EL USUARIO"));
    assert_eq!(implementers[1].choice, Models::default().implementer);
    assert!(!implementers[1]
        .prompt
        .contains("HACES INTERFAZ CON CUIDADO"));

    let events = events_text(&fixture.store, &id);
    assert!(events.contains("Agente «Interfaz»: inicio"));
    assert!(events.contains("Implementador: inicio"));

    let calls: Vec<_> = done
        .calls
        .iter()
        .filter(|call| call.role == Role::Implementer)
        .collect();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].agent.as_deref(), Some("Interfaz"));
    assert_eq!(calls[1].agent, None);
    assert_eq!(done.attempts[0].implementer, agent_model);
    assert_eq!(done.attempts[1].implementer, Models::default().implementer);
    let tasks = &done.change.as_ref().unwrap().tasks;
    assert_eq!(tasks[0].agent.as_deref(), Some("ui-agent"));
    assert_eq!(tasks[1].agent, None);

    let report = usage_report(&[done], &[]);
    assert_eq!(report.mixed_runs, 1);
}

#[tokio::test]
async fn refuerzo_de_agente_usa_modelo_efectivo_e_instrucciones() {
    let fixture = Fixture::with_config();
    let agent_model = model(ExecCli::Claude, "agente-arreglos");
    let escalation = Models::default().implementer;
    let models = Models {
        escalation: Some(escalation.clone()),
        ..Models::default()
    };
    let (run_agent, snapshot) = agent(
        "arreglos",
        "Arreglos",
        AgentKind::Implementer,
        &[],
        &[],
        Some(agent_model.clone()),
        &[],
        "ARREGLA CON CUIDADO",
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Tarea 1", "Hazla.", &["src/app.js"])],
        ),
    );
    push_happy_spec(&fixture);
    let run = start(
        &fixture,
        project_with_check(&fixture),
        models,
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    approve(&fixture, &id).await;

    fixture
        .runner
        .push("implementer", edit_step("src/app.js", ROTO));
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", ROTO));
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", BIEN));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);

    let implementers = fixture.runner.requests_for("implementer");
    assert_eq!(implementers.len(), 3);
    assert_eq!(implementers[0].choice, agent_model);
    assert_eq!(implementers[1].choice, agent_model);
    assert_eq!(implementers[2].choice, escalation);
    for request in &implementers {
        assert!(request.prompt.contains("ARREGLA CON CUIDADO"));
    }
    assert!(implementers[1].prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
    assert!(implementers[2].prompt.contains("EL INTENTO ANTERIOR FALLÓ"));

    assert_eq!(done.attempts.len(), 3);
    assert!(done
        .attempts
        .iter()
        .all(|attempt| attempt.implementer == agent_model));
    assert!(done.attempts[2].escalated);
    assert_eq!(done.attempts[2].choice, escalation);

    let events = events_text(&fixture.store, &id);
    assert!(events.contains("Agente «Arreglos»: inicio"));
    assert!(events.contains("Agente «Arreglos», refuerzo: inicio"));
    assert!(events.contains("lo intenta el modelo de refuerzo"));

    let calls: Vec<_> = done
        .calls
        .iter()
        .filter(|call| call.role == Role::Implementer)
        .collect();
    assert_eq!(calls.len(), 3);
    assert!(calls
        .iter()
        .all(|call| call.agent.as_deref() == Some("Arreglos")));
}

#[tokio::test]
async fn revisor_propio_de_propuesta_bloquea_y_solo_se_corrige_una_vez() {
    let fixture = Fixture::with_config();
    let (run_agent, snapshot) = agent(
        "seguridad",
        "Seguridad",
        AgentKind::Reviewer,
        &[],
        &[ReviewStage::Spec],
        None,
        &[],
        "REVISA SEGURIDAD CON CUIDADO",
    );
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    for _ in 0..2 {
        fixture.runner.reply_json("drafter", draft.clone());
        push_happy_spec(&fixture);
        fixture.runner.reply_json(
            "agent-spec-1",
            review_json(
                "Hay un problema de seguridad.",
                vec![finding_json(true, "Hace falta una mejora.")],
            ),
        );
    }
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);

    assert_eq!(fixture.runner.requests_for("drafter").len(), 2);
    let custom: Vec<_> = done
        .spec_reviews
        .iter()
        .filter(|review| review.kind == ReviewKind::Custom)
        .collect();
    assert_eq!(custom.len(), 2);
    assert!(custom
        .iter()
        .all(|review| review.agent.as_deref() == Some("seguridad")));
    assert!(custom
        .iter()
        .all(|review| review.findings.iter().any(|finding| finding.blocking)));

    let requests = fixture.runner.requests_for("agent-spec-1");
    assert_eq!(requests.len(), 2);
    let baseline = review_agent_spec().unwrap();
    for request in requests {
        assert!(request.prompt.starts_with(&baseline));
        assert!(request
            .prompt
            .contains("ESPECIALISTA ELEGIDO POR EL USUARIO"));
        assert!(request.prompt.contains("REVISA SEGURIDAD CON CUIDADO"));
        assert!(!request.prompt.contains("SKILLS ELEGIDAS"));
    }
}

#[tokio::test]
async fn revisor_propio_de_propuesta_con_cita_inexistente_es_menor() {
    let fixture = Fixture::with_config();
    let (run_agent, snapshot) = agent(
        "seguridad",
        "Seguridad",
        AgentKind::Reviewer,
        &[],
        &[ReviewStage::Spec],
        None,
        &[],
        "REVISA SEGURIDAD",
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    push_happy_spec(&fixture);
    fixture.runner.reply_json(
        "agent-spec-1",
        review_json(
            "Aviso menor.",
            vec![finding_json(true, "ESTO NO EXISTE EN NINGUN ARCHIVO")],
        ),
    );
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("drafter").len(), 1);
    let custom = done
        .spec_reviews
        .iter()
        .find(|review| review.kind == ReviewKind::Custom)
        .unwrap();
    assert_eq!(custom.agent.as_deref(), Some("seguridad"));
    assert!(custom.findings.iter().all(|finding| !finding.blocking));
}

#[tokio::test]
async fn revisor_propio_de_diff_bloquea_y_crea_una_sola_correccion_con_todos() {
    let fixture = Fixture::with_config();
    let diff_model = model(ExecCli::Codex, "revisor-seguro");
    let (run_agent, snapshot) = agent(
        "diff-seguro",
        "Seguro",
        AgentKind::Reviewer,
        &[],
        &[ReviewStage::Diff],
        Some(diff_model.clone()),
        &[],
        "REVISA EL DIFF CON CUIDADO",
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    push_happy_spec(&fixture);
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    approve(&fixture, &id).await;

    fixture
        .runner
        .push("implementer", edit_step("src/app.js", BIEN));
    fixture.runner.reply_json(
        "diff",
        review_json(
            "Falta un caso.",
            vec![finding_json(true, "export const total = 20;")],
        ),
    );
    fixture.runner.reply_json(
        "agent-diff-1",
        review_json(
            "Problema de seguridad.",
            vec![finding_json(true, "Hace falta una mejora.")],
        ),
    );
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", BIEN_CORREGIDO));
    fixture
        .runner
        .reply_json("diff", review_json("Bien.", vec![]));
    fixture.runner.reply_json(
        "agent-diff-1",
        review_json(
            "Sigue el problema.",
            vec![finding_json(true, "export const total = 20;")],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);

    let tasks = &done.change.as_ref().unwrap().tasks;
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[1].title, "Corregir la revisión");
    assert!(tasks[1].instructions.contains("export const total = 20;"));
    assert!(tasks[1].instructions.contains("Hace falta una mejora."));

    let round1: Vec<_> = done
        .diff_reviews
        .iter()
        .filter(|review| review.round == 1)
        .collect();
    assert_eq!(round1.len(), 2);
    assert!(round1
        .iter()
        .any(|review| review.kind == ReviewKind::Diff && review.agent.is_none()));
    let custom = round1
        .iter()
        .find(|review| review.kind == ReviewKind::Custom)
        .unwrap();
    assert_eq!(custom.agent.as_deref(), Some("diff-seguro"));
    assert!(custom.findings.iter().any(|finding| finding.blocking));
    assert_eq!(
        done.diff_reviews
            .iter()
            .filter(|review| review.round == 2)
            .count(),
        2
    );

    let requests = fixture.runner.requests_for("agent-diff-1");
    assert_eq!(requests.len(), 2);
    let baseline = review_agent_diff().unwrap();
    for request in &requests {
        assert_eq!(request.choice, diff_model);
        assert!(request.prompt.starts_with(&baseline));
        assert!(request.prompt.contains("REVISA EL DIFF CON CUIDADO"));
    }
    let calls: Vec<_> = done
        .calls
        .iter()
        .filter(|call| call.role == Role::Reviewer && call.agent.is_some())
        .collect();
    assert_eq!(calls.len(), 2);
    assert!(calls
        .iter()
        .all(|call| call.agent.as_deref() == Some("Seguro") && call.choice == diff_model));
}

#[tokio::test]
async fn bloqueante_repetido_entre_revisores_del_diff_se_corrige_una_vez() {
    let fixture = Fixture::with_config();
    let (run_agent, snapshot) = agent(
        "diff-seguro",
        "Seguro",
        AgentKind::Reviewer,
        &[],
        &[ReviewStage::Diff],
        None,
        &[],
        "REVISA EL DIFF CON CUIDADO",
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    push_happy_spec(&fixture);
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", BIEN));
    let finding = finding_json(true, "export const total = 20;");
    fixture
        .runner
        .reply_json("diff", review_json("Falta un caso.", vec![finding.clone()]));
    fixture.runner.reply_json(
        "agent-diff-1",
        review_json("Problema de seguridad.", vec![finding]),
    );
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", BIEN_CORREGIDO));
    fixture.push_happy_diff();
    fixture
        .runner
        .reply_json("agent-diff-1", review_json("Bien.", vec![]));

    let done = advance_ok(&fixture.engine, &id).await;

    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let tasks = &done.change.as_ref().unwrap().tasks;
    assert_eq!(tasks.len(), 2);
    let instructions = &tasks[1].instructions;
    assert_eq!(
        instructions.matches("export const total = 20;").count(),
        1,
        "{instructions}"
    );
    assert!(instructions.contains("Problema detectado"));
    let round1: Vec<_> = done
        .diff_reviews
        .iter()
        .filter(|review| review.round == 1)
        .collect();
    assert_eq!(round1.len(), 2);
    assert!(round1.iter().all(|review| review.findings[0].blocking));
}

#[tokio::test]
async fn revisor_propio_de_diff_con_cita_inexistente_es_menor() {
    let fixture = Fixture::with_config();
    let (run_agent, snapshot) = agent(
        "diff-seguro",
        "Seguro",
        AgentKind::Reviewer,
        &[],
        &[ReviewStage::Diff],
        None,
        &[],
        "REVISA EL DIFF",
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    push_happy_spec(&fixture);
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", BIEN));
    fixture.push_happy_diff();
    fixture.runner.reply_json(
        "agent-diff-1",
        review_json(
            "Aviso menor.",
            vec![finding_json(true, "CITA QUE NO EXISTE EN LA CARPETA")],
        ),
    );
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    assert_eq!(done.change.as_ref().unwrap().tasks.len(), 1);
    let custom = done
        .diff_reviews
        .iter()
        .find(|review| review.kind == ReviewKind::Custom)
        .unwrap();
    assert_eq!(custom.agent.as_deref(), Some("diff-seguro"));
    assert!(custom.findings.iter().all(|finding| !finding.blocking));
}

#[tokio::test]
async fn fallo_de_un_revisor_propio_conserva_las_llamadas_de_los_demas() {
    let fixture = Fixture::with_config();
    let (seguro, seguro_snapshot) = agent(
        "seguro",
        "Seguro",
        AgentKind::Reviewer,
        &[],
        &[ReviewStage::Diff],
        None,
        &[],
        "REVISA SEGURIDAD",
    );
    let (rendimiento, rendimiento_snapshot) = agent(
        "rendimiento",
        "Rendimiento",
        AgentKind::Reviewer,
        &[],
        &[ReviewStage::Diff],
        None,
        &[],
        "REVISA RENDIMIENTO",
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    push_happy_spec(&fixture);
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![
            (seguro, seguro_snapshot),
            (rendimiento, rendimiento_snapshot),
        ],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", BIEN));
    fixture.push_happy_diff();
    fixture.runner.reply_error(
        "agent-diff-1",
        AgentError::ModelUnavailable("sin cupo".to_owned()),
    );
    fixture
        .runner
        .reply_json("agent-diff-2", review_json("Bien.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::NeedsHelp);
    assert_eq!(
        done.help.as_ref().unwrap().reason,
        "Agente «Seguro»: El modelo no está disponible"
    );

    let reviewer_calls: Vec<_> = done
        .calls
        .iter()
        .filter(|call| call.role == Role::Reviewer)
        .collect();
    assert_eq!(reviewer_calls.len(), 5);
    assert!(reviewer_calls
        .iter()
        .any(|call| call.agent.as_deref() == Some("Seguro") && !call.ok));
    assert!(reviewer_calls
        .iter()
        .any(|call| call.agent.as_deref() == Some("Rendimiento") && call.ok));
    assert_eq!(
        reviewer_calls
            .iter()
            .filter(|call| call.agent.is_none() && call.ok)
            .count(),
        3
    );
}

#[tokio::test]
async fn retry_cambia_el_modelo_de_un_agente_y_conserva_su_orden() {
    let fixture = Fixture::with_config();
    let old_a = model(ExecCli::Claude, "modelo-viejo-a");
    let old_b = model(ExecCli::Claude, "modelo-viejo-b");
    let new_a = model(ExecCli::Codex, "modelo-nuevo-a");
    let new_b = model(ExecCli::Codex, "modelo-nuevo-b");
    let (agent_a, snapshot_a) = agent(
        "a",
        "Agente A",
        AgentKind::Implementer,
        &["ui/"],
        &[],
        Some(old_a),
        &[],
        "HACE LA INTERFAZ",
    );
    let (agent_b, snapshot_b) = agent(
        "b",
        "Agente B",
        AgentKind::Implementer,
        &["src/"],
        &[],
        Some(old_b),
        &[],
        "HACE LA LÓGICA",
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Interfaz", "Hazla.", &["ui/App.svelte"])],
        ),
    );
    push_happy_spec(&fixture);
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![(agent_a, snapshot_a), (agent_b, snapshot_b)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    approve(&fixture, &id).await;
    fixture.runner.reply_error(
        "implementer",
        AgentError::ModelUnavailable("sin cupo".to_owned()),
    );
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);

    let error = fixture
        .engine
        .retry(
            &id,
            None,
            None,
            Some(vec![AgentOverride {
                id: "no-existe".to_owned(),
                choice: None,
            }]),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, CoreError::NotFound(_)));
    assert_eq!(fixture.store.load(&id).unwrap().phase, Phase::NeedsHelp);

    let retried = fixture
        .engine
        .retry(
            &id,
            None,
            None,
            Some(vec![
                AgentOverride {
                    id: "b".to_owned(),
                    choice: Some(new_b.clone()),
                },
                AgentOverride {
                    id: "a".to_owned(),
                    choice: Some(new_a.clone()),
                },
            ]),
        )
        .await
        .unwrap();
    assert_eq!(
        retried
            .agents
            .iter()
            .map(|agent| agent.id.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "b"]
    );
    assert_eq!(retried.agents[0].choice, Some(new_a.clone()));
    assert_eq!(retried.agents[1].choice, Some(new_b));

    fixture
        .runner
        .push("implementer", edit_step("ui/App.svelte", "ui\n"));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let requests = fixture.runner.requests_for("implementer");
    assert_eq!(requests.last().unwrap().choice, new_a);
    assert_eq!(done.attempts.last().unwrap().implementer, new_a);
}

#[tokio::test]
async fn retry_quita_un_agente_y_la_tarea_pendiente_pasa_al_implementador() {
    let fixture = Fixture::with_config();
    let agent_model = model(ExecCli::Claude, "agente-ui");
    let (run_agent, snapshot) = agent(
        "ui",
        "Interfaz",
        AgentKind::Implementer,
        &["ui/"],
        &[],
        Some(agent_model.clone()),
        &[],
        "HACE LA INTERFAZ",
    );
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "sin-roto".to_owned(),
        command: "! grep -q roto ui/dos.svelte".to_owned(),
        fix: None,
    }];
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![
                task_json("Uno", "Hazla.", &["ui/uno.svelte"]),
                task_json("Dos", "Hazla.", &["ui/dos.svelte"]),
            ],
        ),
    );
    push_happy_spec(&fixture);
    let run = start(
        &fixture,
        project,
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("ui/uno.svelte", "uno\n"));
    fixture
        .runner
        .push("implementer", edit_step("ui/dos.svelte", "roto\n"));
    fixture
        .runner
        .push("implementer", edit_step("ui/dos.svelte", "roto\n"));
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);

    let retried = fixture
        .engine
        .retry(&id, None, None, Some(Vec::new()))
        .await
        .unwrap();
    assert!(retried.agents.is_empty());
    let tasks = &retried.change.as_ref().unwrap().tasks;
    assert_eq!(tasks[0].agent.as_deref(), Some("ui"));
    assert_eq!(tasks[1].agent, None);

    fixture
        .runner
        .push("implementer", edit_step("ui/dos.svelte", "bien\n"));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    let requests = fixture.runner.requests_for("implementer");
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[0].choice, agent_model);
    assert!(requests[0].prompt.contains("HACE LA INTERFAZ"));
    let last = requests.last().unwrap();
    assert_eq!(last.choice, Models::default().implementer);
    assert!(!last.prompt.contains("HACE LA INTERFAZ"));
    assert!(!last.prompt.contains("ESPECIALISTA ELEGIDO POR EL USUARIO"));
    let tasks = &done.change.as_ref().unwrap().tasks;
    assert_eq!(tasks[0].agent.as_deref(), Some("ui"));
    assert_eq!(tasks[1].agent, None);
}

#[tokio::test]
async fn skill_sin_funcion_solo_llega_al_agente_que_la_elige() {
    let fixture = Fixture::with_config();
    let (solo_agente, solo_agente_snapshot) = skill(
        "own:solo-agente",
        "Solo agente",
        Vec::new(),
        "CONSEJO SOLO AGENTE",
    );
    let (solo_implementar, solo_implementar_snapshot) = skill(
        "own:solo-implementar",
        "Solo implementar",
        vec![Role::Implementer],
        "CONSEJO IMPLEMENTAR",
    );
    let agent_model = model(ExecCli::Claude, "agente-ui");
    let (run_agent, snapshot) = agent(
        "ui",
        "Interfaz",
        AgentKind::Implementer,
        &["ui/"],
        &[],
        Some(agent_model),
        &["own:solo-agente", "own:quitada"],
        "HACE LA INTERFAZ",
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![
                task_json("Interfaz", "Hazla.", &["ui/App.svelte"]),
                task_json("Lógica", "Hazla.", &["src/app.js"]),
            ],
        ),
    );
    push_happy_spec(&fixture);
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        vec![
            (solo_agente, solo_agente_snapshot),
            (solo_implementar, solo_implementar_snapshot),
        ],
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
    let base = format_base("main", Some(&origin_head(&fixture.repo)));
    let drafter = fixture.runner.requests_for("drafter").remove(0);
    assert!(drafter
        .prompt
        .starts_with(&draft_with_scope("Petición", "", "", "", &base).unwrap()));
    assert!(!drafter.prompt.contains("SKILLS ELEGIDAS"));
    assert!(!drafter.prompt.contains("CONSEJO SOLO AGENTE"));
    approve(&fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step("ui/App.svelte", "ui\n"));
    fixture
        .runner
        .push("implementer", edit_step("src/app.js", BIEN));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);

    let implementers = fixture.runner.requests_for("implementer");
    assert_eq!(implementers.len(), 2);
    let agent_prompt = &implementers[0].prompt;
    assert!(agent_prompt.contains("CONSEJO SOLO AGENTE"));
    assert!(!agent_prompt.contains("CONSEJO IMPLEMENTAR"));
    let agent_block = agent_prompt
        .find("\nESPECIALISTA ELEGIDO POR EL USUARIO\n")
        .unwrap();
    let skill_block = agent_prompt
        .find("\nSKILLS ELEGIDAS POR EL USUARIO\n")
        .unwrap();
    assert!(agent_block < skill_block);
    let builtin_prompt = &implementers[1].prompt;
    assert!(!builtin_prompt.contains("CONSEJO SOLO AGENTE"));
    assert!(builtin_prompt.contains("CONSEJO IMPLEMENTAR"));
}

#[tokio::test]
async fn skills_json_sin_el_agente_pide_ayuda() {
    let fixture = Fixture::with_config();
    let (run_skill, skill_snapshot) =
        skill("own:guia", "Guía", vec![Role::Drafter], "GUÍA DE REDACTAR");
    let (run_agent, snapshot) = agent(
        "ui",
        "Interfaz",
        AgentKind::Implementer,
        &["ui/"],
        &[],
        None,
        &[],
        "HACE LA INTERFAZ",
    );
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Quick,
        vec![(run_skill.clone(), skill_snapshot.clone())],
        vec![(run_agent.clone(), snapshot.clone())],
    );
    let id = run.id.clone();
    let skills_path = fixture.store.run_dir(&id).unwrap().join("skills.json");
    let mut saved = fixture.store.load_skills(&id).unwrap();
    assert!(saved.contains_key(&run_agent.hash));
    saved.remove(&run_agent.hash);
    assert_eq!(saved.len(), 1);
    let mut bytes = serde_json::to_vec_pretty(&saved).unwrap();
    bytes.push(b'\n');
    fs::write(&skills_path, bytes).unwrap();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::NeedsHelp);
    assert_eq!(
        done.help.as_ref().unwrap().reason,
        "No se han podido leer las skills y los agentes de esta ejecución"
    );
    assert!(fixture.runner.requests().is_empty());
}

#[tokio::test]
async fn revisor_propio_de_las_dos_cosas_no_revisa_la_reproduccion() {
    let fixture = Fixture::with_config();
    let (run_agent, snapshot) = agent(
        "ambos",
        "Ambos",
        AgentKind::Reviewer,
        &[],
        &[ReviewStage::Spec, ReviewStage::Diff],
        None,
        &[],
        "REVISA CON TU ESPECIALIDAD",
    );
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "tests".to_owned(),
        command: HAPPY_CHECK.to_owned(),
        fix: None,
    }];
    fixture.runner.reply_json("drafter", bug_draft());
    push_happy_spec(&fixture);
    fixture
        .runner
        .reply_json("agent-spec-1", review_json("Bien.", vec![]));
    let run = start(
        &fixture,
        project,
        Models::default(),
        RunKind::Bug,
        Depth::Quick,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        awaiting.phase,
        Phase::AwaitingSpec,
        "help: {:?}",
        awaiting.help
    );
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
    fixture.push_happy_diff();
    fixture
        .runner
        .reply_json("agent-diff-1", review_json("Bien.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);

    let reproduction = fixture.runner.requests_for("reproduction");
    assert_eq!(reproduction.len(), 1);
    assert!(!reproduction[0].prompt.contains("ESPECIALISTA ELEGIDO"));
    assert_eq!(fixture.runner.requests_for("agent-spec-1").len(), 1);
    assert_eq!(fixture.runner.requests_for("agent-diff-1").len(), 1);
    let custom_calls: Vec<_> = fixture
        .runner
        .requests()
        .into_iter()
        .filter(|request| request.function.starts_with("agent-"))
        .collect();
    assert_eq!(custom_calls.len(), 2);
}

#[tokio::test]
async fn revisor_propio_en_revision_completa_ve_el_alcance() {
    let fixture = Fixture::with_config();
    let (run_agent, snapshot) = agent(
        "ambos",
        "Ambos",
        AgentKind::Reviewer,
        &[],
        &[ReviewStage::Spec],
        None,
        &[],
        "REVISA CON TU ESPECIALIDAD",
    );
    fixture.runner.reply_json("scope", scope_json("Objetivo"));
    let run = start(
        &fixture,
        fixture.project(),
        Models::default(),
        RunKind::Change,
        Depth::Full,
        Vec::new(),
        vec![(run_agent, snapshot)],
    );
    let id = run.id.clone();
    let awaiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(awaiting.phase, Phase::AwaitingScope);
    fixture
        .engine
        .decide_scope(
            &id,
            harness_core::ScopeChoice::Approve {
                revision: 1,
                decision: harness_core::ScopeDecision {
                    alternative: 0,
                    answers: Vec::new(),
                    comment: String::new(),
                },
            },
        )
        .await
        .unwrap();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    for function in ["comprehension", "simplicity", "design", "readiness"] {
        fixture
            .runner
            .reply_json(function, review_json("Bien.", vec![]));
    }
    fixture
        .runner
        .reply_json("agent-spec-1", review_json("Bien.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let custom = fixture.runner.requests_for("agent-spec-1");
    assert_eq!(custom.len(), 1);
    assert!(custom[0].prompt.starts_with(&review_agent_spec().unwrap()));
    assert!(custom[0].prompt.contains("REVISA CON TU ESPECIALIDAD"));
    assert!(custom[0].cwd.join("alcance.md").is_file());
    assert!(custom[0].cwd.join("codigo/src/app.js").is_file());
    assert!(done.spec_reviews.iter().any(
        |review| review.kind == ReviewKind::Custom && review.agent.as_deref() == Some("ambos")
    ));
}
