mod common;
use common::*;

use std::sync::Arc;

use harness_agents::{AgentError, AgentReply, ExecCli, ModelChoice, Usage};
use harness_core::{
    usage_report, Check, CoreError, Decision, Models, NewRun, Phase, ProjectConfig, Run, RunKind,
};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const BIEN: &str = "export const total = 20;\n";
const ROTO: &str = "export const total = roto;\n";

fn reply(input: u64, output: Option<u64>) -> Result<AgentReply, AgentError> {
    Ok(AgentReply {
        text: "Trabajo terminado.".to_owned(),
        json: None,
        usage: Usage {
            cost_usd: None,
            input_tokens: Some(input),
            output_tokens: output,
            model: None,
        },
        duration_ms: 12,
    })
}

fn edit_with(
    rel: &'static str,
    content: &'static str,
    reply: Result<AgentReply, AgentError>,
) -> FakeStep {
    FakeStep::Act {
        action: Arc::new(move |req| write_file(&req.cwd, rel, content)),
        reply,
    }
}

fn edit(content: &'static str) -> FakeStep {
    edit_with("src/app.js", content, reply(30, Some(10)))
}

fn strong() -> ModelChoice {
    ModelChoice {
        cli: ExecCli::Claude,
        model: "claude-fuerte".to_owned(),
        effort: None,
    }
}

fn with_escalation() -> Models {
    Models {
        escalation: Some(strong()),
        ..Models::default()
    }
}

fn project(fixture: &Fixture) -> ProjectConfig {
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "sin-roto".to_owned(),
        command: "! grep -q roto src/app.js".to_owned(),
        fix: None,
    }];
    project
}

/// Ejecución con la propuesta aprobada, lista para implementar `tasks` tareas.
async fn approved(
    fixture: &Fixture,
    project: ProjectConfig,
    models: Models,
    tasks: usize,
) -> String {
    let tasks = (1..=tasks)
        .map(|number| task_json(&format!("Tarea {number}"), "Hazla.", &["src/app.js"]))
        .collect();
    fixture
        .runner
        .reply_json("drafter", draft_json("cambio", "Cambio", tasks));
    fixture.push_happy_reviews();
    let id = fixture
        .engine
        .start(NewRun {
            request: "Petición".to_owned(),
            project,
            models,
            kind: RunKind::Change,
            depth: harness_core::Depth::Quick,
            skills: Vec::new(),
            agents: Vec::new(),
            corrects: None,
        })
        .unwrap()
        .id;
    let run = advance_ok(&fixture.engine, &id).await;
    assert_eq!(run.phase, Phase::AwaitingSpec, "help: {:?}", run.help);
    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    fixture
        .engine
        .decide(&id, Decision::Approve { tree })
        .await
        .unwrap();
    id
}

fn records(run: &Run) -> Vec<(u8, bool, bool)> {
    run.attempts
        .iter()
        .map(|record| (record.attempt, record.escalated, record.passed))
        .collect()
}

#[tokio::test]
async fn sin_refuerzo_dos_fallos_piden_ayuda() {
    let fixture = Fixture::with_config();
    let id = approved(&fixture, project(&fixture), Models::default(), 1).await;
    fixture.runner.push("implementer", edit(ROTO));
    fixture.runner.push("implementer", edit(ROTO));

    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(run.phase, Phase::NeedsHelp);
    let help = run.help.as_ref().unwrap();
    assert_eq!(help.reason, "La tarea 1 falló en el segundo intento");
    assert!(!help.token_limit);
    assert_eq!(records(&run), [(1, false, false), (2, false, false)]);
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
}

#[tokio::test]
async fn el_refuerzo_resuelve_en_el_tercer_intento() {
    let fixture = Fixture::with_config();
    let id = approved(&fixture, project(&fixture), with_escalation(), 1).await;
    fixture.runner.push("implementer", edit(ROTO));
    fixture.runner.push("implementer", edit(ROTO));
    fixture.runner.push("implementer", edit(BIEN));
    fixture.push_happy_diff();

    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(run.phase, Phase::AwaitingResult, "help: {:?}", run.help);
    let requests = fixture.runner.requests_for("implementer");
    assert_eq!(requests[1].choice, Models::default().implementer);
    assert_eq!(requests[2].choice, strong());
    assert!(requests[2].prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
    assert_eq!(
        records(&run),
        [(1, false, false), (2, false, false), (3, true, true)]
    );
    assert_eq!(run.attempts[2].choice, strong());
    assert_eq!(run.attempts[2].implementer, Models::default().implementer);
    let events = events_text(&fixture.store, &id);
    assert!(events.contains(
        "La tarea 1 falló en el segundo intento; lo intenta el modelo de refuerzo (claude, claude-fuerte)"
    ));
    assert!(events.contains("Implementador de refuerzo: inicio"));

    let report = usage_report(&[run], &[]);
    let row = &report.implementers[0];
    assert_eq!((row.tasks, row.first_try, row.escalated), (1, 0, 1));
}

#[tokio::test]
async fn el_refuerzo_puede_ser_el_mismo_modelo_con_otro_esfuerzo() {
    let fixture = Fixture::with_config();
    let implementer = ModelChoice {
        effort: Some("low".to_owned()),
        ..Models::default().implementer
    };
    let escalation = ModelChoice {
        effort: Some("high".to_owned()),
        ..implementer.clone()
    };
    let models = Models {
        implementer: implementer.clone(),
        escalation: Some(escalation.clone()),
        ..Models::default()
    };
    let id = approved(&fixture, project(&fixture), models, 1).await;
    fixture.runner.push("implementer", edit(ROTO));
    fixture.runner.push("implementer", edit(ROTO));
    fixture.runner.push("implementer", edit(BIEN));
    fixture.push_happy_diff();

    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(run.phase, Phase::AwaitingResult, "help: {:?}", run.help);
    let requests = fixture.runner.requests_for("implementer");
    assert_eq!(requests[0].choice, implementer);
    assert_eq!(requests[1].choice, implementer);
    assert_eq!(requests[2].choice, escalation);
    assert_eq!(run.attempts[2].choice, escalation);
    assert_eq!(run.attempts[2].implementer, implementer);
    let events = events_text(&fixture.store, &id);
    assert!(events.contains(&format!(
        "Implementador: inicio ({}, {}, esfuerzo low)",
        implementer.cli, implementer.model
    )));
    assert!(events.contains(&format!(
        "La tarea 1 falló en el segundo intento; lo intenta el modelo de refuerzo ({}, {}, esfuerzo high)",
        escalation.cli, escalation.model
    )));
    let report = usage_report(&[run], &[]);
    assert_eq!(report.mixed_runs, 0);
    assert_eq!(report.implementers.len(), 1);
    assert_eq!(report.implementers[0].choice, implementer);
}

#[tokio::test]
async fn el_refuerzo_tambien_falla() {
    let fixture = Fixture::with_config();
    let id = approved(&fixture, project(&fixture), with_escalation(), 1).await;
    for _ in 0..3 {
        fixture.runner.push("implementer", edit(ROTO));
    }

    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(run.phase, Phase::NeedsHelp);
    let help = run.help.unwrap();
    assert_eq!(
        help.reason,
        "La tarea 1 también falló con el modelo de refuerzo"
    );
    assert_eq!(
        help.resume_phase,
        Phase::Implementing {
            task: 0,
            attempt: 3
        }
    );
    assert_eq!(run.change.unwrap().tasks[0].commit, None);
}

#[tokio::test]
async fn un_error_del_agente_no_recurre_al_refuerzo() {
    let fixture = Fixture::with_config();
    let id = approved(&fixture, project(&fixture), with_escalation(), 1).await;
    fixture.runner.reply_error(
        "implementer",
        AgentError::ModelUnavailable("sin cupo".to_owned()),
    );

    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(run.phase, Phase::NeedsHelp);
    assert_eq!(run.help.unwrap().reason, "El modelo no está disponible");
    assert!(run.attempts.is_empty());
    assert_eq!(fixture.runner.requests_for("implementer").len(), 1);
}

#[tokio::test]
async fn tras_un_cierre_se_repite_el_tercer_intento() {
    let fixture = Fixture::with_config();
    let id = approved(&fixture, project(&fixture), with_escalation(), 1).await;
    let started = Arc::new(Notify::new());
    fixture.runner.push("implementer", edit(ROTO));
    fixture.runner.push("implementer", edit(ROTO));
    fixture.runner.push(
        "implementer",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let (run_id, token) = (id.clone(), cancel.clone());
    let task = tokio::spawn(async move { engine.advance(&run_id, &token, &|_| {}).await });
    started.notified().await;
    cancel.cancel();
    assert!(matches!(task.await.unwrap(), Err(CoreError::Cancelled)));
    assert_eq!(
        fixture.store.load(&id).unwrap().phase,
        Phase::Implementing {
            task: 0,
            attempt: 3
        }
    );

    fixture.runner.push("implementer", edit(BIEN));
    fixture.push_happy_diff();
    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(run.phase, Phase::AwaitingResult, "help: {:?}", run.help);
    assert_eq!(
        fixture.runner.requests_for("implementer")[3].choice,
        strong()
    );
    assert_eq!(
        records(&run),
        [(1, false, false), (2, false, false), (3, true, true)]
    );
}

#[tokio::test]
async fn el_limite_para_entre_tareas_y_seguir_vuelve_a_contar() {
    let fixture = Fixture::with_config();
    let mut project = project(&fixture);
    project.token_limit = Some(1_000);
    // La redacción y sus dos revisiones gastan 360 tokens.
    let id = approved(&fixture, project, Models::default(), 3).await;
    fixture.runner.push(
        "implementer",
        edit_with("src/uno.js", "1\n", reply(1_000, Some(0))),
    );

    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(run.phase, Phase::NeedsHelp);
    let help = run.help.as_ref().unwrap();
    assert!(help.token_limit);
    assert_eq!(help.reason, "La ejecución ha llegado a su límite de tokens");
    assert_eq!(help.detail, "Límite: 1.000. Usados: 1.360. Para seguir, continúa: podrá usar otros 1.000 antes de volver a parar.");
    assert_eq!(
        help.resume_phase,
        Phase::Implementing {
            task: 1,
            attempt: 1
        }
    );
    assert!(run.change.as_ref().unwrap().tasks[0].commit.is_some());
    assert_eq!(fixture.runner.requests_for("implementer").len(), 1);
    assert!(matches!(
        fixture.engine.revise(&id, "").await,
        Err(CoreError::WrongPhase)
    ));

    let retried = fixture.engine.retry(&id, None, None, None).await.unwrap();
    assert_eq!(retried.tokens_accepted, 1_360);
    fixture.runner.push(
        "implementer",
        edit_with("src/dos.js", "2\n", reply(1_000, None)),
    );
    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(
        run.help.unwrap().detail,
        "Límite: 1.000. Usados desde la última vez que decidiste seguir: 1.000. En total: 2.360. Para seguir, continúa: podrá usar otros 1.000 antes de volver a parar. 1 llamada no informó de sus tokens y no se cuenta."
    );
    assert_eq!(fixture.runner.requests_for("implementer").len(), 2);
}

#[tokio::test]
async fn reintentar_un_fallo_con_el_limite_superado_llama_al_agente() {
    let fixture = Fixture::with_config();
    let mut project = project(&fixture);
    project.token_limit = Some(400);
    let id = approved(&fixture, project, Models::default(), 1).await;
    fixture.runner.push("implementer", edit(ROTO));
    fixture.runner.push("implementer", edit(ROTO));
    let failed = advance_ok(&fixture.engine, &id).await;
    assert!(!failed.help.as_ref().unwrap().token_limit);
    assert!(failed.tokens_used() > 400);

    fixture.engine.retry(&id, None, None, None).await.unwrap();
    fixture.runner.push("implementer", edit(BIEN));
    fixture.push_happy_diff();
    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(run.phase, Phase::AwaitingResult, "help: {:?}", run.help);
    // Falló antes de esta vuelta: no cuenta como a la primera.
    let report = usage_report(&[run], &[]);
    let row = &report.implementers[0];
    assert_eq!((row.tasks, row.first_try), (1, 0));
}

#[tokio::test]
async fn tokens_de_llamadas_fallidas_cuentan_en_tokens_used_y_en_el_limite() {
    let fixture = Fixture::with_config();
    let mut project = fixture.project();
    project.token_limit = Some(500);
    let run = fixture.start("Petición", project);
    let id = run.id.clone();
    fixture.runner.reply_error_with_usage(
        "drafter",
        AgentError::InvalidReply("sin JSON".to_owned()),
        Usage {
            cost_usd: Some(0.02),
            input_tokens: Some(300),
            output_tokens: Some(100),
            model: None,
        },
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );

    let run = advance_ok(&fixture.engine, &id).await;

    assert_eq!(run.phase, Phase::NeedsHelp);
    let help = run.help.as_ref().unwrap();
    assert!(help.token_limit);
    assert_eq!(run.tokens_used(), 300 + 100 + 100 + 20);
    assert_eq!(run.calls.len(), 2);
    assert!(!run.calls[0].ok);
    assert_eq!(run.calls[0].usage.input_tokens, Some(300));
    assert_eq!(run.calls[0].usage.output_tokens, Some(100));
    assert_eq!(run.calls[0].usage.cost_usd, Some(0.02));
    assert_eq!(run.calls[0].duration_ms, 25);
    assert!(fixture.runner.requests_for("comprehension").is_empty());
}

#[tokio::test]
async fn informe_compara_implementadores_y_aparta_las_mezclas_y_las_antiguas() {
    let fixture = Fixture::with_config();
    let id = approved(&fixture, project(&fixture), Models::default(), 1).await;
    fixture.runner.push("implementer", edit(BIEN));
    fixture.push_happy_diff();
    let clean = advance_ok(&fixture.engine, &id).await;

    let id = approved(&fixture, project(&fixture), Models::default(), 1).await;
    fixture.runner.push("implementer", edit(ROTO));
    fixture.runner.push("implementer", edit(ROTO));
    advance_ok(&fixture.engine, &id).await;
    let other = Models {
        implementer: strong(),
        ..Models::default()
    };
    fixture
        .engine
        .retry(&id, Some(other), None, None)
        .await
        .unwrap();
    fixture.runner.push("implementer", edit(BIEN));
    fixture.push_happy_diff();
    let mixed = advance_ok(&fixture.engine, &id).await;

    let mut old = serde_json::to_value(&clean).unwrap();
    let fields = old.as_object_mut().unwrap();
    for name in ["attempts", "attemptsComplete", "tokensAccepted"] {
        fields.remove(name);
    }
    let old: Run = serde_json::from_value(old).unwrap();
    assert!(!old.attempts_complete);

    let report = usage_report(&[clean.clone(), mixed, old], &[]);

    assert_eq!((report.runs, report.mixed_runs), (3, 1));
    assert_eq!(report.implementers.len(), 1);
    let row = &report.implementers[0];
    assert_eq!(row.choice, Models::default().implementer);
    assert_eq!((row.runs, row.delivered), (1, 0));
    assert_eq!((row.tasks, row.first_try, row.escalated), (1, 1, 0));
    assert_eq!(row.calls, clean.calls.len());
    assert_eq!(row.tokens, clean.tokens_used());
    assert_eq!(row.calls_without_cost, 1);
    assert!(row.cost_usd.is_some());
    let implementers: Vec<_> = report
        .models
        .iter()
        .filter(|entry| entry.role == harness_core::Role::Implementer)
        .map(|entry| (entry.choice.clone(), entry.calls))
        .collect();
    assert_eq!(
        implementers,
        [(Models::default().implementer, 4), (strong(), 1)]
    );
}
