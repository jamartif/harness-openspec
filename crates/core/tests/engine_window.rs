mod common;
use common::*;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use harness_agents::{AgentError, AgentReply, Usage};
use harness_core::{Check, CoreError, Decision, Phase, ProjectConfig, Run};
use harness_workspace::Workspace;
use serde_json::json;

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

async fn to_awaiting_spec(fixture: &Fixture, draft: serde_json::Value) -> Run {
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    done
}

async fn approve_spec(fixture: &Fixture, id: &str) -> Run {
    let tree = fixture.engine.approval_tree(id).await.unwrap();
    fixture
        .engine
        .decide(id, Decision::Approve { tree })
        .await
        .unwrap()
}

async fn to_awaiting_result(
    fixture: &Fixture,
    project: ProjectConfig,
    rel: &'static str,
    content: &'static str,
) -> Run {
    let draft = draft_json("cambio", "Cambio", vec![task_json("Uno", "Hazlo.", &[rel])]);
    let run = to_awaiting_spec_with_project(fixture, draft, project).await;
    let id = run.id.clone();
    approve_spec(fixture, &id).await;
    fixture
        .runner
        .push("implementer", edit_step(vec![(rel, content)]));
    fixture.push_happy_diff();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingResult, "help: {:?}", done.help);
    done
}

async fn to_awaiting_spec_with_project(
    fixture: &Fixture,
    draft: serde_json::Value,
    project: ProjectConfig,
) -> Run {
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();
    let run = fixture.start("Petición", project);
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    done
}

#[tokio::test]
async fn vista_de_aprobacion_lee_commit_orden_documentos_y_sin_bloqueo() {
    let fixture = Fixture::with_config();
    let mut draft = draft_json_with_proposal(
        "cambio",
        "Cambio",
        "## Why\n\nPropuesta original.\n",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    draft["design"] = json!("## Design\n\nDiseño original.\n");
    let waiting = to_awaiting_spec(&fixture, draft).await;
    let id = waiting.id.clone();

    let workspace_dir = fixture.store.workspace_dir(&id).unwrap();
    let ws = Workspace::open(&workspace_dir);
    let work = ws.work();
    let outside = fixture.tmp_path().join("secreto-externo.txt");
    fs::write(&outside, "SECRETO-EXTERNO\n").unwrap();
    write_file(
        &work,
        "openspec/changes/cambio/specs/zeta/spec.md",
        "## spec zeta\n",
    );
    write_file(&work, "openspec/changes/cambio/aaa.md", "aaa\n");
    write_file(&work, "openspec/changes/cambio/zzz.md", "zzz\n");
    fs::write(
        work.join("openspec/changes/cambio/binario.md"),
        b"antes\xffdespues\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(&outside, work.join("openspec/changes/cambio/enlace.md")).unwrap();
    write_file(
        &work,
        "openspec/changes/otro/fuera.md",
        "FUERA-DEL-CAMBIO\n",
    );
    let new_head = ws.commit("documentos extra").await.unwrap();

    let mut saved = fixture.store.load(&id).unwrap();
    saved.head = Some(new_head);
    fixture.store.save(&saved).unwrap();

    // Cambios en la carpeta sin commit: no deben aparecer en la vista.
    write_file(
        &work,
        "openspec/changes/cambio/proposal.md",
        "NO-DEBE-APARECER\n",
    );
    write_file(&work, "openspec/changes/cambio/colado.md", "COLADO\n");

    // Con el bloqueo ocupado, la lectura no debe pedirlo ni fallar.
    let guard = fixture.store.lock(&id).unwrap();
    let view = fixture.engine.approval_view(&id).await.unwrap();
    drop(guard);

    assert_eq!(view.run, saved);
    assert_eq!(
        view.tree,
        git_ok(&work, &["rev-parse", "HEAD^{tree}"]).trim()
    );
    assert!(view.patch.is_none());
    let paths: Vec<&str> = view.documents.iter().map(|doc| doc.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "proposal.md",
            "specs/mejora/spec.md",
            "specs/zeta/spec.md",
            "design.md",
            "tasks.md",
            ".openspec.yaml",
            "aaa.md",
            "binario.md",
            "zzz.md",
        ]
    );
    let proposal = view
        .documents
        .iter()
        .find(|doc| doc.path == "proposal.md")
        .unwrap();
    assert_eq!(proposal.content, "## Why\n\nPropuesta original.\n");
    let binary = view
        .documents
        .iter()
        .find(|doc| doc.path == "binario.md")
        .unwrap();
    assert_eq!(binary.content, "antes\u{FFFD}despues\n");
    for document in &view.documents {
        assert!(!document.path.contains("colado"));
        assert!(!document.path.contains("enlace"));
        assert!(!document.path.contains("fuera"));
        assert!(!document.content.contains("NO-DEBE-APARECER"));
        assert!(!document.content.contains("COLADO"));
        assert!(!document.content.contains("SECRETO-EXTERNO"));
        assert!(!document.content.contains("FUERA-DEL-CAMBIO"));
    }

    let approved = fixture
        .engine
        .decide(
            &id,
            Decision::Approve {
                tree: view.tree.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        approved.phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    assert!(matches!(
        fixture.engine.approval_view(&id).await,
        Err(CoreError::WrongPhase)
    ));
}

#[tokio::test]
async fn vista_caduca_si_head_no_es_el_de_la_ejecucion() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    assert!(matches!(
        fixture.engine.approval_view(&id).await,
        Err(CoreError::WrongPhase)
    ));

    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let waiting = to_awaiting_spec(&fixture, draft).await;
    let id = waiting.id.clone();
    let ws = Workspace::open(fixture.store.workspace_dir(&id).unwrap());
    write_file(&ws.work(), "extra.txt", "cambia head\n");
    ws.commit("otro commit").await.unwrap();
    assert!(matches!(
        fixture.engine.approval_view(&id).await,
        Err(CoreError::StaleApproval)
    ));
    assert_eq!(fixture.store.load(&id).unwrap().phase, Phase::AwaitingSpec);
}

#[tokio::test]
async fn vista_de_resultado_trae_patch_y_tests_ampliados() {
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft).await;
    let id = run.id.clone();
    approve_spec(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        FakeStep::Act {
            action: Arc::new(|req| {
                write_file(&req.cwd, "src/app.js", "export const total = 20;\n");
                fs::write(req.cwd.join("tests/app.test.js"), "// prueba\n// añadido\n").unwrap();
            }),
            reply: text_reply(),
        },
    );
    fixture.push_happy_diff();
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        waiting.help
    );

    let view = fixture.engine.approval_view(&id).await.unwrap();
    assert_eq!(view.run, waiting);
    let result = view.run.result.as_ref().unwrap();
    assert!(
        result.modified_tests.is_empty(),
        "{:?}",
        result.modified_tests
    );
    assert_eq!(result.extended_tests, vec!["tests/app.test.js".to_owned()]);
    let patch = view.patch.as_ref().expect("el resultado debe traer diff");
    assert!(patch.contains("+// añadido"), "{patch}");
    assert_eq!(
        view.tree,
        git_ok(
            &Workspace::open(fixture.store.workspace_dir(&id).unwrap()).work(),
            &["rev-parse", "HEAD^{tree}"]
        )
        .trim()
    );
}

#[tokio::test]
async fn vista_de_aprobacion_trae_cambios_de_especificaciones_en_las_dos_fases() {
    const CURRENT: &str = "## Requirements\n\n### Requirement: Mejora\n\nEl sistema SHALL aplicar una mejora.\n\n#### Scenario: Uso\n\n- **WHEN** se usa\n- **THEN** funciona\n";
    const DELTA: &str = "## MODIFIED Requirements\n\n### Requirement: Mejora\n\nEl sistema SHALL aplicar una mejora.\n\n#### Scenario: Uso\n\n- **WHEN** se usa\n- **THEN** funciona distinto\n";
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        ("openspec/specs/mejora/spec.md", CURRENT),
    ]);
    let mut draft = draft_json_with_proposal(
        "cambio",
        "Cambio",
        "## Why\n\nPropuesta.\n",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    draft["specs"][0]["content"] = json!(DELTA);
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);

    let expected = harness_core::SpecChange {
        capability: "mejora".to_owned(),
        requirement: "Mejora".to_owned(),
        kind: harness_core::SpecChangeKind::Modified,
        before: "### Requirement: Mejora\n\nEl sistema SHALL aplicar una mejora.\n\n#### Scenario: Uso\n\n- **WHEN** se usa\n- **THEN** funciona".to_owned(),
        after: "### Requirement: Mejora\n\nEl sistema SHALL aplicar una mejora.\n\n#### Scenario: Uso\n\n- **WHEN** se usa\n- **THEN** funciona distinto".to_owned(),
    };
    let spec_view = fixture.engine.approval_view(&id).await.unwrap();
    assert_eq!(spec_view.spec_changes, vec![expected.clone()]);

    approve_spec(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        edit_step(vec![("src/app.js", "export const total = 20;\n")]),
    );
    fixture.push_happy_diff();
    let result_run = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        result_run.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        result_run.help
    );
    let result_view = fixture.engine.approval_view(&id).await.unwrap();
    assert_eq!(result_view.spec_changes, vec![expected]);
    assert!(result_view.patch.is_some());
}

#[tokio::test]
async fn tests_con_permisos_o_renombrados_fuera_se_destacan() {
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        ("test/pago.test.js", "// pago\n"),
    ]);
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let run = to_awaiting_spec(&fixture, draft).await;
    let id = run.id.clone();
    approve_spec(&fixture, &id).await;
    fixture.runner.push(
        "implementer",
        FakeStep::Act {
            action: Arc::new(|req| {
                write_file(&req.cwd, "src/app.js", "export const total = 20;\n");
                fs::set_permissions(
                    req.cwd.join("tests/app.test.js"),
                    fs::Permissions::from_mode(0o755),
                )
                .unwrap();
                fs::create_dir_all(req.cwd.join("viejo")).unwrap();
                fs::rename(
                    req.cwd.join("test/pago.test.js"),
                    req.cwd.join("viejo/pago.js"),
                )
                .unwrap();
            }),
            reply: text_reply(),
        },
    );
    fixture.push_happy_diff();
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        waiting.phase,
        Phase::AwaitingResult,
        "help: {:?}",
        waiting.help
    );
    let result = waiting.result.unwrap();
    assert_eq!(
        result.modified_tests,
        vec![
            "tests/app.test.js".to_owned(),
            "test/pago.test.js → viejo/pago.js".to_owned()
        ]
    );
    assert!(result.extended_tests.is_empty());
}

#[tokio::test]
async fn clean_borra_copia_entregada_avisa_si_falla_y_es_idempotente() {
    let fixture = Fixture::with_config();
    let run = to_awaiting_result(&fixture, fixture.project(), "src/app.js", "entregado\n").await;
    let id = run.id.clone();
    let reviews = fixture.store.reviews_dir(&id).unwrap();
    assert!(reviews.exists());
    fs::set_permissions(&reviews, fs::Permissions::from_mode(0o500)).unwrap();

    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    fixture
        .engine
        .decide(&id, Decision::Approve { tree })
        .await
        .unwrap();
    let delivered = advance_ok(&fixture.engine, &id).await;
    assert_eq!(
        delivered.phase,
        Phase::Delivered,
        "help: {:?}",
        delivered.help
    );
    assert!(delivered.help.is_none());
    assert!(!fixture.store.workspace_dir(&id).unwrap().exists());
    assert!(reviews.exists(), "el borrado debía fallar en reviews");
    let events = events_text(&fixture.store, &id);
    assert!(events.contains("No se pudo borrar reviews"), "{events}");
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::Delivered);
    assert!(saved.result.is_some());

    let guard = fixture.store.lock(&id).unwrap();
    assert!(matches!(
        fixture.engine.clean(&id).await,
        Err(CoreError::Busy)
    ));
    drop(guard);

    fs::set_permissions(&reviews, fs::Permissions::from_mode(0o700)).unwrap();
    fixture.engine.clean(&id).await.unwrap();
    assert!(!reviews.exists());
    fixture.engine.clean(&id).await.unwrap();
    assert_eq!(fixture.store.load(&id).unwrap().phase, Phase::Delivered);

    let advancing = advance_ok(&fixture.engine, &id).await;
    assert_eq!(advancing.phase, Phase::Delivered);
    assert_eq!(fixture.store.load(&id).unwrap().phase, Phase::Delivered);

    let other = fixture.start("Otra", fixture.project());
    assert!(matches!(
        fixture.engine.clean(&other.id).await,
        Err(CoreError::WrongPhase)
    ));
    assert!(fixture.store.workspace_dir(&other.id).unwrap().exists());
}

fn spawn_sleeper() -> Child {
    let mut command = Command::new("/bin/sleep");
    command.arg("30");
    command.stdout(Stdio::null());
    command.stderr(Stdio::null());
    command.stdin(Stdio::null());
    command.process_group(0);
    command.spawn().unwrap()
}

fn register_proc(child: &Child, procs: &Path) -> PathBuf {
    let pid = child.id().to_string();
    let output = Command::new("ps")
        .env("LC_ALL", "C")
        .args(["-o", "lstart=", "-p", &pid])
        .output()
        .unwrap();
    let started = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    assert!(!started.is_empty());
    fs::create_dir_all(procs).unwrap();
    let path = procs.join(format!("{pid}.json"));
    fs::write(
        &path,
        serde_json::to_vec(&json!({"pgid": child.id() as i32, "startedAt": started})).unwrap(),
    )
    .unwrap();
    path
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

#[tokio::test]
async fn recover_termina_huerfanos_si_el_bloqueo_esta_libre_y_avisa_de_sueltos() {
    let fixture = Fixture::with_config();

    let run1 = fixture.start("Uno", fixture.project());
    let id1 = run1.id.clone();
    let mut child1 = spawn_sleeper();
    let proc1 = register_proc(&child1, &fixture.store.procs_dir(&id1).unwrap());

    let run2 = fixture.start("Dos", fixture.project());
    let id2 = run2.id.clone();
    let mut child2 = spawn_sleeper();
    let proc2 = register_proc(&child2, &fixture.store.procs_dir(&id2).unwrap());
    let guard = fixture.store.lock(&id2).unwrap();

    let bad_id = "20261224-101112-ffff";
    let bad_dir = fixture.store.run_dir(bad_id).unwrap();
    fs::create_dir_all(&bad_dir).unwrap();
    fs::write(bad_dir.join("run.json"), "{dañado").unwrap();

    let delivered_run = fixture.start("Tres", fixture.project());
    let delivered_id = delivered_run.id.clone();
    let mut delivered = fixture.store.load(&delivered_id).unwrap();
    delivered.phase = Phase::Delivered;
    fixture.store.save(&delivered).unwrap();

    let pending = fixture.engine.recover();
    assert_eq!(pending, vec![delivered_id.clone()]);

    child1.wait().unwrap();
    assert!(!process_alive(child1.id()));
    assert!(!proc1.exists());
    assert_eq!(fixture.store.load(&id1).unwrap().phase, Phase::Preparing);

    assert!(proc2.exists(), "con el bloqueo ocupado no debe tocarlo");
    assert!(child2.try_wait().unwrap().is_none());
    let bad_events = fs::read_to_string(bad_dir.join("events.jsonl")).unwrap_or_default();
    assert!(
        bad_events.contains("No se pudo leer la ejecución"),
        "{bad_events}"
    );

    drop(guard);
    assert_eq!(fixture.engine.recover(), vec![delivered_id.clone()]);
    child2.wait().unwrap();
    assert!(!process_alive(child2.id()));
    assert!(!proc2.exists());

    fixture.engine.clean(&delivered_id).await.unwrap();
    assert!(fixture.engine.recover().is_empty());
}

#[tokio::test]
async fn retry_con_proyecto_corrige_preparacion_fallida() {
    let fixture = Fixture::with_config();
    let mut bad = fixture.project();
    bad.setup = vec!["echo 'preparación rota' >&2; exit 2".to_owned()];
    let run = fixture.start("Petición", bad.clone());
    let id = run.id.clone();
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.clone().unwrap();
    assert_eq!(help.resume_phase, Phase::Preparing);

    let run_json = fixture.store.run_dir(&id).unwrap().join("run.json");
    let before_disk = fs::read(&run_json).unwrap();
    let before_events = fixture.store.events(&id).unwrap().len();
    let mut other = bad.clone();
    other.repo = fixture.tmp_path().join("otro-repo");
    assert!(matches!(
        fixture.engine.retry(&id, None, Some(other), None).await,
        Err(CoreError::WrongPhase)
    ));
    assert_eq!(fixture.store.load(&id).unwrap(), failed);
    assert_eq!(fs::read(&run_json).unwrap(), before_disk);
    assert_eq!(fixture.store.events(&id).unwrap().len(), before_events);

    let mut fixed = bad.clone();
    fixed.setup = vec!["echo 'preparación corregida'".to_owned()];
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let retried = fixture
        .engine
        .retry(&id, None, Some(fixed.clone()), None)
        .await
        .unwrap();
    assert_eq!(retried.phase, Phase::Preparing);
    assert!(retried.help.is_none());
    assert_eq!(retried.project, fixed);
    assert_eq!(fixture.store.load(&id).unwrap(), retried);

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(done.project, fixed);
}

#[tokio::test]
async fn retry_con_proyecto_en_otra_fase_solo_actualiza_arreglos() {
    let fixture = Fixture::with_config();
    let mut project = fixture.project();
    project.checks = vec![Check {
        name: "formato".to_owned(),
        command: "exit 0".to_owned(),
        fix: None,
    }];
    let run = fixture.start("Petición", project.clone());
    let id = run.id.clone();
    fixture.runner.reply_error(
        "drafter",
        AgentError::Failed("fallo del redactor".to_owned()),
    );
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    assert_eq!(failed.help.as_ref().unwrap().resume_phase, Phase::Drafting);

    let mut changed = project.clone();
    changed.setup = vec!["echo distinto".to_owned()];
    changed.check_timeout_secs = 999;
    let mut renamed = changed.checks[0].clone();
    renamed.name = "otra".to_owned();
    renamed.fix = Some("no debe copiarse".to_owned());
    changed.checks.push(renamed);
    changed.checks[0].fix = Some("formato --arreglar".to_owned());

    let retried = fixture
        .engine
        .retry(&id, None, Some(changed), None)
        .await
        .unwrap();
    assert_eq!(retried.phase, Phase::Drafting);
    assert!(!retried.retry_edits);
    assert!(retried.help.is_none());
    assert_eq!(retried.project.setup, project.setup);
    assert_eq!(
        retried.project.check_timeout_secs,
        project.check_timeout_secs
    );
    assert_eq!(retried.project.checks.len(), 1);
    assert_eq!(retried.project.checks[0].command, project.checks[0].command);
    assert_eq!(
        retried.project.checks[0].fix.as_deref(),
        Some("formato --arreglar")
    );
    assert_eq!(fixture.store.load(&id).unwrap(), retried);

    let mut other = project.clone();
    other.repo = fixture.tmp_path().join("otro-repo");
    assert!(matches!(
        fixture.engine.retry(&id, None, Some(other), None).await,
        Err(CoreError::WrongPhase)
    ));
    assert_eq!(fixture.store.load(&id).unwrap(), retried);
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

#[test]
fn ejecucion_que_cambia_durante_la_lectura_da_stale() {
    let tmp = tempfile::tempdir().unwrap();
    let wrapper_dir = tmp.path().join("bin");
    let control = tmp.path().join("control");
    fs::create_dir_all(&wrapper_dir).unwrap();
    fs::create_dir_all(&control).unwrap();
    let real_git = git_bin();
    let script = format!(
        "#!/bin/sh\n\
         if [ -f {arm} ]; then\n\
           for arg in \"$@\"; do\n\
             if [ \"$arg\" = \"cat-file\" ]; then\n\
               cp {alt} \"$HARNESS_STALE_RUNJSON\" 2>/dev/null || true\n\
               rm -f {arm}\n\
               break\n\
             fi\n\
           done\n\
         fi\n\
         exec {git} \"$@\"\n",
        arm = shell_quote(&control.join("arm").to_string_lossy()),
        alt = shell_quote(&control.join("alt.json").to_string_lossy()),
        git = shell_quote(&real_git.to_string_lossy()),
    );
    let wrapper = wrapper_dir.join("git");
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();

    let mut dirs = vec![wrapper_dir];
    for dir in std::env::split_paths(&test_path()) {
        dirs.push(dir);
    }
    let path = std::env::join_paths(dirs).unwrap();
    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .arg("stale_child")
        .arg("--exact")
        .arg("--nocapture")
        .env("HARNESS_CORE_CHILD", "approval-stale")
        .env("HARNESS_TEST_CONTROL", &control)
        .env("PATH", path)
        .env("HOME", tmp.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "el hijo falló:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn stale_child() {
    if std::env::var("HARNESS_CORE_CHILD").ok().as_deref() != Some("approval-stale") {
        return;
    }
    let control =
        PathBuf::from(std::env::var_os("HARNESS_TEST_CONTROL").expect("HARNESS_TEST_CONTROL"));
    let fixture = Fixture::with_config();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let waiting = to_awaiting_spec(&fixture, draft).await;
    let id = waiting.id.clone();
    let run_json = fixture.store.run_dir(&id).unwrap().join("run.json");
    let mut altered = waiting.clone();
    altered.request = "Petición cambiada a mitad de lectura".to_owned();
    fs::write(
        control.join("alt.json"),
        serde_json::to_vec_pretty(&altered).unwrap(),
    )
    .unwrap();
    std::env::set_var("HARNESS_STALE_RUNJSON", &run_json);
    fs::write(control.join("arm"), "1").unwrap();

    let result = fixture.engine.approval_view(&id).await;
    assert!(
        matches!(result, Err(CoreError::StaleApproval)),
        "{result:?}"
    );
    assert_eq!(fixture.store.load(&id).unwrap().request, altered.request);
}
