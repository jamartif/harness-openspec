//! Prompts para los agentes.
//!
//! Los textos de `prompts/*.md` están adaptados de los agentes de EGM
//! (<https://github.com/google/elephant-goldfish-model>), licencia Apache-2.0,
//! commit `b60338c`. La atribución se queda en este comentario para que los
//! revisores no gasten contexto en ella; los archivos que recibe el modelo no
//! la incluyen.

use std::collections::{HashMap, HashSet};
use std::io;

use crate::model::{Change, Check, CheckResult, CoreError, Finding, ReviewKind, Run, Task};
use crate::openspec::DraftStage;

const DRAFT: &str = include_str!("../prompts/draft.md");
const DRAFT_BUG: &str = include_str!("../prompts/draft-bug.md");
const REVIEW_COMPREHENSION: &str = include_str!("../prompts/review-comprehension.md");
const REVIEW_DESIGN: &str = include_str!("../prompts/review-design.md");
const REVIEW_DIFF: &str = include_str!("../prompts/review-diff.md");
const REVIEW_REPRODUCTION: &str = include_str!("../prompts/review-reproduction.md");
const REVIEW_RULES: &str = include_str!("../prompts/review-rules.md");
const IMPLEMENT: &str = include_str!("../prompts/implement.md");
const REPRODUCE: &str = include_str!("../prompts/reproduce.md");

/// Sustituye las marcas `{{nombre}}` de una plantilla en una sola pasada.
///
/// Una marca dentro de un valor no se vuelve a sustituir. Fallan tanto una
/// marca de la plantilla sin valor como un valor sin marca en la plantilla.
pub fn render(template: &str, values: &[(&str, &str)]) -> Result<String, CoreError> {
    let mut by_name = HashMap::new();
    for &(name, value) in values {
        by_name.insert(name, value);
    }
    let mut used = HashSet::new();
    let mut output = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(start) = rest.find("{{") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err(prompt_error("marca sin cerrar en la plantilla"));
        };
        let name = &after[..end];
        if name.contains('{') || name.contains('}') {
            return Err(prompt_error(&format!(
                "marca no válida en la plantilla: {{{{{name}}}}}"
            )));
        }
        let Some(value) = by_name.get(name) else {
            return Err(prompt_error(&format!(
                "la plantilla usa la marca {{{{{name}}}}} sin valor"
            )));
        };
        output.push_str(value);
        used.insert(name);
        rest = &after[end + 2..];
    }
    output.push_str(rest);

    for &(name, _) in values {
        if !used.contains(name) {
            return Err(prompt_error(&format!(
                "el valor {name} no tiene marca en la plantilla"
            )));
        }
    }
    Ok(output)
}

fn prompt_error(message: &str) -> CoreError {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned()).into()
}

/// Prompt del redactor; `feedback` vacío en el primer intento.
pub fn draft(request: &str, feedback: &str) -> Result<String, CoreError> {
    render(DRAFT, &[("request", request), ("feedback", feedback)])
}

/// Texto para `{{stage}}` en el prompt de un bug.
pub fn draft_bug_stage(stage: DraftStage) -> &'static str {
    match stage {
        DraftStage::Fresh => "",
        DraftStage::Reproduced => {
            "El bug ya está reproducido por un test en esta copia: reproduction y noReproductionReason deben ser null."
        }
        DraftStage::CodeDone => {
            "El arreglo ya está empezado en esta copia: reproduction debe ser null; explica en noReproductionReason por qué no hay reproducción."
        }
    }
}

/// Prompt del redactor para un bug.
pub fn draft_bug(
    request: &str,
    passing_checks: &[Check],
    stage: DraftStage,
    feedback: &str,
) -> Result<String, CoreError> {
    let checks = format_checks(passing_checks);
    let stage = draft_bug_stage(stage);
    render(
        DRAFT_BUG,
        &[
            ("request", request),
            ("checks", checks.as_str()),
            ("stage", stage),
            ("feedback", feedback),
        ],
    )
}

/// Prompt de un revisor según el tipo de revisión.
pub fn review(kind: ReviewKind) -> Result<String, CoreError> {
    let template = match kind {
        ReviewKind::Comprehension => REVIEW_COMPREHENSION,
        ReviewKind::Design => REVIEW_DESIGN,
        ReviewKind::Diff => REVIEW_DIFF,
    };
    render(template, &[("rules", REVIEW_RULES.trim_end())])
}

/// Prompt del revisor de reproducción.
pub fn review_reproduction() -> Result<String, CoreError> {
    render(REVIEW_REPRODUCTION, &[("rules", REVIEW_RULES.trim_end())])
}

/// Prompt del implementador para una tarea.
///
/// `task_number` empieza en 1. `last_failure` es el fallo del intento anterior,
/// o `None` en el primer intento.
pub fn implement(
    change: &Change,
    task_number: usize,
    total: usize,
    task: &Task,
    checks: &[Check],
    last_failure: Option<&str>,
    reproduction: &str,
) -> Result<String, CoreError> {
    let number = task_number.to_string();
    let total = total.to_string();
    let files = format_files(&task.files);
    let checks = format_checks(checks);
    let failure = match last_failure {
        Some(text) => implement_failure(text),
        None => String::new(),
    };
    render(
        IMPLEMENT,
        &[
            ("title", change.title.as_str()),
            ("changeId", change.id.as_str()),
            ("number", number.as_str()),
            ("total", total.as_str()),
            ("taskTitle", task.title.as_str()),
            ("instructions", task.instructions.as_str()),
            ("files", files.as_str()),
            ("reproduction", reproduction),
            ("checks", checks.as_str()),
            ("failure", failure.as_str()),
        ],
    )
}

/// Texto para `{{reproduction}}` en el prompt del implementador.
pub fn reproduction_note(run: &Run, task: &Task) -> String {
    let Some(reproduction) = &run.reproduction else {
        return String::new();
    };
    let names: Vec<&str> = reproduction
        .checks
        .iter()
        .map(|check| check.name.as_str())
        .collect();
    let mut text = format!(
        "El bug se reprodujo con un test en «{}», en estos archivos: {}.",
        names.join(", "),
        reproduction.files.join(", ")
    );
    let red: Vec<&CheckResult> = run
        .result
        .as_ref()
        .map(|result| {
            result
                .checks
                .iter()
                .filter(|check| {
                    !check.passed
                        && reproduction
                            .checks
                            .iter()
                            .any(|repro| repro.name == check.name)
                })
                .collect()
        })
        .unwrap_or_default();
    if !red.is_empty() {
        text.push_str(" Ahora falla:");
        for check in red {
            text.push_str(&format!("\n{}:\n{}", check.name, check.output_tail));
        }
    }
    if !task.may_edit_reproduction {
        text.push_str(" No cambies ese test.");
        if !reproduction.test_files.is_empty() {
            text.push_str(&format!(
                " No toques estos archivos, ni para añadir otros tests: {}. Si la tarea pide más tests, ponlos en otro archivo.",
                reproduction.test_files.join(", ")
            ));
        }
    }
    text
}

/// Prompt del implementador para la tarea que reproduce un bug.
pub fn reproduce(
    change: &Change,
    task: &Task,
    checks: &[Check],
    last_failure: Option<&str>,
) -> Result<String, CoreError> {
    let diagnosis = change
        .diagnosis
        .as_ref()
        .ok_or_else(|| prompt_error("el cambio no tiene diagnóstico para reproducir el bug"))?;
    let files = format_files(&task.files);
    let checks = format_checks(checks);
    let failing = task.reproduces.join(", ");
    let failure = match last_failure {
        Some(text) => implement_failure(text),
        None => String::new(),
    };
    render(
        REPRODUCE,
        &[
            ("title", change.title.as_str()),
            ("changeId", change.id.as_str()),
            ("expected", diagnosis.expected.as_str()),
            ("observed", diagnosis.observed.as_str()),
            ("cause", diagnosis.cause.as_str()),
            ("instructions", task.instructions.as_str()),
            ("files", files.as_str()),
            ("failing", failing.as_str()),
            ("checks", checks.as_str()),
            ("failure", failure.as_str()),
        ],
    )
}

/// Texto para `{{feedback}}` tras una revisión con hallazgos.
pub fn draft_feedback_from_findings(change_id: &str, findings: &[Finding]) -> String {
    let mut text = format!(
        "PROPUESTA ANTERIOR: está en openspec/changes/{change_id}/. Corrige estos problemas y conserva lo demás:"
    );
    for finding in findings {
        let class = if finding.blocking {
            "bloqueante"
        } else {
            "menor"
        };
        text.push_str(&format!(
            "\n- ({class}) «{}»: {} {}",
            finding.quote, finding.problem, finding.suggestion
        ));
    }
    text
}

/// Texto para `{{feedback}}` con un comentario del usuario.
pub fn draft_feedback_from_comment(change_id: &str, comment: &str, after_code: bool) -> String {
    let mut text = format!(
        "EL USUARIO PIDE ESTOS CAMBIOS sobre la propuesta de openspec/changes/{change_id}/:\n{comment}"
    );
    if after_code {
        text.push_str(
            "\nEl código de las tareas anteriores ya está hecho en esta copia. Las tareas deben cubrir solo lo que falta.",
        );
    }
    text
}

/// Texto para `{{feedback}}` tras un fallo de validación.
pub fn draft_feedback_from_validation(errors: &str, previous: &str) -> String {
    format!("TU RESPUESTA ANTERIOR NO ES VÁLIDA:\n{errors}\n\n{previous}")
}

/// Texto para `{{failure}}` en el segundo intento de una tarea.
pub fn implement_failure(last_failure: &str) -> String {
    format!("EL INTENTO ANTERIOR FALLÓ. Corrige la causa, no el síntoma:\n{last_failure}")
}

/// Texto para `{{checks}}`.
pub fn format_checks(checks: &[Check]) -> String {
    if checks.is_empty() {
        return "Ninguna".to_owned();
    }
    checks
        .iter()
        .map(|check| format!("- {}: {}", check.name, check.command))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Texto para `{{files}}`.
pub fn format_files(files: &[String]) -> String {
    if files.is_empty() {
        "ninguno indicado".to_owned()
    } else {
        files.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_change() -> Change {
        Change {
            id: "envio-gratis".to_owned(),
            title: "Envío gratis".to_owned(),
            skip_specs: true,
            open_questions: Vec::new(),
            diagnosis: None,
            no_reproduction_reason: None,
            overview: None,
            tasks: vec![sample_task()],
        }
    }

    fn sample_task() -> Task {
        Task {
            title: "Calcular envío".to_owned(),
            instructions: "Modifica src/carrito.js.".to_owned(),
            files: vec![
                "src/carrito.js".to_owned(),
                "test/carrito.test.js".to_owned(),
            ],
            commit: None,
            last_failure: None,
            reproduces: Vec::new(),
            may_edit_reproduction: false,
        }
    }

    #[test]
    fn render_sustituye_en_una_sola_pasada() {
        let result = render("Hola {{a}} y {{b}}", &[("a", "{{b}}"), ("b", "mundo")]).unwrap();
        assert_eq!(result, "Hola {{b}} y mundo");
    }

    #[test]
    fn render_falla_si_falta_marca_o_sobra_valor() {
        assert!(render("Hola {{a}} y {{b}}", &[("a", "x")]).is_err());
        assert!(render("Hola {{a}}", &[("a", "x"), ("b", "y")]).is_err());
        assert!(render("Sin marcas", &[("a", "x")]).is_err());
        assert!(render("Marca abierta {{a", &[("a", "x")]).is_err());
        assert_eq!(render("Sin marcas", &[]).unwrap(), "Sin marcas");
    }

    #[test]
    fn plantillas_se_renderizan_sin_marcas_pendientes() {
        let draft_text = draft("Añade envío gratis", "").unwrap();
        assert!(draft_text.contains("Añade envío gratis"));
        assert!(draft_text.contains(
            "- overview: resumen para quien pidió el cambio, que decidirá con él sin leer el código. why: para qué sirve el cambio. what: qué se va a hacer y qué seguirá igual."
        ));
        assert!(!draft_text.contains("{{"));

        for kind in [
            ReviewKind::Comprehension,
            ReviewKind::Design,
            ReviewKind::Diff,
        ] {
            let text = review(kind).unwrap();
            assert!(text.contains("REGLAS DE LOS HALLAZGOS"));
            assert!(text.contains("blocking = true"));
            assert!(!text.contains("{{"));
            assert!(!text.contains("```"));
        }

        let change = sample_change();
        let task = sample_task();
        let checks = vec![Check {
            name: "tests".to_owned(),
            command: "node --test".to_owned(),
        }];
        let first = implement(&change, 1, 2, &task, &checks, None, "").unwrap();
        assert!(first.contains("CAMBIO: Envío gratis"));
        assert!(first.contains("openspec/changes/envio-gratis/"));
        assert!(first.contains("TAREA 1 DE 2: Calcular envío"));
        assert!(first.contains("Modifica src/carrito.js."));
        assert!(first.contains("Archivos relacionados: src/carrito.js, test/carrito.test.js"));
        assert!(first.contains("- tests: node --test"));
        assert!(!first.contains("EL INTENTO ANTERIOR FALLÓ"));
        assert!(!first.contains("{{"));

        let second = implement(&change, 1, 2, &task, &[], Some("falló el test"), "").unwrap();
        assert!(second.contains("Ninguna"));
        assert!(second.contains(
            "EL INTENTO ANTERIOR FALLÓ. Corrige la causa, no el síntoma:\nfalló el test"
        ));
        assert!(!second.contains("{{"));

        let empty_files = implement(
            &change,
            1,
            1,
            &Task {
                files: Vec::new(),
                ..sample_task()
            },
            &[],
            None,
            "",
        )
        .unwrap();
        assert!(empty_files.contains("Archivos relacionados: ninguno indicado"));
    }

    #[test]
    fn textos_insertados_son_literales() {
        let finding = Finding {
            blocking: true,
            quote: "total negativo".to_owned(),
            problem: "Falla con descuentos".to_owned(),
            suggestion: "Limita a cero.".to_owned(),
        };
        let review_text = draft_feedback_from_findings("envio-gratis", &[finding]);
        assert!(review_text.starts_with(
            "PROPUESTA ANTERIOR: está en openspec/changes/envio-gratis/. Corrige estos problemas y conserva lo demás:"
        ));
        assert!(review_text.contains("total negativo"));
        assert!(review_text.contains("Falla con descuentos"));
        assert!(review_text.contains("Limita a cero."));

        let comment = draft_feedback_from_comment("envio-gratis", "Cambia el umbral", false);
        assert_eq!(
            comment,
            "EL USUARIO PIDE ESTOS CAMBIOS sobre la propuesta de openspec/changes/envio-gratis/:\nCambia el umbral"
        );
        let after_code = draft_feedback_from_comment("envio-gratis", "Cambia el umbral", true);
        assert!(after_code.ends_with(
            "El código de las tareas anteriores ya está hecho en esta copia. Las tareas deben cubrir solo lo que falta."
        ));

        let validation = draft_feedback_from_validation("error de esquema", "respuesta previa");
        assert_eq!(
            validation,
            "TU RESPUESTA ANTERIOR NO ES VÁLIDA:\nerror de esquema\n\nrespuesta previa"
        );

        assert_eq!(
            implement_failure("salida del fallo"),
            "EL INTENTO ANTERIOR FALLÓ. Corrige la causa, no el síntoma:\nsalida del fallo"
        );
        assert_eq!(format_checks(&[]), "Ninguna");
        assert_eq!(
            format_checks(&[
                Check {
                    name: "lint".to_owned(),
                    command: "npm run lint".to_owned(),
                },
                Check {
                    name: "test".to_owned(),
                    command: "npm test".to_owned(),
                },
            ]),
            "- lint: npm run lint\n- test: npm test"
        );
        assert_eq!(format_files(&[]), "ninguno indicado");
        assert_eq!(
            format_files(&["a.rs".to_owned(), "b.rs".to_owned()]),
            "a.rs, b.rs"
        );
    }

    #[test]
    fn atribucion_de_egm_queda_fuera_de_los_prompts() {
        for text in [
            DRAFT,
            DRAFT_BUG,
            REVIEW_COMPREHENSION,
            REVIEW_DESIGN,
            REVIEW_DIFF,
            REVIEW_REPRODUCTION,
            REVIEW_RULES,
            IMPLEMENT,
            REPRODUCE,
        ] {
            assert!(!text.contains("EGM"));
            assert!(!text.contains("elephant-goldfish-model"));
            assert!(!text.contains("```"));
            assert!(text.ends_with('\n'));
        }
        assert!(!DRAFT.starts_with("//"));
    }

    #[test]
    fn plantillas_de_bug_se_renderizan_y_usan_textos_por_etapa() {
        let checks = vec![Check {
            name: "tests".to_owned(),
            command: "node --test".to_owned(),
        }];
        let fresh = draft_bug("Arregla el total", &checks, DraftStage::Fresh, "").unwrap();
        assert!(fresh.contains("Arregla el total"));
        assert!(fresh.contains(
            "- overview: resumen para quien pidió el cambio, que decidirá con él sin leer el código. why: por qué ocurre el fallo. what: cómo se va a corregir y qué seguirá igual."
        ));
        assert!(fresh.contains("- tests: node --test"));
        assert!(!fresh.contains("{{"));
        assert!(fresh.contains("reproduction"));

        let reproduced =
            draft_bug("Arregla el total", &checks, DraftStage::Reproduced, "fb").unwrap();
        assert!(reproduced.contains(
            "El bug ya está reproducido por un test en esta copia: reproduction y noReproductionReason deben ser null."
        ));
        assert!(reproduced.contains("fb"));
        let done = draft_bug("Arregla el total", &checks, DraftStage::CodeDone, "").unwrap();
        assert!(done.contains(
            "El arreglo ya está empezado en esta copia: reproduction debe ser null; explica en noReproductionReason por qué no hay reproducción."
        ));

        let mut change = sample_change();
        change.diagnosis = Some(crate::model::Diagnosis {
            expected: "Total positivo".to_owned(),
            observed: "Total negativo".to_owned(),
            cause: "Falta un límite".to_owned(),
        });
        let mut task = sample_task();
        task.title = "Reproducir el bug con un test".to_owned();
        task.instructions = "Añade tests/total.test.js.".to_owned();
        task.reproduces = vec!["tests".to_owned()];
        let prompt = reproduce(&change, &task, &checks, None).unwrap();
        assert!(prompt.contains("CAMBIO: Envío gratis"));
        assert!(prompt.contains("Esperado: Total positivo"));
        assert!(prompt.contains("Observado: Total negativo"));
        assert!(prompt.contains("Causa: Falta un límite"));
        assert!(prompt.contains("Se espera que fallen estas comprobaciones: tests"));
        assert!(prompt.contains("Añade tests/total.test.js."));
        assert!(prompt.contains("- tests: node --test"));
        assert!(!prompt.contains("EL INTENTO ANTERIOR FALLÓ"));
        assert!(!prompt.contains("{{"));
        let retry = reproduce(&change, &task, &checks, Some("falla el test")).unwrap();
        assert!(retry.contains(
            "EL INTENTO ANTERIOR FALLÓ. Corrige la causa, no el síntoma:\nfalla el test"
        ));

        let review = review_reproduction().unwrap();
        assert!(review.contains("salida.txt"));
        assert!(review.contains("REGLAS DE LOS HALLAZGOS"));
        assert!(!review.contains("{{"));
    }
}
