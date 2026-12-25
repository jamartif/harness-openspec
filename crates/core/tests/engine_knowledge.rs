mod common;
use common::*;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use harness_agents::{Access, AgentError};
use harness_core::{CoreError, Decision, Phase, ProjectConfig, Role, RunKind, Scope};
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

fn docs_folder(fixture: &Fixture, files: &[(&str, &str)]) -> PathBuf {
    let dir = fixture.tmp_path().join("documentos");
    fs::create_dir_all(&dir).unwrap();
    for (rel, content) in files {
        write_file(&dir, rel, content);
    }
    dir
}

fn project_with_docs(fixture: &Fixture, docs: &Path) -> ProjectConfig {
    let mut project = fixture.project();
    project.documents = vec![docs.to_path_buf()];
    project
}

fn document_draft(id: &str, title: &str, sources: Value, conflicts: Value) -> Value {
    let mut draft = draft_json(id, title, vec![task_json("Uno", "Hazlo.", &["src/app.js"])]);
    draft["sources"] = sources;
    draft["conflicts"] = conflicts;
    draft
}

fn source(id: &str, purpose: &str) -> Value {
    json!([{ "id": id, "use": purpose }])
}

fn search_json(queries: &[&str]) -> Value {
    json!({ "queries": queries })
}

#[tokio::test]
async fn sin_carpetas_no_cambia_prompt_esquema_ni_llamadas() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Añade envío gratis", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "envio-gratis",
            "Envío gratis",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert!(done.knowledge.is_none());
    let change = done.change.unwrap();
    assert!(change.sources.is_empty());
    assert!(change.conflicts.is_empty());

    let requests = fixture.runner.requests();
    assert!(fixture.runner.requests_for("search").is_empty());
    let drafter = requests
        .iter()
        .find(|request| request.function == "drafter")
        .unwrap();
    let base = harness_core::format_base("main", Some(&origin_head(&fixture.repo)));
    assert_eq!(
        drafter.prompt,
        harness_core::draft_with_scope("Añade envío gratis", "", "", "", &base).unwrap()
    );
    assert_eq!(
        drafter.schema.as_ref().unwrap(),
        &harness_core::draft_schema(RunKind::Change, false)
    );
    assert!(!drafter.prompt.contains("DOCUMENTOS DEL PROYECTO"));
    assert_eq!(done.calls.len(), 3);
    assert!(fixture
        .store
        .events(&id)
        .unwrap()
        .iter()
        .all(|event| !event.message.contains("Buscador")));
}

#[tokio::test]
async fn con_documentos_busca_cita_y_guarda_solo_nombres_y_titulos() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(
        &fixture,
        &[(
            "guia.md",
            "# Ajustes\n\nLos ajustes remotos usan el puerto 4321 y el valor {{request}}.\n",
        )],
    );
    let run = fixture.start("Ajustes remotos", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    let workspace_for_action = workspace.clone();
    fixture.runner.push(
        "search",
        FakeStep::Act {
            action: Arc::new(move |req| {
                assert_eq!(req.access, Access::ReadOnly);
                assert_eq!(fs::read_dir(&req.cwd).unwrap().count(), 0);
                assert!(!req.cwd.starts_with(&workspace_for_action));
            }),
            reply: Ok(agent_reply_json(search_json(&["puerto remoto", "ajustes"]))),
        },
    );
    fixture.runner.reply_json(
        "drafter",
        document_draft(
            "ajustes-remotos",
            "Ajustes remotos",
            source("D1", "Justifica el puerto."),
            json!([]),
        ),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);

    let search_requests = fixture.runner.requests_for("search");
    assert_eq!(search_requests.len(), 1);
    let search = &search_requests[0];
    assert_eq!(search.choice, harness_core::Models::default().drafter);
    assert_eq!(search.timeout, Duration::from_secs(5 * 60));
    assert_eq!(search.access, Access::ReadOnly);
    assert!(search.prompt.contains("DOCUMENTOS DISPONIBLES"));
    assert!(search.prompt.contains("documentos/guia.md"));
    assert!(search.prompt.contains("Ajustes"));
    assert!(!search.cwd.exists());

    let drafter = fixture.runner.requests_for("drafter").remove(0);
    assert!(drafter.prompt.contains("DOCUMENTOS DEL PROYECTO"));
    assert!(drafter.prompt.contains("[D1]"));
    assert!(drafter.prompt.contains("documentos/guia.md > Ajustes"));
    assert!(drafter.prompt.contains("{{request}}"));
    assert!(drafter.prompt.contains("INICIO-DOCUMENTOS-"));
    assert_eq!(
        drafter.schema.as_ref().unwrap(),
        &harness_core::draft_schema(RunKind::Change, true)
    );

    let knowledge = done.knowledge.as_ref().unwrap();
    assert_eq!(knowledge.feedback, None);
    assert_eq!(knowledge.files, 1);
    assert!(knowledge.unreadable.is_empty());
    assert_eq!(knowledge.queries, vec!["puerto remoto", "ajustes"]);
    assert_eq!(knowledge.fragments.len(), 1);
    assert_eq!(knowledge.fragments[0].id, "D1");
    assert_eq!(knowledge.fragments[0].fragment.path, "documentos/guia.md");
    assert_eq!(
        knowledge.fragments[0].fragment.section.as_deref(),
        Some("Ajustes")
    );
    assert_eq!(
        done.calls
            .iter()
            .filter(|call| call.role == Role::Drafter)
            .count(),
        2
    );

    let change = done.change.unwrap();
    assert_eq!(change.sources.len(), 1);
    assert_eq!(change.sources[0].id, "D1");
    assert_eq!(change.sources[0].purpose, "Justifica el puerto.");
    assert!(change.conflicts.is_empty());
    let proposal =
        fs::read_to_string(workspace.join("work/openspec/changes/ajustes-remotos/proposal.md"))
            .unwrap();
    assert!(
        proposal.contains("## Sources\n\n- documentos/guia.md > Ajustes: Justifica el puerto.\n"),
        "{proposal}"
    );
    assert!(!proposal.contains("puerto 4321"));
    assert!(!proposal.contains(&*docs.to_string_lossy()));
}

#[tokio::test]
async fn sin_resultados_el_bloque_lo_dice_y_no_hay_fuentes() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(&fixture, &[("notas.md", "# Notas\n\nHabla de gatos.\n")]);
    let run = fixture.start("Ajustes remotos", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    fixture
        .runner
        .reply_json("search", search_json(&["ornitorrinco"]));
    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", json!([]), json!([])),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let drafter = fixture.runner.requests_for("drafter").remove(0);
    assert!(drafter.prompt.contains("DOCUMENTOS DEL PROYECTO"));
    assert!(drafter.prompt.contains("No se ha encontrado nada"));
    assert!(drafter.prompt.contains("sources debe ir vacío"));
    assert!(!drafter.prompt.contains("documentos/notas.md"));
    let knowledge = done.knowledge.as_ref().unwrap();
    assert!(knowledge.fragments.is_empty());
    assert_eq!(knowledge.files, 1);
    assert_eq!(knowledge.queries, vec!["ornitorrinco"]);
    let change = done.change.unwrap();
    assert!(change.sources.is_empty());
    assert!(change.conflicts.is_empty());
    let proposal = fs::read_to_string(
        fixture
            .store
            .workspace_dir(&id)
            .unwrap()
            .join("work/openspec/changes/cambio/proposal.md"),
    )
    .unwrap();
    assert!(!proposal.contains("## Sources"));
}

#[tokio::test]
async fn sin_documentos_legibles_avisa_y_no_llama_al_buscador() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(&fixture, &[]);
    let run = fixture.start("Petición", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", json!([]), json!([])),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert!(fixture.runner.requests_for("search").is_empty());
    assert_eq!(fixture.runner.requests_for("drafter").len(), 1);
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("No hay documentos legibles en las carpetas del proyecto."),
        "{events}"
    );
    let knowledge = done.knowledge.as_ref().unwrap();
    assert_eq!(knowledge.files, 0);
    assert!(knowledge.unreadable.is_empty());
    assert!(knowledge.queries.is_empty());
    assert!(knowledge.fragments.is_empty());
    let drafter = fixture.runner.requests_for("drafter").remove(0);
    assert!(drafter.prompt.contains("No se ha encontrado nada"));
    assert_eq!(
        drafter.schema.as_ref().unwrap(),
        &harness_core::draft_schema(RunKind::Change, true)
    );
}

#[tokio::test]
async fn fallo_del_buscador_avisa_y_busca_solo_con_la_peticion() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(
        &fixture,
        &[(
            "guia.md",
            "# Ajustes\n\nLos ajustes remotos usan el puerto.\n",
        )],
    );
    let run = fixture.start("Ajustes remotos", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    fixture.runner.reply_error(
        "search",
        AgentError::ModelUnavailable("sin cupo".to_owned()),
    );
    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", source("D1", "Lo justifica."), json!([])),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let events = events_text(&fixture.store, &id);
    assert!(events.contains("buscador de documentos falló"), "{events}");
    assert!(events.contains("sin cupo"), "{events}");
    let knowledge = done.knowledge.as_ref().unwrap();
    assert!(knowledge.queries.is_empty());
    assert!(!knowledge.fragments.is_empty());
    assert_eq!(knowledge.fragments[0].id, "D1");
    assert!(done.calls.iter().any(|call| !call.ok));
    let search = fixture.runner.requests_for("search").remove(0);
    assert!(!search.cwd.exists());
}

#[tokio::test]
async fn respuesta_no_valida_del_buscador_avisa_y_continua() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(
        &fixture,
        &[(
            "guia.md",
            "# Ajustes\n\nLos ajustes remotos usan el puerto.\n",
        )],
    );
    let run = fixture.start("Ajustes remotos", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    fixture
        .runner
        .reply_json("search", json!({ "queries": "no es una lista" }));
    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", source("D1", "Lo justifica."), json!([])),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("El buscador de documentos devolvió una respuesta no válida"),
        "{events}"
    );
    let knowledge = done.knowledge.as_ref().unwrap();
    assert!(knowledge.queries.is_empty());
    assert!(!knowledge.fragments.is_empty());
    assert!(fixture
        .runner
        .requests_for("search")
        .first()
        .is_some_and(|request| !request.cwd.exists()));
}

#[tokio::test]
async fn cancelacion_durante_la_busqueda_detiene_y_borra_la_carpeta() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(
        &fixture,
        &[(
            "guia.md",
            "# Ajustes\n\nLos ajustes remotos usan el puerto.\n",
        )],
    );
    let run = fixture.start("Ajustes remotos", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "search",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let run_id = id.clone();
    let token = cancel.clone();
    let handle = tokio::spawn(async move { engine.advance(&run_id, &token, &|_| {}).await });
    started.notified().await;
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::Drafting);
    assert!(saved.knowledge.is_none());
    assert_eq!(saved.calls.len(), 1);
    assert!(!saved.calls[0].ok);
    let search = fixture.runner.requests_for("search").remove(0);
    assert!(!search.cwd.exists());
    let leftover = fs::read_dir(fixture.store.run_dir(&id).unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".buscador-")
        });
    assert!(!leftover);
}

#[tokio::test]
async fn cita_no_valida_se_corrige_en_el_reintento_sin_repetir_la_busqueda() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(
        &fixture,
        &[(
            "guia.md",
            "# Ajustes\n\nLos ajustes remotos usan el puerto.\n",
        )],
    );
    let run = fixture.start("Ajustes remotos", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    fixture
        .runner
        .reply_json("search", search_json(&["ajustes"]));
    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", source("D9", "No existe."), json!([])),
    );
    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", source("D1", "Existe."), json!([])),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("search").len(), 1);
    let drafts = fixture.runner.requests_for("drafter");
    assert_eq!(drafts.len(), 2);
    assert!(drafts[1]
        .prompt
        .contains("TU RESPUESTA ANTERIOR NO ES VÁLIDA"));
    assert!(drafts[1].prompt.contains("D9"), "{}", drafts[1].prompt);
    assert!(drafts[1].prompt.contains("DOCUMENTOS DEL PROYECTO"));
    let change = done.change.unwrap();
    assert_eq!(change.sources.len(), 1);
    assert_eq!(change.sources[0].id, "D1");
}

#[tokio::test]
async fn comentario_del_usuario_distinto_repite_la_busqueda_y_el_mismo_no() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(
        &fixture,
        &[(
            "guia.md",
            "# Ajustes\n\nLos ajustes remotos usan el puerto.\n",
        )],
    );
    let run = fixture.start("Ajustes remotos", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    fixture
        .runner
        .reply_json("search", search_json(&["ajustes"]));
    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", source("D1", "Lo justifica."), json!([])),
    );
    fixture.push_happy_reviews();
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(waiting.phase, Phase::AwaitingSpec);

    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    fixture
        .engine
        .decide(
            &id,
            Decision::RequestChanges {
                tree,
                comment: "Habla también de remotos".to_owned(),
                scope: Scope::Spec,
                skip_review: false,
            },
        )
        .await
        .unwrap();
    fixture
        .runner
        .reply_json("search", search_json(&["remotos"]));
    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", source("D1", "Lo justifica."), json!([])),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    let searches = fixture.runner.requests_for("search");
    assert_eq!(searches.len(), 2);
    assert!(searches[1].prompt.contains("Habla también de remotos"));
    let knowledge = done.knowledge.as_ref().unwrap();
    assert_eq!(
        knowledge.feedback.as_deref(),
        Some("Habla también de remotos")
    );
    assert_eq!(knowledge.queries, vec!["remotos"]);

    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    fixture
        .engine
        .decide(
            &id,
            Decision::RequestChanges {
                tree,
                comment: "Habla también de remotos".to_owned(),
                scope: Scope::Spec,
                skip_review: false,
            },
        )
        .await
        .unwrap();
    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", source("D1", "Lo justifica."), json!([])),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("search").len(), 2);
}

#[tokio::test]
async fn reanudar_no_repite_la_busqueda_ya_guardada() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(
        &fixture,
        &[(
            "guia.md",
            "# Ajustes\n\nLos ajustes remotos usan el puerto.\n",
        )],
    );
    let run = fixture.start("Ajustes remotos", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    fixture
        .runner
        .reply_json("search", search_json(&["ajustes"]));
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "drafter",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let run_id = id.clone();
    let token = cancel.clone();
    let handle = tokio::spawn(async move { engine.advance(&run_id, &token, &|_| {}).await });
    started.notified().await;
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture.store.load(&id).unwrap();
    let saved_knowledge = saved.knowledge.clone().unwrap();
    assert_eq!(saved_knowledge.fragments.len(), 1);
    assert_eq!(fixture.runner.requests_for("search").len(), 1);

    fixture.runner.reply_json(
        "drafter",
        document_draft("cambio", "Cambio", source("D1", "Lo justifica."), json!([])),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("search").len(), 1);
    assert_eq!(
        done.knowledge.as_ref().unwrap().fragments,
        saved_knowledge.fragments
    );
    assert_eq!(fixture.runner.requests_for("drafter").len(), 2);
}

#[tokio::test]
async fn correccion_por_hallazgos_reutiliza_la_busqueda() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(
        &fixture,
        &[(
            "guia.md",
            "# Ajustes\n\nLos ajustes remotos usan el puerto.\n",
        )],
    );
    let run = fixture.start("Ajustes remotos", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    fixture
        .runner
        .reply_json("search", search_json(&["ajustes"]));
    fixture.runner.reply_json(
        "drafter",
        document_draft(
            "cambio",
            "Primera",
            source("D1", "Lo justifica."),
            json!([]),
        ),
    );
    fixture.runner.reply_json(
        "comprehension",
        review_json(
            "No queda claro.",
            vec![finding_json(true, "El sistema SHALL aplicar una mejora.")],
        ),
    );
    fixture
        .runner
        .reply_json("design", review_json("Bien.", vec![]));
    fixture.runner.reply_json(
        "drafter",
        document_draft(
            "cambio",
            "Segunda",
            source("D1", "Lo justifica mejor."),
            json!([]),
        ),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("search").len(), 1);
    let drafts = fixture.runner.requests_for("drafter");
    assert_eq!(drafts.len(), 2);
    assert!(drafts[1].prompt.contains("PROPUESTA ANTERIOR:"));
    assert!(drafts[1].prompt.contains("DOCUMENTOS DEL PROYECTO"));
    assert_eq!(
        done.change.as_ref().unwrap().sources[0].purpose,
        "Lo justifica mejor."
    );
}

#[tokio::test]
async fn bug_con_fuentes_escribe_sources_despues_de_diagnosis() {
    let fixture = Fixture::with_config();
    let docs = docs_folder(
        &fixture,
        &[(
            "guia.md",
            "# Ajustes\n\nLos ajustes remotos usan el puerto.\n",
        )],
    );
    let run = fixture.start_bug("El puerto remoto falla", project_with_docs(&fixture, &docs));
    let id = run.id.clone();
    fixture
        .runner
        .reply_json("search", search_json(&["puerto remoto"]));
    let mut draft = skip_draft_json("arreglo-puerto", "Arreglo puerto");
    draft["diagnosis"] = json!({
        "expected": "El puerto responde",
        "observed": "El puerto falla",
        "cause": "src/app.js no configura el puerto"
    });
    draft["reproduction"] = Value::Null;
    draft["noReproductionReason"] = json!("defecto visual");
    draft["sources"] = source("D1", "Sostiene el puerto.");
    draft["conflicts"] = json!([]);
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(fixture.runner.requests_for("search").len(), 1);
    assert_eq!(done.knowledge.as_ref().unwrap().fragments[0].id, "D1");
    assert_eq!(done.change.as_ref().unwrap().sources.len(), 1);
    let drafter = fixture.runner.requests_for("drafter").remove(0);
    assert!(drafter.prompt.contains("DOCUMENTOS DEL PROYECTO"));
    assert!(drafter.prompt.contains("documentos/guia.md > Ajustes"));
    let proposal = fs::read_to_string(
        fixture
            .store
            .workspace_dir(&id)
            .unwrap()
            .join("work/openspec/changes/arreglo-puerto/proposal.md"),
    )
    .unwrap();
    let diagnosis = proposal.find("## Diagnosis").unwrap();
    let sources = proposal.find("## Sources").unwrap();
    assert!(diagnosis < sources, "{proposal}");
    assert!(
        proposal[sources..].contains("- documentos/guia.md > Ajustes: Sostiene el puerto.\n"),
        "{proposal}"
    );
}
