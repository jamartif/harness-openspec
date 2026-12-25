mod common;
use common::*;

use std::fs;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use harness_agents::{Access, AgentError};
use harness_core::{
    Check, CoreError, Decision, DifferenceKind, DriftProgress, DriftReport, Models, Phase, Role,
    Scope,
};
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const PROJECT: &str = "20261224-101112-abcd";

fn spec(names: &[&str]) -> String {
    let mut text = "## Purpose\n\nPrueba.\n\n## Requirements\n".to_owned();
    for name in names {
        text.push_str(&format!(
            "\n### Requirement: {name}\n\nEl sistema SHALL cumplirlo.\n\n#### Scenario: Uso\n\n- **WHEN** se usa\n- **THEN** funciona\n"
        ));
    }
    text
}

fn fixture(capabilities: &[(&str, &[&str])]) -> Fixture {
    let specs: Vec<(String, String)> = capabilities
        .iter()
        .map(|(name, requirements)| (format!("openspec/specs/{name}/spec.md"), spec(requirements)))
        .collect();
    let mut files = vec![("openspec/config.yaml", "schema: spec-driven\n")];
    files.extend(
        specs
            .iter()
            .map(|(path, content)| (path.as_str(), content.as_str())),
    );
    Fixture::new(&files)
}

fn difference(requirement: &str, kind: &str, priority: &str, evidence: Value) -> Value {
    json!({
        "requirement": requirement,
        "kind": kind,
        "priority": priority,
        "summary": "Dice una cosa y el código hace otra.",
        "evidence": evidence,
        "action": "spec",
    })
}

fn cite(path: &str, quote: &str) -> Value {
    json!({"path": path, "quote": quote})
}

fn differences(items: Vec<Value>) -> Value {
    json!({ "differences": items })
}

async fn check_with(
    fixture: &Fixture,
    cancel: &CancellationToken,
) -> Result<DriftReport, CoreError> {
    fixture
        .engine
        .check_drift(
            PROJECT,
            &fixture.project(),
            Models::default().reviewer,
            cancel,
            &|_| {},
        )
        .await
}

async fn check(fixture: &Fixture) -> Result<DriftReport, CoreError> {
    check_with(fixture, &CancellationToken::new()).await
}

fn work_dir(fixture: &Fixture) -> std::path::PathBuf {
    fixture.store.drift_dir(PROJECT).unwrap().join("work")
}

#[tokio::test]
async fn solo_quedan_las_diferencias_y_las_citas_comprobables() {
    let fixture = fixture(&[
        ("pagos", &["Total", "Impuestos", "Envío", "Recibo"]),
        ("vacia", &[]),
    ]);
    let real = cite("src/app.js", "export   const\n total = 10;");
    fixture.runner.reply_json(
        "drift:pagos",
        differences(vec![
            difference(
                "Total",
                "deviation",
                "low",
                json!([
                    real,
                    cite("src/app.js", "esto no está en el archivo"),
                    cite("src/no.js", "export const total = 10;"),
                    cite(
                        "openspec/specs/pagos/spec.md",
                        "El sistema SHALL cumplirlo."
                    ),
                    cite("src/app.js", "total"),
                ]),
            ),
            difference("Impuestos", "missing", "high", json!([real])),
            difference(
                "Envío",
                "deviation",
                "high",
                json!([cite(
                    "openspec/specs/pagos/spec.md",
                    "El sistema SHALL cumplirlo."
                ),]),
            ),
            difference("Recibo", "deviation", "high", json!([])),
            difference("Inventado", "missing", "high", json!([])),
            {
                let mut blank = difference("Recibo", "missing", "medium", json!([]));
                blank["summary"] = json!("  ");
                blank
            },
        ]),
    );
    let source = snapshot_repo(&fixture.repo);
    let progress = Arc::new(Mutex::new(Vec::new()));
    let seen = progress.clone();

    let report = fixture
        .engine
        .check_drift(
            PROJECT,
            &fixture.project(),
            Models::default().reviewer,
            &CancellationToken::new(),
            &move |item: DriftProgress| seen.lock().unwrap().push((item.done, item.total)),
        )
        .await
        .unwrap();

    assert_eq!(*progress.lock().unwrap(), [(0, 1), (1, 1)]);
    assert_eq!(report.branch, "main");
    assert_eq!(report.commit, origin_head(&fixture.repo));
    assert_eq!(report.choice, Models::default().reviewer);
    let names: Vec<(&str, usize)> = report
        .capabilities
        .iter()
        .map(|item| (item.name.as_str(), item.requirements))
        .collect();
    assert_eq!(names, [("pagos", 4), ("vacia", 0)]);
    let pagos = &report.capabilities[0];
    assert_eq!(pagos.error, None);
    let found: Vec<(&str, DifferenceKind, usize)> = pagos
        .differences
        .iter()
        .map(|item| (item.requirement.as_str(), item.kind, item.evidence.len()))
        .collect();
    assert_eq!(
        found,
        [
            ("Impuestos", DifferenceKind::Missing, 0),
            ("Total", DifferenceKind::Deviation, 1),
        ]
    );
    assert_eq!(report.calls.len(), 1);
    assert_eq!(report.calls[0].role, Role::Reviewer);

    let request = fixture.runner.requests().remove(0);
    assert_eq!(request.access, Access::ReadOnly);
    assert_eq!(request.timeout, Duration::from_secs(15 * 60));
    assert!(request.has_proc_dir);
    assert!(request.cwd.ends_with("work/work"));
    assert!(request
        .prompt
        .contains("- Total\n- Impuestos\n- Envío\n- Recibo"));
    assert_eq!(request.schema.unwrap()["additionalProperties"], false);

    assert_eq!(snapshot_repo(&fixture.repo), source);
    assert!(!work_dir(&fixture).exists());
    assert_eq!(
        fixture.store.load_drift_report(PROJECT).unwrap(),
        Some(report)
    );
    assert_eq!(fixture.store.drift_calls(PROJECT).unwrap().len(), 1);
}

#[tokio::test]
async fn reintenta_con_el_motivo_y_conserva_las_demas_capacidades() {
    let fixture = fixture(&[("a", &["Uno"]), ("b", &["Uno"]), ("c", &["Uno"])]);
    fixture.runner.reply_json(
        "drift:a",
        differences(vec![difference("Otro", "missing", "low", json!([]))]),
    );
    fixture.runner.reply_json("drift:a", differences(vec![]));
    fixture
        .runner
        .reply_error("drift:b", AgentError::InvalidReply("sin JSON".to_owned()));
    fixture.runner.reply_json("drift:b", json!({"otra": 1}));
    fixture
        .runner
        .reply_error("drift:c", AgentError::Failed("se cayó".to_owned()));

    let report = check(&fixture).await.unwrap();

    let errors: Vec<Option<&str>> = report
        .capabilities
        .iter()
        .map(|item| item.error.as_deref())
        .collect();
    assert_eq!(
        errors,
        [
            None,
            Some("El agente no dio una respuesta que se pueda comprobar."),
            Some("El agente falló: se cayó"),
        ]
    );
    let retry = fixture.runner.requests_for("drift:a").remove(1).prompt;
    assert!(
        retry.contains("Tu respuesta anterior no se pudo usar"),
        "{retry}"
    );
    let retry = fixture.runner.requests_for("drift:b").remove(1).prompt;
    assert!(retry.contains("sin JSON"), "{retry}");
    assert_eq!(report.calls.len(), 5);
    assert_eq!(report.calls.iter().filter(|call| !call.ok).count(), 2);
}

#[tokio::test]
async fn sin_modelo_no_empieza_las_que_faltan() {
    let fixture = fixture(&[("a", &["Uno"]), ("b", &["Uno"]), ("c", &["Uno"])]);
    // Las dos primeras van a la vez; la segunda acaba después.
    fixture.runner.push(
        "drift:a",
        FakeStep::Delay {
            duration: Duration::from_millis(20),
            reply: Err(AgentError::ModelUnavailable("no existe".to_owned())),
        },
    );
    fixture.runner.push(
        "drift:b",
        FakeStep::Delay {
            duration: Duration::from_millis(200),
            reply: Ok(agent_reply_json(differences(vec![]))),
        },
    );

    let report = check(&fixture).await.unwrap();

    let expected = "El modelo no está disponible: no existe";
    assert_eq!(report.capabilities[0].error.as_deref(), Some(expected));
    assert_eq!(report.capabilities[1].error, None);
    assert_eq!(report.capabilities[2].error.as_deref(), Some(expected));
    assert!(fixture.runner.requests_for("drift:c").is_empty());
}

#[tokio::test]
async fn si_todas_fallan_no_se_guarda_informe() {
    let fixture = fixture(&[("a", &["Uno"]), ("b", &["Uno"]), ("vacia", &[])]);
    fixture
        .runner
        .reply_error("drift:a", AgentError::Failed("primero".to_owned()));
    fixture
        .runner
        .reply_error("drift:b", AgentError::Failed("segundo".to_owned()));

    let error = check(&fixture).await.unwrap_err();

    assert!(
        matches!(&error, CoreError::DriftFailed(text) if text == "El agente falló: primero"),
        "{error}"
    );
    assert_eq!(fixture.store.load_drift_report(PROJECT).unwrap(), None);
    assert_eq!(fixture.store.drift_calls(PROJECT).unwrap().len(), 2);
    assert!(!work_dir(&fixture).exists());
}

#[tokio::test]
async fn sin_especificaciones_no_llama_a_nadie() {
    let fixture = Fixture::with_config();
    assert!(matches!(check(&fixture).await, Err(CoreError::NoSpecs)));
    assert!(fixture.runner.requests().is_empty());
    assert!(!work_dir(&fixture).exists());
}

#[tokio::test]
async fn con_el_bloqueo_tomado_no_hace_nada() {
    let fixture = fixture(&[("a", &["Uno"])]);
    let lock = fixture.store.lock_drift(PROJECT).unwrap();
    assert!(matches!(check(&fixture).await, Err(CoreError::Busy)));
    assert!(fixture.runner.requests().is_empty());
    drop(lock);
}

#[tokio::test]
async fn cancelar_conserva_el_informe_anterior() {
    let fixture = fixture(&[("a", &["Uno"])]);
    fixture.runner.reply_json("drift:a", differences(vec![]));
    let previous = check(&fixture).await.unwrap();

    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "drift:a",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let stopper = async {
        started.notified().await;
        cancel.cancel();
    };
    let (result, ()) = tokio::join!(check_with(&fixture, &cancel), stopper);

    assert!(matches!(result, Err(CoreError::Cancelled)));
    assert_eq!(
        fixture.store.load_drift_report(PROJECT).unwrap(),
        Some(previous)
    );
    assert_eq!(fixture.store.drift_calls(PROJECT).unwrap().len(), 2);
    assert!(!work_dir(&fixture).exists());
}

#[test]
fn recover_termina_procesos_y_borra_la_copia_salvo_si_esta_ocupada() {
    let fixture = Fixture::with_config();
    let dir = fixture.store.drift_dir(PROJECT).unwrap();
    let lock = fixture.store.lock_drift(PROJECT).unwrap();
    fs::create_dir_all(dir.join("work/work")).unwrap();
    fs::create_dir_all(dir.join("procs")).unwrap();
    let mut child = Command::new("/bin/sleep")
        .arg("30")
        .stdout(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap();
    let pid = child.id().to_string();
    let output = Command::new("ps")
        .env("LC_ALL", "C")
        .args(["-o", "lstart=", "-p", &pid])
        .output()
        .unwrap();
    let started = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    fs::write(
        dir.join(format!("procs/{pid}.json")),
        serde_json::to_vec(&json!({"pgid": child.id(), "startedAt": started})).unwrap(),
    )
    .unwrap();

    fixture.engine.recover();
    assert!(dir.join("work").exists());

    drop(lock);
    fixture.engine.recover();
    assert!(!dir.join("work").exists());
    assert!(!child.wait().unwrap().success());
}

// ---------------------------------------------------------------------------
// Cambios que solo corrigen especificaciones
// ---------------------------------------------------------------------------

fn spec_only_draft() -> Value {
    draft_json("corregir-espec", "Corregir la especificación", vec![])
}

#[tokio::test]
async fn un_cambio_solo_de_especificaciones_llega_a_la_entrega() {
    let fixture = Fixture::with_config();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "rota".to_owned(),
        command: "false".to_owned(),
        fix: None,
    }];
    fixture.runner.reply_json("drafter", spec_only_draft());
    fixture.push_happy_reviews();
    let run = fixture.start("Corrige la especificación", project);
    let run = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(run.phase, Phase::AwaitingSpec, "help: {:?}", run.help);
    let work = fixture.store.workspace_dir(&run.id).unwrap().join("work");
    assert_eq!(
        fs::read_to_string(work.join("openspec/changes/corregir-espec/tasks.md")).unwrap(),
        "No hay tareas de código: el cambio solo corrige especificaciones.\n"
    );

    let tree = fixture.engine.approval_tree(&run.id).await.unwrap();
    let run = fixture
        .engine
        .decide(&run.id, Decision::Approve { tree })
        .await
        .unwrap();
    assert_eq!(run.phase, Phase::AwaitingResult);
    let result = run.result.as_ref().unwrap();
    assert!(!result.files.is_empty());
    assert!(result
        .files
        .iter()
        .all(|file| file.path.starts_with("openspec/")));
    assert!(!result.checks[0].passed);
    assert!(result.checks[0].failed_before);
    fixture.engine.approval_view(&run.id).await.unwrap();

    let tree = fixture.engine.approval_tree(&run.id).await.unwrap();
    fixture
        .engine
        .decide(&run.id, Decision::Approve { tree })
        .await
        .unwrap();
    let run = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(run.phase, Phase::Delivered, "help: {:?}", run.help);
    let branch = format!("harness/{}", run.id);
    git_ok(&fixture.repo, &["rev-parse", "--verify", &branch]);
    assert!(fixture.runner.requests_for("implementer").is_empty());
    assert!(fixture.runner.requests_for("diff").is_empty());
}

#[tokio::test]
async fn con_codigo_ya_hecho_la_propuesta_sin_tareas_no_vale() {
    let fixture = Fixture::with_config();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let run = fixture.start("Petición", fixture.project());
    let run = advance_ok(&fixture.engine, &run.id).await;
    let tree = fixture.engine.approval_tree(&run.id).await.unwrap();
    fixture
        .engine
        .decide(&run.id, Decision::Approve { tree })
        .await
        .unwrap();
    fixture.runner.push(
        "implementer",
        FakeStep::Act {
            action: Arc::new(|req| write_file(&req.cwd, "src/app.js", "export const total = 1;\n")),
            reply: Ok(agent_reply_json(json!({}))),
        },
    );
    fixture.push_happy_diff();
    let run = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(run.phase, Phase::AwaitingResult, "help: {:?}", run.help);

    let tree = fixture.engine.approval_tree(&run.id).await.unwrap();
    fixture
        .engine
        .decide(
            &run.id,
            Decision::RequestChanges {
                tree,
                comment: "Ajusta lo especificado".to_owned(),
                scope: Scope::Spec,
                skip_review: false,
            },
        )
        .await
        .unwrap();
    fixture.runner.reply_json("drafter", spec_only_draft());
    fixture.runner.reply_json("drafter", spec_only_draft());
    let run = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(run.phase, Phase::NeedsHelp);
    assert!(run.help.unwrap().detail.contains("al menos una tarea"));
}
