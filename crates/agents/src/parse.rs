use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

use crate::report::{Problem, Session};

static VERSION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\d{1,6}\.\d{1,6}\.\d{1,6}(?:-[0-9A-Za-z]{1,16}(?:\.[0-9A-Za-z]{1,16}){0,3})?")
        .expect("la expresión regular de versión es válida")
});

/// Resultado de interpretar la consulta de versión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionResult {
    pub version: Option<String>,
    pub problem: Option<Problem>,
}

/// Resultado de interpretar la consulta de sesión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionResult {
    pub session: Session,
    pub problem: Option<Problem>,
}

/// Resultado de combinar las consultas de versión y sesión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentOutcome {
    pub version: Option<String>,
    pub session: Session,
    pub problem: Option<Problem>,
}

fn unrecognized_or_failed(exit_code: Option<i32>) -> Problem {
    if exit_code == Some(0) {
        Problem::UnrecognizedOutput
    } else {
        Problem::Failed
    }
}

/// Extrae la primera versión de stdout si el proceso terminó bien.
pub fn parse_version(exit_code: Option<i32>, stdout: &str) -> VersionResult {
    if exit_code != Some(0) {
        return VersionResult {
            version: None,
            problem: Some(Problem::Failed),
        };
    }
    match VERSION_RE.find(stdout) {
        Some(found) => VersionResult {
            version: Some(found.as_str().to_owned()),
            problem: None,
        },
        None => VersionResult {
            version: None,
            problem: Some(Problem::UnrecognizedOutput),
        },
    }
}

/// Lee solo `loggedIn` del JSON de stdout, sea cual sea el código de salida.
pub fn parse_claude_session(exit_code: Option<i32>, stdout: &str) -> SessionResult {
    let logged_in = serde_json::from_str::<Value>(stdout)
        .ok()
        .and_then(|value| value.get("loggedIn").and_then(Value::as_bool));
    match logged_in {
        Some(true) => SessionResult {
            session: Session::SignedIn,
            problem: None,
        },
        Some(false) => SessionResult {
            session: Session::SignedOut,
            problem: None,
        },
        None => SessionResult {
            session: Session::Unknown,
            problem: Some(unrecognized_or_failed(exit_code)),
        },
    }
}

/// Busca la primera línea significativa entre stdout y stderr.
pub fn parse_codex_session(exit_code: Option<i32>, stdout: &str, stderr: &str) -> SessionResult {
    for line in stdout.lines().chain(stderr.lines()) {
        let line = line.trim();
        if line.starts_with("Not logged in") {
            return SessionResult {
                session: Session::SignedOut,
                problem: None,
            };
        }
        if line.starts_with("Logged in") {
            return SessionResult {
                session: Session::SignedIn,
                problem: None,
            };
        }
    }
    SessionResult {
        session: Session::Unknown,
        problem: Some(unrecognized_or_failed(exit_code)),
    }
}

/// Copilot no ofrece consulta de sesión.
pub fn copilot_session() -> SessionResult {
    SessionResult {
        session: Session::Unknown,
        problem: None,
    }
}

#[derive(Deserialize)]
struct OpenCodeAccount {
    connections: Vec<Value>,
}

/// Cuenta las conexiones de toda la lista devuelta por OpenCode.
pub fn parse_opencode_session(exit_code: Option<i32>, stdout: &str) -> SessionResult {
    if exit_code != Some(0) {
        return SessionResult {
            session: Session::Unknown,
            problem: Some(Problem::Failed),
        };
    }
    let Ok(accounts) = serde_json::from_str::<Vec<OpenCodeAccount>>(stdout) else {
        return SessionResult {
            session: Session::Unknown,
            problem: Some(Problem::UnrecognizedOutput),
        };
    };
    if accounts
        .iter()
        .any(|account| !account.connections.is_empty())
    {
        SessionResult {
            session: Session::SignedIn,
            problem: None,
        }
    } else {
        SessionResult {
            session: Session::Unknown,
            problem: None,
        }
    }
}

/// Si fallan las dos consultas se conserva el problema de la versión.
pub fn combine(version: VersionResult, session: SessionResult) -> AgentOutcome {
    AgentOutcome {
        version: version.version,
        session: session.session,
        problem: version.problem.or(session.problem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(valor: Option<&str>, problema: Option<Problem>) -> VersionResult {
        VersionResult {
            version: valor.map(str::to_owned),
            problem: problema,
        }
    }

    fn sesion(valor: Session, problema: Option<Problem>) -> SessionResult {
        SessionResult {
            session: valor,
            problem: problema,
        }
    }

    #[test]
    fn version_extrae_la_primera_coincidencia() {
        assert_eq!(
            parse_version(Some(0), "claude 2.1.352 (Claude Code) y 9.9.9"),
            version(Some("2.1.352"), None)
        );
    }

    #[test]
    fn version_con_codigo_distinto_de_cero_falla() {
        assert_eq!(
            parse_version(Some(1), "2.1.352"),
            version(None, Some(Problem::Failed))
        );
        assert_eq!(
            parse_version(None, "2.1.352"),
            version(None, Some(Problem::Failed))
        );
    }

    #[test]
    fn version_sin_numero_con_codigo_cero_es_no_reconocida() {
        assert_eq!(
            parse_version(Some(0), "salida sin versión"),
            version(None, Some(Problem::UnrecognizedOutput))
        );
    }

    #[test]
    fn version_acepta_sufijo_preliminar() {
        assert_eq!(
            parse_version(Some(0), "herramienta 1.2.3-beta.1 (pruebas)"),
            version(Some("1.2.3-beta.1"), None)
        );
    }

    #[test]
    fn version_de_copilot_terminada_en_punto_no_incluye_el_punto() {
        let salida = "GitHub Copilot CLI 1.0.129.\nRun 'copilot --help' for usage.";
        assert_eq!(
            parse_version(Some(0), salida),
            version(Some("1.0.129"), None)
        );
    }

    #[test]
    fn salidas_reales_de_version_de_la_tabla_contexto() {
        assert_eq!(
            parse_version(Some(0), "2.1.352 (Claude Code)"),
            version(Some("2.1.352"), None)
        );
        assert_eq!(
            parse_version(Some(0), "codex-cli 0.179.0"),
            version(Some("0.179.0"), None)
        );
        assert_eq!(
            parse_version(Some(0), "GitHub Copilot CLI 1.0.129.\nSegunda línea"),
            version(Some("1.0.129"), None)
        );
        assert_eq!(
            parse_version(Some(0), "opencode v2.6.7"),
            version(Some("2.6.7"), None)
        );
    }

    #[test]
    fn claude_lee_logged_in_true_y_extrae_solo_la_sesion() {
        let salida =
            r#"{"loggedIn": true, "email": "persona@example.com", "organization": "ACME"}"#;
        assert_eq!(
            parse_claude_session(Some(0), salida),
            sesion(Session::SignedIn, None)
        );
        assert_eq!(
            parse_claude_session(Some(1), salida),
            sesion(Session::SignedIn, None)
        );
    }

    #[test]
    fn claude_con_logged_in_false_y_codigo_1_es_sesion_no_iniciada() {
        let salida = r#"{"loggedIn": false, "email": "persona@example.com"}"#;
        assert_eq!(
            parse_claude_session(Some(1), salida),
            sesion(Session::SignedOut, None)
        );
    }

    #[test]
    fn claude_con_codigo_none_y_json_valido_lee_logged_in() {
        let salida = r#"{"loggedIn": true}"#;
        assert_eq!(
            parse_claude_session(None, salida),
            sesion(Session::SignedIn, None)
        );
    }

    #[test]
    fn claude_con_json_corrupto_con_codigo_cero_es_no_reconocido() {
        assert_eq!(
            parse_claude_session(Some(0), "{no es json"),
            sesion(Session::Unknown, Some(Problem::UnrecognizedOutput))
        );
    }

    #[test]
    fn claude_con_json_corrupto_con_codigo_uno_falla() {
        assert_eq!(
            parse_claude_session(Some(1), "{no es json"),
            sesion(Session::Unknown, Some(Problem::Failed))
        );
        assert_eq!(
            parse_claude_session(None, "sin json"),
            sesion(Session::Unknown, Some(Problem::Failed))
        );
    }

    #[test]
    fn claude_sin_logged_in_booleano_no_es_reconocido() {
        assert_eq!(
            parse_claude_session(Some(0), r#"{"loggedIn": "yes"}"#),
            sesion(Session::Unknown, Some(Problem::UnrecognizedOutput))
        );
        assert_eq!(
            parse_claude_session(Some(0), r#"{"otro": true}"#),
            sesion(Session::Unknown, Some(Problem::UnrecognizedOutput))
        );
    }

    #[test]
    fn codex_lee_logged_in_en_stderr_con_codigo_cero() {
        assert_eq!(
            parse_codex_session(Some(0), "", "Logged in using ChatGPT\n"),
            sesion(Session::SignedIn, None)
        );
    }

    #[test]
    fn codex_lee_not_logged_in_como_sesion_no_iniciada() {
        assert_eq!(
            parse_codex_session(Some(1), "", "Not logged in\n"),
            sesion(Session::SignedOut, None)
        );
    }

    #[test]
    fn codex_ignora_aviso_previo_y_espacios_alrededor_de_la_linea() {
        assert_eq!(
            parse_codex_session(
                Some(1),
                "",
                "  aviso: revisa la configuración\n  Not logged in  \n"
            ),
            sesion(Session::SignedOut, None)
        );
    }

    #[test]
    fn codex_decide_la_primera_linea_que_coincide_entre_stdout_y_stderr() {
        assert_eq!(
            parse_codex_session(
                Some(0),
                "Logged in using API key\nNot logged in",
                "Not logged in"
            ),
            sesion(Session::SignedIn, None)
        );
        assert_eq!(
            parse_codex_session(
                Some(0),
                "aviso sin estado\n",
                "  Not logged in\nLogged in using ChatGPT\n"
            ),
            sesion(Session::SignedOut, None)
        );
    }

    #[test]
    fn codex_sin_linea_reconocida_depende_del_codigo_de_salida() {
        assert_eq!(
            parse_codex_session(Some(0), "algo", "otro"),
            sesion(Session::Unknown, Some(Problem::UnrecognizedOutput))
        );
        assert_eq!(
            parse_codex_session(Some(1), "algo", "otro"),
            sesion(Session::Unknown, Some(Problem::Failed))
        );
        assert_eq!(
            parse_codex_session(None, "", ""),
            sesion(Session::Unknown, Some(Problem::Failed))
        );
    }

    #[test]
    fn copilot_no_tiene_consulta_de_sesion() {
        assert_eq!(copilot_session(), sesion(Session::Unknown, None));
    }

    #[test]
    fn opencode_con_una_conexion_es_sesion_iniciada() {
        let salida = r#"[{"id":"a","name":"Cuenta","connections":[{"type":"oauth","id":"x","label":"GitHub","method":"browser"}]}]"#;
        assert_eq!(
            parse_opencode_session(Some(0), salida),
            sesion(Session::SignedIn, None)
        );
    }

    #[test]
    fn opencode_suma_conexiones_de_toda_la_lista() {
        let salida = r#"[{"id":"a","name":"A","connections":[]},{"id":"b","name":"B","connections":[{"type":"api","id":"x","label":"y","method":"z"}]}]"#;
        assert_eq!(
            parse_opencode_session(Some(0), salida),
            sesion(Session::SignedIn, None)
        );
    }

    #[test]
    fn opencode_con_lista_vacia_es_sesion_desconocida_sin_problema() {
        assert_eq!(
            parse_opencode_session(Some(0), "[]"),
            sesion(Session::Unknown, None)
        );
    }

    #[test]
    fn opencode_con_connections_vacio_es_sesion_desconocida_sin_problema() {
        let salida = r#"[{"id":"a","name":"Cuenta","connections":[]}]"#;
        assert_eq!(
            parse_opencode_session(Some(0), salida),
            sesion(Session::Unknown, None)
        );
    }

    #[test]
    fn opencode_con_codigo_distinto_de_cero_falla_aunque_el_json_sea_valido() {
        let salida = r#"[{"id":"a","name":"Cuenta","connections":[{"type":"oauth"}]}]"#;
        assert_eq!(
            parse_opencode_session(Some(1), salida),
            sesion(Session::Unknown, Some(Problem::Failed))
        );
        assert_eq!(
            parse_opencode_session(None, salida),
            sesion(Session::Unknown, Some(Problem::Failed))
        );
    }

    #[test]
    fn opencode_con_json_no_reconocido_con_codigo_cero_es_no_reconocido() {
        assert_eq!(
            parse_opencode_session(Some(0), "{no es json"),
            sesion(Session::Unknown, Some(Problem::UnrecognizedOutput))
        );
        assert_eq!(
            parse_opencode_session(Some(0), r#"{"no":"es una lista"}"#),
            sesion(Session::Unknown, Some(Problem::UnrecognizedOutput))
        );
        assert_eq!(
            parse_opencode_session(Some(0), r#"[{"id":"sin connections"}]"#),
            sesion(Session::Unknown, Some(Problem::UnrecognizedOutput))
        );
    }

    #[test]
    fn opencode_con_json_corrupto_y_codigo_uno_falla() {
        assert_eq!(
            parse_opencode_session(Some(1), "{no es json"),
            sesion(Session::Unknown, Some(Problem::Failed))
        );
    }

    #[test]
    fn salidas_reales_de_sesion_de_la_tabla_contexto() {
        let claude =
            r#"{"loggedIn": false, "email": "persona@example.com", "organization": "ACME"}"#;
        assert_eq!(
            parse_claude_session(Some(1), claude),
            sesion(Session::SignedOut, None)
        );
        assert_eq!(
            parse_codex_session(Some(0), "", "Logged in using ChatGPT\n"),
            sesion(Session::SignedIn, None)
        );
        assert_eq!(
            parse_codex_session(Some(1), "", "Not logged in\n"),
            sesion(Session::SignedOut, None)
        );
        let opencode = r#"[{"id":"a","name":"Cuenta","connections":[{"type":"oauth","id":"x","label":"GitHub","method":"browser"}]}]"#;
        assert_eq!(
            parse_opencode_session(Some(0), opencode),
            sesion(Session::SignedIn, None)
        );
    }

    #[test]
    fn combinar_conserva_el_problema_de_la_version_si_fallan_las_dos() {
        let resultado = combine(
            version(None, Some(Problem::Failed)),
            sesion(Session::Unknown, Some(Problem::UnrecognizedOutput)),
        );
        assert_eq!(
            resultado,
            AgentOutcome {
                version: None,
                session: Session::Unknown,
                problem: Some(Problem::Failed),
            }
        );
    }

    #[test]
    fn combinar_usa_el_problema_de_la_sesion_si_solo_falla_ella() {
        let resultado = combine(
            version(Some("0.179.0"), None),
            sesion(Session::Unknown, Some(Problem::Failed)),
        );
        assert_eq!(
            resultado,
            AgentOutcome {
                version: Some("0.179.0".to_owned()),
                session: Session::Unknown,
                problem: Some(Problem::Failed),
            }
        );
    }

    #[test]
    fn combinar_sin_problemas_conserva_version_y_sesion() {
        let resultado = combine(
            version(Some("1.2.3"), None),
            sesion(Session::SignedIn, None),
        );
        assert_eq!(
            resultado,
            AgentOutcome {
                version: Some("1.2.3".to_owned()),
                session: Session::SignedIn,
                problem: None,
            }
        );
    }
}
