mod common;
use common::*;

use std::fs;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use harness_agents::Access;
use harness_core::{
    CoreError, Decision, Depth, Phase, Review, ReviewKind, Run, RunKind, Scope, ScopeChoice,
    ScopeDecision,
};
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const VIGENTE_SPEC: &str = "## Requirements\n\n### Requirement: Envío\n\nSolo la regla vigente SHALL desaparecer.\n\n#### Scenario: Pedido\n\n- **WHEN** se pide\n- **THEN** se aplica\n";

const DELTA_SPEC: &str = "## MODIFIED Requirements\n\n### Requirement: Envío\n\nSHALL aplicar algo distinto.\n\n#### Scenario: Nuevo\n\n- **WHEN** se usa\n- **THEN** funciona\n";

fn fixture_with_vigente() -> Fixture {
    Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        ("openspec/specs/mejora/spec.md", VIGENTE_SPEC),
    ])
}

fn draft_with_spec(capability: &str, content: &str) -> Value {
    let mut draft = draft_json(
        "envio-gratis",
        "Envío gratis",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    draft["specs"] = json!([{"capability": capability, "content": content}]);
    draft
}

fn scope_json(goal: &str) -> Value {
    json!({
        "goal": goal,
        "included": ["Envío gratis desde 50 euros"],
        "excluded": ["Cupones de descuento"],
        "alternatives": [
            {"name": "Regla fija", "description": "Un importe en el código", "tradeoffs": "Simple"},
            {"name": "Ajuste", "description": "Un importe editable", "tradeoffs": "Más trabajo"}
        ],
        "recommended": 0,
        "questions": [
            {"question": "¿Con impuestos?", "assumption": "Con impuestos"},
            {"question": "¿Solo península?", "assumption": "Toda España"}
        ]
    })
}

fn draft() -> Value {
    let mut draft = draft_json(
        "envio-gratis",
        "Envío gratis",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    draft["overview"] = json!({"why": "Para vender más.", "what": "Envío sin coste."});
    draft
}

fn start_full(fixture: &Fixture, kind: RunKind) -> Run {
    fixture
        .engine
        .start(harness_core::NewRun {
            request: "Añade envío gratis".to_owned(),
            project: fixture.project(),
            models: harness_core::Models::default(),
            kind,
            depth: Depth::Full,
            skills: Vec::new(),
            agents: Vec::new(),
            corrects: None,
        })
        .unwrap()
}

fn push_full_reviews(fixture: &Fixture) {
    for function in ["comprehension", "simplicity", "design", "readiness"] {
        fixture
            .runner
            .reply_json(function, review_json("Bien.", vec![]));
    }
}

async fn awaiting_scope(fixture: &Fixture) -> Run {
    let run = start_full(fixture, RunKind::Change);
    fixture.runner.reply_json("scope", scope_json("Vender más"));
    let run = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(run.phase, Phase::AwaitingScope, "help: {:?}", run.help);
    run
}

fn approve(revision: u32, alternative: usize, answers: &[&str]) -> ScopeChoice {
    ScopeChoice::Approve {
        revision,
        decision: ScopeDecision {
            alternative,
            answers: answers.iter().map(|answer| (*answer).to_owned()).collect(),
            comment: String::new(),
        },
    }
}

async fn awaiting_spec(fixture: &Fixture) -> Run {
    let run = awaiting_scope(fixture).await;
    fixture
        .engine
        .decide_scope(&run.id, approve(1, 0, &["", ""]))
        .await
        .unwrap();
    fixture.runner.reply_json("drafter", draft());
    push_full_reviews(fixture);
    let run = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(run.phase, Phase::AwaitingSpec, "help: {:?}", run.help);
    run
}

/// Guarda los archivos que ve cada revisor en el momento de la llamada.
type Seen = Arc<Mutex<Vec<(String, Vec<String>)>>>;

fn watch_review(fixture: &Fixture, function: &'static str, seen: &Seen) {
    let seen = seen.clone();
    fixture.runner.push(
        function,
        FakeStep::Act {
            action: Arc::new(move |req| {
                seen.lock()
                    .unwrap()
                    .push((function.to_owned(), list_files(&req.cwd)));
            }),
            reply: Ok(agent_reply_json(review_json("Bien.", vec![]))),
        },
    );
}

fn files_of(seen: &Seen, function: &str) -> Vec<String> {
    seen.lock()
        .unwrap()
        .iter()
        .find(|(name, _)| name == function)
        .map(|(_, files)| files.clone())
        .unwrap()
}

const CHANGE_FILES: [&str; 3] = ["proposal.md", "specs/mejora/spec.md", "tasks.md"];

fn with_change_files(extra: &[&str]) -> Vec<String> {
    let mut files: Vec<String> = CHANGE_FILES
        .iter()
        .chain(extra)
        .map(|file| (*file).to_owned())
        .collect();
    files.sort();
    files
}

fn without_openspec_yaml(files: Vec<String>) -> Vec<String> {
    files
        .into_iter()
        .filter(|file| file != ".openspec.yaml")
        .collect()
}

#[tokio::test]
async fn la_revision_rapida_no_cambia_prompts_llamadas_ni_archivos() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Añade envío gratis", fixture.project());
    let seen = Seen::default();
    fixture.runner.reply_json("drafter", draft());
    watch_review(&fixture, "comprehension", &seen);
    watch_review(&fixture, "design", &seen);

    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(done.depth, Depth::Quick);
    assert!(done.scoping.is_none());

    let requests = fixture.runner.requests();
    let functions: Vec<&str> = requests.iter().map(|item| item.function.as_str()).collect();
    assert_eq!(functions, ["drafter", "comprehension", "design"]);
    let base = harness_core::format_base("main", Some(&origin_head(&fixture.repo)));
    assert_eq!(
        requests[0].prompt,
        harness_core::draft_with_scope("Añade envío gratis", "", "", "", &base).unwrap()
    );
    assert!(!requests[0].prompt.contains("ALCANCE"));
    assert_eq!(
        requests[1].prompt,
        harness_core::review(ReviewKind::Comprehension).unwrap()
    );
    assert_eq!(
        requests[2].prompt,
        harness_core::review(ReviewKind::Design).unwrap()
    );
    assert_eq!(
        without_openspec_yaml(files_of(&seen, "comprehension")),
        with_change_files(&["resumen.md"])
    );
    assert_eq!(
        without_openspec_yaml(files_of(&seen, "design")),
        with_change_files(&["codigo/src/app.js"])
    );
    assert_eq!(done.calls.len(), 3);
}

#[tokio::test]
async fn el_alcance_se_pide_antes_de_redactar_y_lo_aprobado_llega_al_redactor() {
    let fixture = Fixture::with_config();
    let run = awaiting_scope(&fixture).await;
    let scoping = run.scoping.as_ref().unwrap();
    assert_eq!(scoping.revision, 1);
    assert_eq!(scoping.proposal.goal, "Vender más");
    assert!(scoping.decision.is_none());
    assert!(run.change.is_none());

    let analyst = fixture.runner.requests_for("scope").remove(0);
    assert_eq!(analyst.access, Access::ReadOnly);
    assert_eq!(analyst.choice, harness_core::Models::default().drafter);
    let base = harness_core::format_base("main", Some(&origin_head(&fixture.repo)));
    assert_eq!(
        analyst.prompt,
        harness_core::scope("Añade envío gratis", "", "", &base).unwrap()
    );
    assert!(fixture.runner.requests_for("drafter").is_empty());
    assert!(events_text(&fixture.store, &run.id).contains("Analista del alcance: inicio"));
    assert!(matches!(
        fixture.engine.approval_view(&run.id).await,
        Err(CoreError::WrongPhase)
    ));

    let decided = fixture
        .engine
        .decide_scope(&run.id, approve(1, 1, &["Sin impuestos", "  "]))
        .await
        .unwrap();
    assert_eq!(decided.phase, Phase::Drafting);
    assert!(events_text(&fixture.store, &run.id).contains("Alcance aprobado"));

    fixture.runner.reply_json("drafter", draft());
    push_full_reviews(&fixture);
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);

    let prompt = fixture.runner.requests_for("drafter").remove(0).prompt;
    for expected in [
        "ALCANCE APROBADO POR EL USUARIO",
        "Objetivo: Vender más",
        "- Envío gratis desde 50 euros",
        "- Cupones de descuento",
        "Cómo hacerlo: Ajuste.",
        "- ¿Con impuestos? Respuesta: Sin impuestos",
        "- ¿Solo península? Vale la suposición: Toda España",
    ] {
        assert!(prompt.contains(expected), "{expected}: {prompt}");
    }
    assert!(!prompt.contains("Cambios pedidos después"));
}

#[tokio::test]
async fn cuatro_revisores_con_sus_archivos_en_orden() {
    let fixture = Fixture::with_config();
    let run = awaiting_scope(&fixture).await;
    fixture
        .engine
        .decide_scope(&run.id, approve(1, 0, &["", ""]))
        .await
        .unwrap();
    fixture.runner.reply_json("drafter", draft());
    let seen = Seen::default();
    for function in ["comprehension", "simplicity", "design", "readiness"] {
        watch_review(&fixture, function, &seen);
    }
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);

    let kinds: Vec<ReviewKind> = done.spec_reviews.iter().map(|review| review.kind).collect();
    assert_eq!(
        kinds,
        [
            ReviewKind::Comprehension,
            ReviewKind::Simplicity,
            ReviewKind::Design,
            ReviewKind::Readiness,
        ]
    );
    assert!(done.spec_reviews.iter().all(|review| review.round == 1));
    let files = |name| without_openspec_yaml(files_of(&seen, name));
    assert_eq!(files("comprehension"), with_change_files(&["resumen.md"]));
    assert_eq!(
        files("simplicity"),
        with_change_files(&["alcance.md", "codigo/src/app.js", "peticion.md"])
    );
    assert_eq!(
        files("design"),
        with_change_files(&["alcance.md", "codigo/src/app.js"])
    );
    assert_eq!(
        files("readiness"),
        with_change_files(&["codigo/src/app.js"])
    );
    assert_eq!(
        fixture.runner.requests_for("design")[0].prompt,
        harness_core::review_design_full().unwrap()
    );
    for function in ["comprehension", "simplicity", "design", "readiness"] {
        let request = fixture.runner.requests_for(function).remove(0);
        assert_eq!(request.choice, harness_core::Models::default().reviewer);
    }
    assert_eq!(done.calls.len(), 6);
}

#[tokio::test]
async fn un_bloqueante_de_simplicidad_se_corrige_y_las_citas_del_alcance_valen() {
    let fixture = Fixture::with_config();
    let run = awaiting_scope(&fixture).await;
    fixture
        .engine
        .decide_scope(&run.id, approve(1, 0, &["", ""]))
        .await
        .unwrap();
    fixture.runner.reply_json("drafter", draft());
    fixture
        .runner
        .reply_json("comprehension", review_json("Bien.", vec![]));
    fixture.runner.reply_json(
        "simplicity",
        review_json("Sobra.", vec![finding_json(true, "Cupones de descuento")]),
    );
    fixture
        .runner
        .reply_json("design", review_json("Bien.", vec![]));
    fixture.runner.reply_json(
        "readiness",
        review_json("Bien.", vec![finding_json(true, "Cupones de descuento")]),
    );
    fixture.runner.reply_json("drafter", draft());
    push_full_reviews(&fixture);

    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(done.redrafted);
    let first: Vec<&Review> = done.spec_reviews.iter().filter(|r| r.round == 1).collect();
    assert!(first[1].findings[0].blocking);
    // Preparación no ve alcance.md: su cita no existe en lo revisado.
    assert!(!first[3].findings[0].blocking);
    assert_eq!(done.spec_reviews.len(), 8);
    assert!(fixture.runner.requests_for("drafter")[1]
        .prompt
        .contains("Cupones de descuento"));
}

#[tokio::test]
async fn otro_alcance_recibe_el_anterior_y_el_comentario() {
    let fixture = Fixture::with_config();
    let run = awaiting_scope(&fixture).await;
    let asked = fixture
        .engine
        .decide_scope(
            &run.id,
            ScopeChoice::RequestChanges {
                revision: 1,
                comment: "Sin ajustes nuevos".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(asked.phase, Phase::Scoping);
    assert!(events_text(&fixture.store, &run.id).contains("Otro alcance pedido"));

    fixture.runner.reply_json("scope", scope_json("Otro"));
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingScope);
    let scoping = done.scoping.unwrap();
    assert_eq!(scoping.revision, 2);
    assert_eq!(scoping.proposal.goal, "Otro");
    assert_eq!(scoping.feedback, None);

    let prompt = fixture.runner.requests_for("scope").remove(1).prompt;
    for expected in [
        "Vender más",
        "Regla fija (recomendada)",
        "Un importe editable",
        "¿Con impuestos?",
        "Sin ajustes nuevos",
    ] {
        assert!(prompt.contains(expected), "{expected}: {prompt}");
    }

    let stale = fixture
        .engine
        .decide_scope(&run.id, approve(1, 0, &["", ""]))
        .await;
    assert!(matches!(stale, Err(CoreError::StaleApproval)));
    for bad in [approve(2, 2, &["", ""]), approve(2, 0, &[""])] {
        let result = fixture.engine.decide_scope(&run.id, bad).await;
        assert!(matches!(result, Err(CoreError::NotFound(_))));
    }
    assert_eq!(
        fixture.store.load(&run.id).unwrap().phase,
        Phase::AwaitingScope
    );
    fixture
        .engine
        .decide_scope(&run.id, approve(2, 0, &["", ""]))
        .await
        .unwrap();
    let again = fixture
        .engine
        .decide_scope(&run.id, approve(2, 0, &["", ""]))
        .await;
    assert!(matches!(again, Err(CoreError::WrongPhase)));
}

#[tokio::test]
async fn un_alcance_no_valido_se_reintenta_y_a_la_segunda_pide_ayuda() {
    let fixture = Fixture::with_config();
    let run = start_full(&fixture, RunKind::Change);
    let mut invalid = scope_json("");
    invalid["recommended"] = json!(5);
    fixture.runner.reply_json("scope", invalid.clone());
    fixture.runner.reply_json("scope", invalid);

    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::NeedsHelp);
    let help = done.help.unwrap();
    assert_eq!(help.reason, "El alcance no es válido");
    assert!(help.detail.contains("goal no puede estar vacío"));
    assert!(help.detail.contains("recommended"));
    assert_eq!(help.resume_phase, Phase::Scoping);
    assert!(done.scoping.is_none());
    assert!(fixture.runner.requests_for("scope")[1]
        .prompt
        .contains("TU RESPUESTA ANTERIOR NO ES VÁLIDA"));

    fixture
        .engine
        .retry(&run.id, None, None, None)
        .await
        .unwrap();
    fixture.runner.reply_json("scope", scope_json("Vender más"));
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingScope);
}

#[tokio::test]
async fn cancelar_el_alcance_permite_reanudarlo() {
    let fixture = Fixture::with_config();
    let run = start_full(&fixture, RunKind::Change);
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "scope",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let id = run.id.clone();
    let token = cancel.clone();
    let advancing = tokio::spawn(async move { engine.advance(&id, &token, &|_| {}).await });
    started.notified().await;
    cancel.cancel();
    assert!(matches!(
        advancing.await.unwrap(),
        Err(CoreError::Cancelled)
    ));
    assert_eq!(fixture.store.load(&run.id).unwrap().phase, Phase::Scoping);

    fixture.runner.reply_json("scope", scope_json("Vender más"));
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingScope);
}

#[tokio::test]
async fn recover_termina_los_huerfanos_del_alcance() {
    let fixture = Fixture::with_config();
    let run = start_full(&fixture, RunKind::Change);
    let mut saved = fixture.store.load(&run.id).unwrap();
    saved.phase = Phase::Scoping;
    fixture.store.save(&saved).unwrap();

    let mut child = Command::new("/bin/sleep")
        .arg("30")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap();
    let pid = child.id().to_string();
    let output = Command::new("ps")
        .env("LC_ALL", "C")
        .args(["-o", "lstart=", "-p", &pid])
        .output()
        .unwrap();
    let procs = fixture.store.procs_dir(&run.id).unwrap();
    fs::create_dir_all(&procs).unwrap();
    let record = procs.join(format!("{pid}.json"));
    fs::write(
        &record,
        json!({
            "pgid": child.id(),
            "startedAt": String::from_utf8_lossy(&output.stdout).trim(),
        })
        .to_string(),
    )
    .unwrap();

    fixture.engine.recover();
    assert!(!record.exists());
    assert!(!child.wait().unwrap().success());
}

#[tokio::test]
async fn lo_pedido_despues_sobrevive_a_una_correccion_automatica() {
    let fixture = Fixture::with_config();
    let run = awaiting_spec(&fixture).await;
    let tree = fixture.engine.approval_tree(&run.id).await.unwrap();
    fixture
        .engine
        .decide(
            &run.id,
            Decision::RequestChanges {
                tree,
                comment: "Incluye también cupones".to_owned(),
                scope: Scope::Spec,
                skip_review: false,
            },
        )
        .await
        .unwrap();
    fixture.runner.reply_json("drafter", draft());
    fixture.runner.reply_json(
        "comprehension",
        review_json("Falta.", vec![finding_json(true, "Hace falta una mejora.")]),
    );
    for function in ["simplicity", "design", "readiness"] {
        fixture
            .runner
            .reply_json(function, review_json("Bien.", vec![]));
    }
    fixture.runner.reply_json("drafter", draft());
    push_full_reviews(&fixture);

    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(
        done.scoping.unwrap().amendments,
        ["Incluye también cupones"]
    );
    assert_eq!(fixture.runner.requests_for("scope").len(), 1);
    let drafts = fixture.runner.requests_for("drafter");
    assert_eq!(drafts.len(), 3);
    assert!(drafts[2]
        .prompt
        .contains("Cambios pedidos después; mandan sobre lo anterior:\n- Incluye también cupones"));
    let folder = drafts[0].cwd.parent().unwrap().parent().unwrap();
    let scope = fs::read_to_string(folder.join("reviews/3-design/alcance.md")).unwrap();
    assert!(scope.contains("Incluye también cupones"), "{scope}");
}

#[tokio::test]
async fn corregir_tras_un_fallo_tambien_anota_lo_pedido() {
    let fixture = Fixture::with_config();
    let run = awaiting_spec(&fixture).await;
    let mut saved = fixture.store.load(&run.id).unwrap();
    saved.phase = Phase::NeedsHelp;
    saved.help = Some(harness_core::Help {
        reason: "Falló".to_owned(),
        detail: "Salida".to_owned(),
        resume_phase: Phase::Implementing {
            task: 0,
            attempt: 2,
        },
        token_limit: false,
    });
    fixture.store.save(&saved).unwrap();
    let revised = fixture.engine.revise(&run.id, "Sin test").await.unwrap();
    assert_eq!(revised.scoping.unwrap().amendments, ["Sin test"]);
}

#[tokio::test]
async fn un_bug_pedido_como_completo_es_rapido() {
    let fixture = Fixture::with_config();
    let run = start_full(&fixture, RunKind::Bug);
    assert_eq!(run.depth, Depth::Quick);
}

#[tokio::test]
async fn la_revision_rapida_recibe_vigente_y_su_cita_vale() {
    let fixture = fixture_with_vigente();
    let run = fixture.start("Añade envío gratis", fixture.project());
    let draft = draft_with_spec("mejora", DELTA_SPEC);
    fixture.runner.reply_json("drafter", draft.clone());
    fixture
        .runner
        .reply_json("comprehension", review_json("Bien.", vec![]));
    fixture.runner.reply_json(
        "design",
        review_json(
            "Se pierde una regla.",
            vec![finding_json(
                true,
                "Solo la regla vigente SHALL desaparecer.",
            )],
        ),
    );
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let round1_design = done
        .spec_reviews
        .iter()
        .find(|review| review.round == 1 && review.kind == ReviewKind::Design)
        .unwrap();
    assert!(round1_design.findings[0].blocking);
    let reviews_root = fixture.store.reviews_dir(&run.id).unwrap();
    let design_files = list_files(&reviews_root.join("1-design"));
    assert!(
        design_files.contains(&"vigente/mejora.md".to_owned()),
        "{design_files:?}"
    );
    assert_eq!(
        fs::read_to_string(reviews_root.join("1-design/vigente/mejora.md")).unwrap(),
        VIGENTE_SPEC
    );
    let comp_files = list_files(&reviews_root.join("1-comprehension"));
    assert!(
        comp_files.iter().all(|path| !path.starts_with("vigente/")),
        "{comp_files:?}"
    );
}

#[tokio::test]
async fn la_revision_completa_da_vigente_solo_a_quienes_leen_codigo() {
    let fixture = fixture_with_vigente();
    let run = awaiting_scope(&fixture).await;
    fixture
        .engine
        .decide_scope(&run.id, approve(1, 0, &["", ""]))
        .await
        .unwrap();
    fixture
        .runner
        .reply_json("drafter", draft_with_spec("mejora", DELTA_SPEC));
    let seen = Seen::default();
    for function in ["comprehension", "simplicity", "design", "readiness"] {
        watch_review(&fixture, function, &seen);
    }
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);

    let files = |name| without_openspec_yaml(files_of(&seen, name));
    assert_eq!(files("comprehension"), with_change_files(&[]));
    assert_eq!(
        files("design"),
        with_change_files(&["alcance.md", "codigo/src/app.js", "vigente/mejora.md"])
    );
    assert_eq!(
        files("simplicity"),
        with_change_files(&[
            "alcance.md",
            "codigo/src/app.js",
            "peticion.md",
            "vigente/mejora.md",
        ])
    );
    assert_eq!(
        files("readiness"),
        with_change_files(&["codigo/src/app.js", "vigente/mejora.md"])
    );
}

#[tokio::test]
async fn capacidad_nueva_no_recibe_vigente() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Añade envío gratis", fixture.project());
    fixture.runner.reply_json(
        "drafter",
        draft_with_spec(
            "nueva",
            "## ADDED Requirements\n\n### Requirement: Nueva\n\nEl sistema SHALL hacer algo nuevo.\n\n#### Scenario: Uso\n\n- **WHEN** se usa\n- **THEN** funciona\n",
        ),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);

    let reviews_root = fixture.store.reviews_dir(&run.id).unwrap();
    let design_files = list_files(&reviews_root.join("1-design"));
    assert!(
        design_files.iter().all(|path| !path.starts_with("vigente")),
        "{design_files:?}"
    );
    assert!(!reviews_root.join("1-design/vigente").exists());
}

#[tokio::test]
async fn los_documentos_se_buscan_una_sola_vez_y_el_analista_no_cita_fuentes() {
    let fixture = Fixture::with_config();
    let docs = fixture.tmp_path().join("documentos");
    fs::create_dir_all(&docs).unwrap();
    write_file(
        &docs,
        "guia.md",
        "# Envío\n\nEl envío gratis empieza en 50.\n",
    );
    let mut project = fixture.project();
    project.documents = vec![docs];
    let run = fixture
        .engine
        .start(harness_core::NewRun {
            request: "Envío gratis".to_owned(),
            project,
            models: harness_core::Models::default(),
            kind: RunKind::Change,
            depth: Depth::Full,
            skills: Vec::new(),
            agents: Vec::new(),
            corrects: None,
        })
        .unwrap();
    fixture
        .runner
        .reply_json("search", json!({"queries": ["envío"]}));
    fixture.runner.reply_json("scope", scope_json("Vender más"));
    advance_ok(&fixture.engine, &run.id).await;
    let prompt = fixture.runner.requests_for("scope").remove(0).prompt;
    assert!(prompt.contains("DOCUMENTOS DEL PROYECTO"));
    assert!(prompt.contains("El envío gratis empieza en 50."));
    assert!(prompt.contains("plantéalo como pregunta"));
    assert!(!prompt.contains("sources"));
    assert!(!prompt.contains("conflicts"));

    fixture
        .engine
        .decide_scope(
            &run.id,
            ScopeChoice::RequestChanges {
                revision: 1,
                comment: "Menos".to_owned(),
            },
        )
        .await
        .unwrap();
    fixture.runner.reply_json("scope", scope_json("Menos"));
    advance_ok(&fixture.engine, &run.id).await;
    fixture
        .engine
        .decide_scope(&run.id, approve(2, 0, &["", ""]))
        .await
        .unwrap();
    let mut with_sources = draft();
    with_sources["sources"] = json!([]);
    with_sources["conflicts"] = json!([]);
    fixture.runner.reply_json("drafter", with_sources);
    push_full_reviews(&fixture);
    let done = advance_ok(&fixture.engine, &run.id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("search").len(), 1);
}
