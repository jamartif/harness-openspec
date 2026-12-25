//! Validación de hallazgos de revisión, tests modificados y archivos de entorno.

use std::collections::HashSet;
use std::path::Path;

use harness_workspace::{ChangeStatus, ChangedFile};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::model::Finding;

/// Respuesta de un revisor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewOutput {
    pub summary: String,
    pub findings: Vec<Finding>,
}

/// Esquema JSON estricto de la respuesta de un revisor.
pub fn review_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "additionalProperties": false,
        "required": ["summary", "findings"],
        "properties": {
            "summary": { "type": "string" },
            "findings": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["blocking", "quote", "problem", "suggestion"],
                    "properties": {
                        "blocking": { "type": "boolean" },
                        "quote": { "type": "string" },
                        "problem": { "type": "string" },
                        "suggestion": { "type": "string" }
                    }
                }
            }
        }
    })
}

/// Aplica la regla de citas: un bloqueante sin cita válida pasa a menor.
pub fn validate_findings(output: &ReviewOutput, files: &[(String, String)]) -> Vec<Finding> {
    let normalized_files: Vec<String> = files
        .iter()
        .map(|(_, content)| collapse_whitespace(content))
        .collect();

    output
        .findings
        .iter()
        .map(|finding| {
            let mut validated = finding.clone();
            if validated.blocking && !quote_is_valid(&validated.quote, &normalized_files) {
                validated.blocking = false;
            }
            validated
        })
        .collect()
}

pub(crate) fn quote_is_valid(quote: &str, normalized_files: &[String]) -> bool {
    let normalized = collapse_whitespace(quote);
    if normalized.chars().count() < 8 {
        return false;
    }
    normalized_files
        .iter()
        .any(|content| content.contains(&normalized))
}

pub(crate) fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(ch);
    }
    out
}

const STOPWORDS: &[&str] = &[
    "para",
    "como",
    "esta",
    "este",
    "esto",
    "estos",
    "estas",
    "pero",
    "porque",
    "cuando",
    "donde",
    "sobre",
    "entre",
    "desde",
    "hasta",
    "tiene",
    "tienen",
    "puede",
    "pueden",
    "debe",
    "deben",
    "dice",
    "dicen",
    "queda",
    "quedan",
    "falta",
    "faltan",
    "define",
    "definen",
    "definir",
    "fija",
    "fijan",
    "fijar",
    "indica",
    "indican",
    "especifica",
    "especificacion",
    "propuesta",
    "cambio",
    "tarea",
    "tareas",
    "archivo",
    "archivos",
    "codigo",
    "funcion",
    "funciones",
    "caso",
    "casos",
    "valor",
    "valores",
    "ningun",
    "ninguna",
    "ninguno",
    "algun",
    "alguna",
    "alguno",
    "solo",
    "tambien",
    "mismo",
    "misma",
    "otro",
    "otra",
    "otros",
    "otras",
    "cada",
    "todo",
    "toda",
    "todos",
    "todas",
    "hace",
    "hacer",
    "sera",
    "sean",
    "sino",
    "aqui",
    "alli",
    "tres",
    "dos",
    "uno",
    "una",
    "unos",
    "unas",
    "los",
    "las",
    "del",
    "por",
    "con",
    "sin",
    "que",
    "hay",
    "mas",
    "muy",
    "bien",
    "mal",
    "asi",
    "shall",
    "must",
    "when",
    "then",
    "and",
];

fn normalize_text(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|ch| match ch {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            other => other,
        })
        .collect()
}

fn alphanumeric_words(text: &str) -> Vec<String> {
    normalize_text(text)
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn norm_quote(text: &str) -> String {
    let mut joined = alphanumeric_words(text).join(" ");
    const PREFIXES: &[&str] = &["when ", "then ", "and ", "given ", "requirement "];
    while let Some(prefix) = PREFIXES
        .iter()
        .copied()
        .find(|prefix| joined.starts_with(prefix))
    {
        joined = joined[prefix.len()..].to_owned();
    }
    joined
}

fn keywords(text: &str) -> HashSet<String> {
    alphanumeric_words(text)
        .into_iter()
        .filter(|word| {
            (word.chars().any(|ch| ch.is_numeric()) || word.chars().count() >= 3)
                && !STOPWORDS.contains(&word.as_str())
        })
        .collect()
}

fn same_finding(a: &Finding, b: &Finding) -> bool {
    let qa = norm_quote(&a.quote);
    let qb = norm_quote(&b.quote);
    let pa = keywords(&a.problem);
    let pb = keywords(&b.problem);
    let shared_p = pa.intersection(&pb).count();
    let quote_matches = (!qa.is_empty() && qa == qb)
        || (qa.chars().count().min(qb.chars().count()) >= 16
            && (qa.contains(&qb) || qb.contains(&qa)));
    if quote_matches && (shared_p >= 1 || pa.is_empty() || pb.is_empty()) {
        return true;
    }
    let shared_q = keywords(&a.quote).intersection(&keywords(&b.quote)).count();
    let union_p = pa.union(&pb).count().max(1);
    shared_q >= 1 && shared_p >= 2 && shared_p * 100 / union_p >= 40
}

struct FindingGroup<'a> {
    source_ids: Vec<&'a str>,
    members: Vec<&'a Finding>,
}

/// Agrupa hallazgos equivalentes de revisores distintos y devuelve un representante por grupo.
pub fn merge_findings<'a>(
    reviews: impl IntoIterator<Item = (&'a str, &'a [Finding])>,
) -> Vec<Finding> {
    let mut groups: Vec<FindingGroup<'a>> = Vec::new();
    for (source_id, findings) in reviews {
        for finding in findings {
            if let Some(group) = groups.iter_mut().find(|group| {
                !group.source_ids.contains(&source_id)
                    && group
                        .members
                        .iter()
                        .any(|member| same_finding(member, finding))
            }) {
                group.source_ids.push(source_id);
                group.members.push(finding);
            } else {
                groups.push(FindingGroup {
                    source_ids: vec![source_id],
                    members: vec![finding],
                });
            }
        }
    }

    let merged: Vec<(bool, Finding)> = groups
        .iter()
        .map(|group| {
            let blocking = group.members.iter().any(|member| member.blocking);
            let chosen = if blocking {
                group
                    .members
                    .iter()
                    .find(|member| member.blocking)
                    .copied()
                    .expect("un grupo bloqueante tiene un miembro bloqueante")
            } else {
                group.members[0]
            };
            let mut representative = chosen.clone();
            if representative.suggestion.trim().is_empty() {
                if let Some(suggestion) = group
                    .members
                    .iter()
                    .map(|member| &member.suggestion)
                    .find(|suggestion| !suggestion.trim().is_empty())
                {
                    representative.suggestion = suggestion.clone();
                }
            }
            (blocking, representative)
        })
        .collect();

    let mut ordered = Vec::with_capacity(merged.len());
    ordered.extend(
        merged
            .iter()
            .filter(|(blocking, _)| *blocking)
            .map(|(_, finding)| finding.clone()),
    );
    ordered.extend(
        merged
            .iter()
            .filter(|(blocking, _)| !*blocking)
            .map(|(_, finding)| finding.clone()),
    );
    ordered
}

/// Archivos de test existentes modificados, borrados o renombrados.
///
/// Los que solo añaden líneas no cuentan aquí (van a `extended_tests`). Un test
/// renombrado que sale de las carpetas de test se muestra como `antiguo → nuevo`.
pub fn modified_tests(files: &[ChangedFile]) -> Vec<String> {
    let mut tests = Vec::new();
    for file in files {
        if !matches!(
            file.status,
            ChangeStatus::Modified | ChangeStatus::Deleted | ChangeStatus::Renamed
        ) || file.only_additions
        {
            continue;
        }
        let old_test = file
            .old_path
            .as_deref()
            .filter(|old_path| is_test_path(old_path));
        let entry = if is_test_path(&file.path) {
            file.path.clone()
        } else if let Some(old_path) = old_test {
            format!("{old_path} → {}", file.path)
        } else {
            continue;
        };
        if !tests.contains(&entry) {
            tests.push(entry);
        }
    }
    tests
}

/// Archivos de test existentes a los que solo se añaden líneas.
pub fn extended_tests(files: &[ChangedFile]) -> Vec<String> {
    let mut tests = Vec::new();
    for file in files {
        if file.status != ChangeStatus::Modified
            || !file.only_additions
            || !is_test_path(&file.path)
            || tests.contains(&file.path)
        {
            continue;
        }
        tests.push(file.path.clone());
    }
    tests
}

pub fn is_test_path(path: &str) -> bool {
    let components: Vec<&str> = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if components.first() == Some(&"openspec") {
        return false;
    }
    const TEST_COMPONENTS: &[&str] = &["test", "tests", "__tests__", "spec", "specs", "e2e"];
    if components
        .iter()
        .any(|component| TEST_COMPONENTS.contains(component))
    {
        return true;
    }
    let name = components.last().copied().unwrap_or("");
    name.contains(".test.")
        || name.contains(".spec.")
        || name.contains("_test.")
        || name.starts_with("test_")
}

/// Indica si la ruta es un archivo `.env` o `.env.*`, sin distinguir mayúsculas.
pub fn is_env_file(path: &str) -> bool {
    let Some(name) = Path::new(path).file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let lower = name.to_lowercase();
    lower == ".env" || lower.starts_with(".env.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn finding(blocking: bool, quote: &str) -> Finding {
        Finding {
            blocking,
            quote: quote.to_owned(),
            problem: "Problema".to_owned(),
            suggestion: "Arreglo".to_owned(),
        }
    }

    #[test]
    fn review_schema_es_estricto() {
        let schema = review_schema();
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        let required: Vec<&str> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert_eq!(required, vec!["summary", "findings"]);
        let item = &schema["properties"]["findings"]["items"];
        assert_eq!(item["additionalProperties"], false);
        let item_required: Vec<&str> = item["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        for key in ["blocking", "quote", "problem", "suggestion"] {
            assert!(item_required.contains(&key));
            assert!(item["properties"].get(key).is_some());
        }
        assert_eq!(item["properties"]["blocking"]["type"], "boolean");
    }

    #[test]
    fn review_output_se_serializa_y_deserializa() {
        let value = json!({
            "summary": "Se entiende",
            "findings": [{
                "blocking": true,
                "quote": "total negativo",
                "problem": "Falla",
                "suggestion": "Limita"
            }]
        });
        let output: ReviewOutput = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&output).unwrap(), value);
        assert!(serde_json::from_value::<ReviewOutput>(json!({
            "summary": "x", "findings": [], "extra": 1
        }))
        .is_err());
    }

    fn full_finding(blocking: bool, quote: &str, problem: &str, suggestion: &str) -> Finding {
        Finding {
            blocking,
            quote: quote.to_owned(),
            problem: problem.to_owned(),
            suggestion: suggestion.to_owned(),
        }
    }

    #[test]
    fn normalizacion_de_citas_y_palabras_clave() {
        assert_eq!(
            norm_quote("WHEN el código 2026: ¡Falla!"),
            "el codigo 2026 falla"
        );
        assert_eq!(norm_quote("Requirement: El ñandú 2"), "el ñandu 2");
        assert_eq!(norm_quote("año"), "año");
        assert_eq!(norm_quote("then and given valor"), "valor");
        assert_eq!(norm_quote("!!!"), "");

        let words = keywords("El total SHALL quedar en negativo con 2 fallos de código");
        for expected in ["total", "negativo", "2", "fallos"] {
            assert!(words.contains(expected), "falta {expected}: {words:?}");
        }
        for excluded in ["el", "shall", "con", "de", "en", "codigo"] {
            assert!(!words.contains(excluded), "sobra {excluded}: {words:?}");
        }
    }

    #[test]
    fn merge_findings_agrupa_entre_revisores_pero_nunca_del_mismo() {
        let a = full_finding(
            true,
            "El total queda en negativo",
            "Falta limitar el total",
            "Limita a cero",
        );
        let b = full_finding(
            false,
            "when el total queda en negativo.",
            "Falta limitar el total",
            "Aplica un máximo",
        );
        let same_review_a = a.clone();
        let same_review_b = a.clone();
        assert_eq!(
            merge_findings([("comp", &[same_review_a, same_review_b][..])]),
            vec![a.clone(), a.clone()]
        );
        let merged = merge_findings([("comp", &[a.clone()][..]), ("design", &[b][..])]);
        assert_eq!(merged, vec![a]);

        let quote_larga = full_finding(
            true,
            "El total queda en negativo cuando el descuento",
            "Falla el cálculo del total",
            "Limita",
        );
        let quote_contenida = full_finding(
            false,
            "cuando el descuento",
            "Falla el cálculo del total",
            "Limita",
        );
        assert_eq!(
            merge_findings([
                ("comp", &[quote_larga][..]),
                ("design", &[quote_contenida][..])
            ])
            .len(),
            1
        );
        let quote_corta = full_finding(true, "total", "rompe interfaz", "");
        let quote_otra = full_finding(false, "el total queda", "rompe contrato", "");
        assert_eq!(
            merge_findings([("comp", &[quote_corta][..]), ("design", &[quote_otra][..])]).len(),
            2
        );

        let por_problema_a = full_finding(
            true,
            "el descuento negativo",
            "El calculo devuelve un total negativo",
            "",
        );
        let por_problema_b = full_finding(
            false,
            "el descuento supera",
            "El calculo devuelve un total incorrecto",
            "",
        );
        assert_eq!(
            merge_findings([
                ("comp", &[por_problema_a][..]),
                ("design", &[por_problema_b][..])
            ])
            .len(),
            1
        );
        let ratio_bajo_a = full_finding(true, "el descuento negativo", "calculo total roto", "");
        let ratio_bajo_b = full_finding(
            false,
            "el descuento supera",
            "calculo total correcto anade extra",
            "",
        );
        assert_eq!(
            merge_findings([
                ("comp", &[ratio_bajo_a][..]),
                ("design", &[ratio_bajo_b][..])
            ])
            .len(),
            2
        );
    }

    #[test]
    fn merge_findings_ordena_bloqueantes_y_completa_sugerencia() {
        let menor_b = full_finding(
            false,
            "La variable precio no se valida",
            "Validar la entrada del precio",
            "",
        );
        let menor_a = full_finding(
            false,
            "El descuento deja el total negativo",
            "Aplicar el limite al total",
            "Aplica un limite",
        );
        let bloqueante_a = full_finding(
            true,
            "El descuento deja el total negativo",
            "Aplicar el limite al total",
            "   ",
        );
        let merged = merge_findings([
            ("comp", &[menor_b.clone()][..]),
            ("design", &[menor_a][..]),
            ("readiness", &[bloqueante_a.clone()][..]),
        ]);
        assert_eq!(merged.len(), 2);
        assert!(merged[0].blocking);
        assert_eq!(merged[0].quote, bloqueante_a.quote);
        assert_eq!(merged[0].suggestion, "Aplica un limite");
        assert_eq!(merged[1], menor_b);
    }

    #[test]
    fn cita_valida_con_espacios_colapsados() {
        let files = vec![(
            "doc.md".to_owned(),
            "El total queda\n  en negativo cuando el descuento es del 100 %.\n".to_owned(),
        )];
        let output = ReviewOutput {
            summary: "s".to_owned(),
            findings: vec![
                finding(true, "El total queda en negativo"),
                finding(true, "  El   total\nqueda\ten  negativo "),
                finding(true, "cuando el descuento es del 100 %"),
            ],
        };
        let validated = validate_findings(&output, &files);
        assert_eq!(validated.len(), 3);
        assert!(validated.iter().all(|finding| finding.blocking));
    }

    #[test]
    fn cita_valida_ignora_crlf_y_busca_en_cualquier_archivo() {
        let files = vec![
            ("a.md".to_owned(), "texto sin nada\n".to_owned()),
            (
                "b.md".to_owned(),
                "línea uno\r\nlínea dos\r\ntercera línea\r\n".to_owned(),
            ),
        ];
        let output = ReviewOutput {
            summary: "s".to_owned(),
            findings: vec![finding(true, "línea uno\r\nlínea dos")],
        };
        let validated = validate_findings(&output, &files);
        assert!(validated[0].blocking);
    }

    #[test]
    fn cita_corta_o_inexistente_deja_de_bloquear_sin_descartarse() {
        let files = vec![(
            "a.md".to_owned(),
            "aquí hay un texto suficientemente largo".to_owned(),
        )];
        let output = ReviewOutput {
            summary: "s".to_owned(),
            findings: vec![
                finding(true, "corta"),
                finding(true, "no existe en el archivo"),
                finding(true, "aquí hay"),
                finding(true, "🦤🦤🦤"),
                finding(false, "corta"),
                finding(false, "no existe tampoco"),
            ],
        };
        let validated = validate_findings(&output, &files);
        assert_eq!(validated.len(), 6);
        assert!(!validated[0].blocking);
        assert_eq!(validated[0].quote, "corta");
        assert!(!validated[1].blocking);
        assert_eq!(validated[1].problem, "Problema");
        assert!(validated[2].blocking, "ocho caracteres es el mínimo");
        assert!(!validated[3].blocking, "tres caracteres Unicode no bastan");
        assert!(!validated[4].blocking);
        assert!(!validated[5].blocking);
    }

    #[test]
    fn cita_con_unicode_se_mide_en_caracteres() {
        let files = vec![(
            "a.md".to_owned(),
            "El ñandú 🦤 sí aparece y también la ñ".to_owned(),
        )];
        let output = ReviewOutput {
            summary: "s".to_owned(),
            findings: vec![
                finding(true, "El ñandú 🦤 sí aparece"),
                finding(true, "la ñ"),
                finding(true, "ñandú 🦤 sí"),
            ],
        };
        let validated = validate_findings(&output, &files);
        assert!(validated[0].blocking);
        assert!(!validated[1].blocking, "cuatro caracteres");
        assert!(
            validated[2].blocking,
            "diez caracteres contando espacios y emoji"
        );
    }

    #[test]
    fn modified_tests_aplica_estados_y_rutas() {
        let files = vec![
            ChangedFile {
                path: "test/foo.js".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "test/nuevo.js".to_owned(),
                status: ChangeStatus::Added,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "src/tests/foo.js".to_owned(),
                status: ChangeStatus::Deleted,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "src/__tests__/x.js".to_owned(),
                status: ChangeStatus::Renamed,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "src/foo.spec.ts".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "src/foo.test.tsx".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "src/foo_test.rs".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "src/test_foo.rs".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "e2e/login.ts".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "specs/a.md".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "src/app.js".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "src/contest/foo.js".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "openspec/tests/foo.rs".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "openspec/specs/foo/spec.md".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "openspec/changes/x/tasks.md".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
            ChangedFile {
                path: "src/test.js".to_owned(),
                status: ChangeStatus::Modified,
                old_path: None,
                only_additions: false,
                binary: false,
            },
        ];
        let tests = modified_tests(&files);
        assert_eq!(
            tests,
            vec![
                "test/foo.js",
                "src/tests/foo.js",
                "src/__tests__/x.js",
                "src/foo.spec.ts",
                "src/foo.test.tsx",
                "src/foo_test.rs",
                "src/test_foo.rs",
                "e2e/login.ts",
                "specs/a.md",
            ]
        );
    }

    fn changed(
        path: &str,
        status: ChangeStatus,
        old_path: Option<&str>,
        only_additions: bool,
    ) -> ChangedFile {
        ChangedFile {
            path: path.to_owned(),
            status,
            old_path: old_path.map(str::to_owned),
            only_additions,
            binary: false,
        }
    }

    #[test]
    fn tests_ampliados_renombrados_y_cambios_de_permisos() {
        let files = vec![
            changed("tests/app.test.js", ChangeStatus::Modified, None, true),
            changed(
                "tests/permisos.test.js",
                ChangeStatus::Modified,
                None,
                false,
            ),
            changed(
                "viejo/pago.js",
                ChangeStatus::Renamed,
                Some("test/pago.test.js"),
                false,
            ),
            changed(
                "tests/nuevo-nombre.test.js",
                ChangeStatus::Renamed,
                Some("tests/viejo-nombre.test.js"),
                false,
            ),
            changed("src/app.js", ChangeStatus::Modified, None, true),
            changed("tests/nuevo.test.js", ChangeStatus::Added, None, false),
        ];

        assert_eq!(
            modified_tests(&files),
            vec![
                "tests/permisos.test.js".to_owned(),
                "test/pago.test.js → viejo/pago.js".to_owned(),
                "tests/nuevo-nombre.test.js".to_owned(),
            ]
        );
        assert_eq!(extended_tests(&files), vec!["tests/app.test.js".to_owned()]);
    }

    #[test]
    fn is_env_file_sin_distinguir_mayusculas() {
        for path in [
            ".env",
            ".ENV",
            "dir/.Env",
            "dir/sub/.env.local",
            "dir/.ENV.production",
            "con espacio/.env.",
        ] {
            assert!(is_env_file(path), "{path}");
        }
        for path in [
            "env",
            "dir/env",
            "dir/.envrc",
            "dir/foo.env",
            "dir/my.env.local",
            "dir/env.local",
            "",
        ] {
            assert!(!is_env_file(path), "{path}");
        }
    }
}
