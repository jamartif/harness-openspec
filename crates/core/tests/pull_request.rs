mod common;
use common::Fixture;

use harness_core::{pull_request_text, Correction, Depth, Models, NewRun, PullInfo, Run, RunKind};
use harness_workspace::{PullChecks, PullRequest, PullReview, PullState};
use serde_json::{json, Value};

fn run_with(overrides: Value) -> Run {
    let mut value = json!({
        "id": "20261224-101112-a1b2",
        "createdAt": "2026-12-24T10:11:12Z",
        "request": "PETICION_ORIGINAL_SECRETA",
        "project": {"repo": "/Users/equipo/privado/proyecto", "baseBranch": "main"},
        "models": {
            "drafter": {"cli": "claude", "model": "claude-opus-5-6"},
            "reviewer": {"cli": "claude", "model": "claude-opus-5-6"},
            "implementer": {"cli": "opencode", "model": "opencode-go/deepseek-v4.1-flash"}
        },
        "phase": {"name": "delivered"}
    });
    if let Some(overrides) = overrides.as_object() {
        for (key, item) in overrides {
            value[key] = item.clone();
        }
    }
    serde_json::from_value(value).unwrap()
}

#[test]
fn pull_request_text_incluye_las_secciones_y_respeta_saltos_y_comillas() {
    let run = run_with(json!({
        "change": {
            "id": "envio-gratis",
            "title": "Envío gratis",
            "overview": {
                "why": "Porque el envío\nes caro.\n",
                "what": "Se hace gratis."
            },
            "tasks": [
                {"title": "Calcular envío", "instructions": "Hazlo.", "files": []},
                {"title": "Probar envío\ncon saltos", "instructions": "Hazlo.", "files": []}
            ]
        },
        "result": {
            "files": [],
            "modifiedTests": ["test/a.test.js", "test/b\ntest.js"],
            "checks": [
                {"name": "tests", "passed": true, "failedBefore": false, "timedOut": false, "outputTail": "RUTA_DEL_EQUIPO /Users/equipo/secreto", "durationMs": 1},
                {"name": "lint", "passed": false, "failedBefore": true, "timedOut": false, "outputTail": "fallo viejo", "durationMs": 1},
                {"name": "clippy", "passed": false, "failedBefore": false, "timedOut": false, "outputTail": "fallo", "durationMs": 1},
                {"name": "lento", "passed": true, "failedBefore": false, "timedOut": true, "outputTail": "agotó", "durationMs": 1},
                {"name": "con `comillas` y\nsalto", "passed": true, "failedBefore": false, "timedOut": false, "outputTail": "", "durationMs": 1},
                {"name": "`borde`", "passed": true, "failedBefore": false, "timedOut": false, "outputTail": "", "durationMs": 1}
            ]
        },
        "calls": [{
            "role": "implementer",
            "choice": {"cli": "opencode", "model": "opencode-go/deepseek-v4.1-flash"},
            "usage": {"costUsd": 0.99, "inputTokens": 10, "outputTokens": 5, "model": null},
            "durationMs": 10,
            "ok": true
        }],
        "diffReviews": [{
            "kind": "diff",
            "round": 1,
            "summary": "HALLAZGO_DEL_REVISOR",
            "findings": [{"blocking": false, "quote": "cita", "problem": "HALLAZGO", "suggestion": "s"}]
        }]
    }));
    let (title, body) = pull_request_text(&run);
    assert_eq!(title, "Envío gratis");
    let expected = concat!(
        "## Por qué\n\n",
        "Porque el envío\nes caro.\n\n",
        "## Qué cambia\n\n",
        "Se hace gratis.\n\n",
        "## Tareas\n\n",
        "- Calcular envío\n",
        "- Probar envío con saltos\n\n",
        "## Comprobaciones\n\n",
        "- `tests`: pasa\n",
        "- `lint`: falla, igual que antes del cambio\n",
        "- `clippy`: falla\n",
        "- `lento`: falla\n",
        "- ``con `comillas` y salto``: pasa\n",
        "- `` `borde` ``: pasa\n\n",
        "## Para revisar\n\nTests existentes modificados:\n\n",
        "- test/a.test.js\n",
        "- test/b test.js"
    );
    assert_eq!(body, expected);
    for hidden in [
        "PETICION_ORIGINAL_SECRETA",
        "claude",
        "0.99",
        "HALLAZGO",
        "RUTA_DEL_EQUIPO",
        "/Users/equipo",
        "outputTail",
    ] {
        assert!(!body.contains(hidden), "no debe aparecer {hidden}: {body}");
    }
}

#[test]
fn pull_request_text_omite_secciones_vacias_y_un_bug_usa_los_mismos_campos() {
    let run = run_with(json!({
        "change": {
            "id": "solo-motivo",
            "title": "Solo texto",
            "overview": {"why": "Motivo", "what": "   "},
            "tasks": []
        },
        "result": {"files": [], "modifiedTests": [], "checks": []}
    }));
    let (title, body) = pull_request_text(&run);
    assert_eq!(title, "Solo texto");
    assert_eq!(body, "## Por qué\n\nMotivo");
    for absent in [
        "## Qué cambia",
        "## Tareas",
        "## Comprobaciones",
        "## Para revisar",
    ] {
        assert!(!body.contains(absent), "no debe aparecer {absent}: {body}");
    }

    let bug = run_with(json!({
        "kind": "bug",
        "change": {
            "id": "bug-envio",
            "title": "Arreglar envío",
            "overview": null,
            "tasks": [{"title": "Arreglar", "instructions": "Hazlo.", "files": []}]
        },
        "result": {
            "files": [],
            "modifiedTests": ["tests/repro.test.js"],
            "checks": [
                {"name": "repro", "passed": false, "failedBefore": false, "timedOut": false, "outputTail": "secreto", "durationMs": 1}
            ]
        }
    }));
    let (title, body) = pull_request_text(&bug);
    assert_eq!(title, "Arreglar envío");
    assert_eq!(
        body,
        concat!(
            "## Tareas\n\n",
            "- Arreglar\n\n",
            "## Comprobaciones\n\n",
            "- `repro`: falla\n\n",
            "## Para revisar\n\nTests existentes modificados:\n\n",
            "- tests/repro.test.js"
        )
    );
    assert!(!body.contains("secreto"));
    assert!(!body.contains("PETICION_ORIGINAL_SECRETA"));
}

#[test]
fn pull_info_aplana_la_pull_request_al_serializar() {
    let info = PullInfo {
        pull: PullRequest {
            number: 7,
            url: "https://github.com/O/R/pull/7".to_owned(),
            state: PullState::Merged,
            draft: false,
            review: Some(PullReview::Required),
            checks: PullChecks {
                passed: 1,
                pending: 2,
                failed: vec!["lint".to_owned()],
            },
        },
        repo: "O/R".to_owned(),
        checked_at: "2026-12-24T10:12:00Z".to_owned(),
    };
    let value = serde_json::to_value(&info).unwrap();
    assert_eq!(
        value,
        json!({
            "number": 7,
            "url": "https://github.com/O/R/pull/7",
            "state": "merged",
            "draft": false,
            "review": "required",
            "checks": {"passed": 1, "pending": 2, "failed": ["lint"]},
            "repo": "O/R",
            "checkedAt": "2026-12-24T10:12:00Z"
        })
    );
    let parsed: PullInfo = serde_json::from_value(value).unwrap();
    assert_eq!(parsed, info);
}

#[test]
fn engine_start_copia_corrects_y_pull_branch_usa_la_rama_corregida() {
    let fixture = Fixture::with_config();
    let correction = Correction {
        run_id: "20261224-090000-aaaa".to_owned(),
        remote: "origin".to_owned(),
        repo: "O/R".to_owned(),
        number: 12,
        url: "https://github.com/O/R/pull/12".to_owned(),
        branch: "feat/otra".to_owned(),
    };
    let run = fixture
        .engine
        .start(NewRun {
            request: "Corrige".to_owned(),
            project: fixture.project(),
            models: Models::default(),
            kind: RunKind::Change,
            depth: Depth::Quick,
            skills: Vec::new(),
            agents: Vec::new(),
            corrects: Some(correction.clone()),
        })
        .unwrap();
    assert_eq!(run.corrects, Some(correction));
    assert_eq!(run.pull_branch(), "feat/otra");
    assert_eq!(fixture.store.load(&run.id).unwrap().corrects, run.corrects);
}
