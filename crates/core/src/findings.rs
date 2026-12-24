//! Validación de hallazgos de revisión, tests modificados y archivos de entorno.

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
