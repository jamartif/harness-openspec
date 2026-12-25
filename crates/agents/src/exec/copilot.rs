use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::schema::extract_json;
use super::{
    classify_failure, set_env, tail_chars, with_truncated, Access, AgentError, ParsedReply, Usage,
};

/// Argumentos exactos de Copilot según el acceso.
pub(crate) fn build_args(
    access: Access,
    model: &str,
    effort: Option<&str>,
    usage_file: &Path,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--model",
        model,
        "--output-format",
        "json",
        "--stream",
        "off",
        "--no-color",
        "--log-level",
        "none",
        "--no-auto-update",
        "--no-custom-instructions",
        "--disable-builtin-mcps",
        "--no-ask-user",
        "--disallow-temp-dir",
        "--usage-output-file",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    args.push(usage_file.as_os_str().to_os_string());

    args.push(OsString::from("--available-tools"));
    for tool in ["view", "grep", "rg", "glob"] {
        args.push(OsString::from(tool));
    }
    match access {
        Access::ReadOnly => {}
        Access::EditFiles => {
            for tool in ["edit", "create", "apply_patch"] {
                args.push(OsString::from(tool));
            }
        }
    }

    if matches!(access, Access::EditFiles) {
        args.push(OsString::from("--allow-tool"));
        args.push(OsString::from("write"));
    }

    args.push(OsString::from("--deny-tool"));
    args.push(OsString::from("shell"));
    if matches!(access, Access::ReadOnly) {
        args.push(OsString::from("write"));
    }
    for rule in ["read(.env)", "read(.env.*)", "write(.env)", "write(.env.*)"] {
        args.push(OsString::from(rule));
    }
    if let Some(effort) = effort {
        args.push(OsString::from("--reasoning-effort"));
        args.push(OsString::from(effort));
    }
    args
}

/// Carpeta de Copilot del usuario, leída del entorno de la app.
pub(crate) fn user_copilot_home() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    var("COPILOT_HOME")
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".copilot")))
}

/// Deja en el `COPILOT_HOME` temporal qué cuenta tiene iniciada el usuario.
///
/// Sin esto Copilot no encuentra su sesión del llavero y recurre a la de `gh`,
/// que puede faltar o ser otra cuenta. Solo pasan host, usuario y tipo: ninguna
/// credencial ni ajuste. Si no hay datos legibles, la carpeta queda vacía.
pub(crate) fn prepare_home(runtime_home: &Path, user_home: Option<&Path>) -> io::Result<()> {
    let Some(identity) = user_home
        .and_then(|home| fs::read_to_string(home.join("config.json")).ok())
        .and_then(|text| identity_config(&text))
    else {
        return Ok(());
    };
    fs::write(runtime_home.join("config.json"), identity.to_string())
}

fn identity_config(text: &str) -> Option<Value> {
    // Copilot encabeza el archivo con líneas de comentario.
    let json: String = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let config: Value = serde_json::from_str(&json).ok()?;
    let mut identity = Map::new();
    if let Some(users) = config.get("loggedInUsers").and_then(Value::as_array) {
        let users: Vec<Value> = users.iter().filter_map(account).collect();
        if !users.is_empty() {
            identity.insert("loggedInUsers".to_owned(), Value::Array(users));
        }
    }
    if let Some(user) = config.get("lastLoggedInUser").and_then(account) {
        identity.insert("lastLoggedInUser".to_owned(), user);
    }
    (!identity.is_empty()).then_some(Value::Object(identity))
}

fn account(value: &Value) -> Option<Value> {
    let fields: Map<String, Value> = ["host", "login", "kind"]
        .into_iter()
        .filter_map(|key| {
            let text = value.get(key)?.as_str()?;
            Some((key.to_owned(), Value::from(text)))
        })
        .collect();
    (fields.contains_key("host") && fields.contains_key("login")).then_some(Value::Object(fields))
}

/// Entorno de Copilot: `COPILOT_HOME` temporal por llamada.
pub(crate) fn build_env(
    mut env: Vec<(OsString, OsString)>,
    copilot_home: &Path,
) -> Vec<(OsString, OsString)> {
    set_env(&mut env, "COPILOT_HOME", copilot_home.as_os_str());
    env
}

/// Suma los tokens de todos los modelos de `usage.json`.
pub(crate) fn parse_usage(text: &str) -> (Option<u64>, Option<u64>) {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return (None, None);
    };
    let Some(metrics) = value.get("modelMetrics").and_then(Value::as_object) else {
        return (None, None);
    };
    let mut input_tokens: Option<u64> = None;
    let mut output_tokens: Option<u64> = None;
    for entry in metrics.values() {
        let Some(usage) = entry.get("usage").and_then(Value::as_object) else {
            continue;
        };
        if let Some(count) = usage.get("inputTokens").and_then(Value::as_u64) {
            input_tokens = Some(input_tokens.unwrap_or(0).saturating_add(count));
        }
        if let Some(count) = usage.get("outputTokens").and_then(Value::as_u64) {
            output_tokens = Some(output_tokens.unwrap_or(0).saturating_add(count));
        }
    }
    (input_tokens, output_tokens)
}

/// Lee los tokens de `usage.json`; si falta o no se lee, quedan desconocidos.
pub(crate) fn read_usage_tokens(path: &Path) -> (Option<u64>, Option<u64>) {
    match fs::read_to_string(path) {
        Ok(text) => parse_usage(&text),
        Err(_) => (None, None),
    }
}

fn error_message(object: &serde_json::Map<String, Value>, fallback: &str) -> String {
    object
        .get("data")
        .and_then(|data| data.get("message"))
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

fn result_exit_code(object: &serde_json::Map<String, Value>) -> Option<i64> {
    object.get("exitCode").and_then(Value::as_i64).or_else(|| {
        object
            .get("data")
            .and_then(|data| data.get("exitCode"))
            .and_then(Value::as_i64)
    })
}

fn nonzero_error(
    code: Option<i32>,
    result_exit: Option<i64>,
    stderr: &str,
    truncated: bool,
) -> AgentError {
    let tail = tail_chars(stderr, 2000);
    let message = if tail.is_empty() {
        if code != Some(0) {
            match code {
                Some(value) => format!("Copilot terminó con código {value}"),
                None => "Copilot terminó sin código de salida".to_owned(),
            }
        } else {
            match result_exit {
                Some(value) => format!("Copilot terminó con código {value}"),
                None => "Copilot terminó sin código de salida".to_owned(),
            }
        }
    } else {
        tail
    };
    AgentError::Failed(with_truncated(message, truncated))
}

fn responded_model_from_stdout(stdout: &str) -> Option<String> {
    let mut responded_model: Option<String> = None;
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(object) = value.as_object() else {
            continue;
        };
        if object.get("type").and_then(Value::as_str) != Some("assistant.message") {
            continue;
        }
        let Some(data) = object.get("data").and_then(Value::as_object) else {
            continue;
        };
        if let Some(model) = data.get("model").and_then(Value::as_str) {
            if !model.is_empty() {
                responded_model = Some(model.to_owned());
            }
        }
    }
    responded_model
}

fn usage_from(
    requested_model: &str,
    responded_model: Option<String>,
    usage_tokens: (Option<u64>, Option<u64>),
) -> Usage {
    let model = responded_model.filter(|model| model != requested_model);
    Usage {
        cost_usd: None,
        input_tokens: usage_tokens.0,
        output_tokens: usage_tokens.1,
        model,
    }
}

/// Uso parcial de la salida de Copilot aunque la llamada se interrumpa.
pub(crate) fn partial_usage(
    stdout: &str,
    requested_model: &str,
    usage_tokens: (Option<u64>, Option<u64>),
) -> Usage {
    usage_from(
        requested_model,
        responded_model_from_stdout(stdout),
        usage_tokens,
    )
}

/// Interpreta la salida JSONL de Copilot.
#[cfg(test)]
pub(crate) fn parse(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    truncated: bool,
    schema_requested: bool,
    requested_model: &str,
    usage_tokens: (Option<u64>, Option<u64>),
) -> Result<ParsedReply, AgentError> {
    parse_with_usage(
        code,
        stdout,
        stderr,
        truncated,
        schema_requested,
        requested_model,
        usage_tokens,
    )
    .map_err(|(error, _usage)| error)
}

/// Como `parse`, devolviendo también el uso informado cuando la llamada falla.
pub(crate) fn parse_with_usage(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    truncated: bool,
    schema_requested: bool,
    requested_model: &str,
    usage_tokens: (Option<u64>, Option<u64>),
) -> Result<ParsedReply, (AgentError, Usage)> {
    let mut last_text: Option<String> = None;
    let mut responded_model: Option<String> = None;
    let mut session_error: Option<String> = None;
    let mut result_seen = false;
    let mut result_exit: Option<i64> = None;

    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(object) = value.as_object() else {
            continue;
        };
        match object.get("type").and_then(Value::as_str) {
            Some("assistant.message") => {
                let Some(data) = object.get("data").and_then(Value::as_object) else {
                    continue;
                };
                if let Some(content) = data.get("content").and_then(Value::as_str) {
                    if !content.is_empty() {
                        last_text = Some(content.to_owned());
                    }
                }
                if let Some(model) = data.get("model").and_then(Value::as_str) {
                    if !model.is_empty() {
                        responded_model = Some(model.to_owned());
                    }
                }
            }
            Some("session.error") if session_error.is_none() => {
                session_error = Some(error_message(object, "error de Copilot"));
            }
            Some("result") => {
                result_seen = true;
                result_exit = result_exit_code(object);
            }
            _ => {}
        }
    }

    let usage = usage_from(requested_model, responded_model, usage_tokens);
    if let Some(message) = session_error {
        return Err((classify_failure(with_truncated(message, truncated)), usage));
    }
    if code != Some(0) || result_exit.is_some_and(|value| value != 0) {
        return Err((nonzero_error(code, result_exit, stderr, truncated), usage));
    }
    if !result_seen {
        return Err((
            AgentError::InvalidReply(with_truncated(
                "la salida de Copilot no contiene result".to_owned(),
                truncated,
            )),
            usage,
        ));
    }

    let Some(text) = last_text.filter(|text| !text.trim().is_empty()) else {
        return Err((
            AgentError::Failed(with_truncated(
                "Copilot no devolvió texto".to_owned(),
                truncated,
            )),
            usage,
        ));
    };
    let json = if schema_requested {
        match extract_json(&text) {
            Some(value) => Some(value),
            None => {
                return Err((
                    AgentError::InvalidReply(with_truncated(
                        "la respuesta de Copilot no contiene un objeto JSON legible".to_owned(),
                        truncated,
                    )),
                    usage,
                ))
            }
        }
    } else {
        None
    };

    Ok(ParsedReply { text, json, usage })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const COPILOT_OK: &str = concat!(
        "{\"type\":\"assistant.message\",\"data\":{\"content\":\"hola\",\"model\":\"gpt-6-luna\"}}\n",
        "{\"type\":\"result\",\"exitCode\":0}\n",
    );

    fn args_as_strings(args: Vec<OsString>) -> Vec<String> {
        args.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn expected_args(access: Access, effort: Option<&str>, usage: &str) -> Vec<String> {
        let mut args = vec![
            "--model",
            "auto",
            "--output-format",
            "json",
            "--stream",
            "off",
            "--no-color",
            "--log-level",
            "none",
            "--no-auto-update",
            "--no-custom-instructions",
            "--disable-builtin-mcps",
            "--no-ask-user",
            "--disallow-temp-dir",
            "--usage-output-file",
            usage,
            "--available-tools",
            "view",
            "grep",
            "rg",
            "glob",
        ];
        match access {
            Access::ReadOnly => {}
            Access::EditFiles => args.extend(["edit", "create", "apply_patch"]),
        }
        if matches!(access, Access::EditFiles) {
            args.extend(["--allow-tool", "write"]);
        }
        args.extend(["--deny-tool", "shell"]);
        if matches!(access, Access::ReadOnly) {
            args.push("write");
        }
        args.extend(["read(.env)", "read(.env.*)", "write(.env)", "write(.env.*)"]);
        if let Some(effort) = effort {
            args.extend(["--reasoning-effort", effort]);
        }
        args.into_iter().map(str::to_owned).collect()
    }

    #[test]
    fn la_carpeta_temporal_solo_recibe_la_cuenta() {
        let user = tempfile::tempdir().unwrap();
        let runtime = tempfile::tempdir().unwrap();
        prepare_home(runtime.path(), None).unwrap();
        prepare_home(runtime.path(), Some(user.path())).unwrap();
        fs::write(user.path().join("config.json"), "no es json").unwrap();
        prepare_home(runtime.path(), Some(user.path())).unwrap();
        assert!(!runtime.path().join("config.json").exists());

        fs::write(
            user.path().join("config.json"),
            r#"// Aviso de Copilot
  // otra línea
{"loggedInUsers":[{"host":"https://github.com","login":"a","kind":"user","token":"SECRETO"},{"login":"sin host"}],
"lastLoggedInUser":{"host":"https://github.com","login":"a"},
"copilotTokens":{"x":"SECRETO"},"hooks":{"sessionStart":[]},"trustedFolders":["/"]}"#,
        )
        .unwrap();
        prepare_home(runtime.path(), Some(user.path())).unwrap();
        let written: Value =
            serde_json::from_str(&fs::read_to_string(runtime.path().join("config.json")).unwrap())
                .unwrap();
        assert_eq!(
            written,
            serde_json::json!({
                "loggedInUsers": [{"host": "https://github.com", "login": "a", "kind": "user"}],
                "lastLoggedInUser": {"host": "https://github.com", "login": "a"}
            })
        );
    }

    #[test]
    fn argumentos_exactos_solo_lectura_y_edicion() {
        let usage = Path::new("/temporal/uso/usage.json");
        assert_eq!(
            args_as_strings(build_args(Access::ReadOnly, "auto", None, usage)),
            expected_args(Access::ReadOnly, None, "/temporal/uso/usage.json")
        );
        assert_eq!(
            args_as_strings(build_args(Access::EditFiles, "auto", None, usage)),
            expected_args(Access::EditFiles, None, "/temporal/uso/usage.json")
        );
        assert_eq!(
            args_as_strings(build_args(Access::ReadOnly, "auto", Some("high"), usage)),
            expected_args(Access::ReadOnly, Some("high"), "/temporal/uso/usage.json")
        );
    }

    #[test]
    fn entorno_sustituye_copilot_home() {
        let base = vec![
            (OsString::from("PATH"), OsString::from("/bin")),
            (OsString::from("COPILOT_HOME"), OsString::from("/viejo")),
        ];
        let env = build_env(base, Path::new("/copilot-home"));
        let find = |key: &str| -> Vec<String> {
            env.iter()
                .filter(|(name, _)| name == key)
                .map(|(_, value)| value.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(find("COPILOT_HOME"), ["/copilot-home"]);
        assert_eq!(find("PATH"), ["/bin"]);
    }

    #[test]
    fn interpreta_muestra_real_y_modelo_distinto() {
        let reply = parse(
            Some(0),
            COPILOT_OK,
            "",
            false,
            false,
            "auto",
            (Some(10), Some(4)),
        )
        .unwrap();
        assert_eq!(reply.text, "hola");
        assert_eq!(reply.json, None);
        assert_eq!(
            reply.usage,
            Usage {
                cost_usd: None,
                input_tokens: Some(10),
                output_tokens: Some(4),
                model: Some("gpt-6-luna".to_owned()),
            }
        );
    }

    #[test]
    fn modelo_igual_al_pedido_queda_none_y_toma_el_ultimo_texto_no_vacio() {
        let salida = concat!(
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"primero\",\"model\":\"mismo\"}}\n",
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"\",\"model\":\"mismo\"}}\n",
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"último\",\"model\":\"mismo\"}}\n",
            "{\"type\":\"result\",\"exitCode\":0}\n",
        );
        let reply = parse(Some(0), salida, "", false, false, "mismo", (None, None)).unwrap();
        assert_eq!(reply.text, "último");
        assert_eq!(reply.usage.model, None);
        assert_eq!(reply.usage.input_tokens, None);
    }

    #[test]
    fn session_error_modelo_no_disponible_es_model_unavailable() {
        let salida = r#"{"type":"session.error","data":{"message":"Model gpt-x not available"}}"#;
        assert_eq!(
            parse(Some(0), salida, "", false, false, "gpt-x", (None, None)).unwrap_err(),
            AgentError::ModelUnavailable("Model gpt-x not available".to_owned())
        );
        let salida = r#"{"type":"session.error","data":{"message":"fallo de sesión"}}"#;
        assert_eq!(
            parse(Some(0), salida, "", false, false, "auto", (None, None)).unwrap_err(),
            AgentError::Failed("fallo de sesión".to_owned())
        );
    }

    #[test]
    fn errores_de_modelo_siguen_las_cuatro_frases() {
        for mensaje in [
            "model not supported",
            "Model does not exist",
            "MODEL NOT FOUND",
            "model is not available",
        ] {
            let salida = json!({"type": "session.error", "data": {"message": mensaje}}).to_string();
            assert!(matches!(
                parse(Some(0), &salida, "", false, false, "m", (None, None)),
                Err(AgentError::ModelUnavailable(_))
            ));
        }
        let salida = r#"{"type":"session.error","data":{"message":"model error sin frase"}}"#;
        assert!(matches!(
            parse(Some(0), salida, "", false, false, "m", (None, None)),
            Err(AgentError::Failed(_))
        ));
    }

    #[test]
    fn codigo_o_exit_code_distinto_de_cero_es_failed_con_stderr() {
        let err = parse(
            Some(1),
            COPILOT_OK,
            "fallo visible",
            false,
            false,
            "auto",
            (None, None),
        )
        .unwrap_err();
        assert_eq!(err, AgentError::Failed("fallo visible".to_owned()));
        let salida = "{\"type\":\"assistant.message\",\"data\":{\"content\":\"hola\",\"model\":\"auto\"}}\n{\"type\":\"result\",\"exitCode\":2}\n";
        let err = parse(Some(0), salida, "", false, false, "auto", (None, None)).unwrap_err();
        assert_eq!(
            err,
            AgentError::Failed("Copilot terminó con código 2".to_owned())
        );
    }

    #[test]
    fn fallo_conserva_tokens_y_modelo_informados() {
        let salida = "{\"type\":\"assistant.message\",\"data\":{\"content\":\"hola\",\"model\":\"otro\"}}\n{\"type\":\"session.error\",\"data\":{\"message\":\"fallo\"}}\n";
        let (err, usage) = parse_with_usage(
            Some(1),
            salida,
            "",
            false,
            false,
            "auto",
            (Some(10), Some(4)),
        )
        .unwrap_err();
        assert_eq!(err, AgentError::Failed("fallo".to_owned()));
        assert_eq!(
            usage,
            Usage {
                cost_usd: None,
                input_tokens: Some(10),
                output_tokens: Some(4),
                model: Some("otro".to_owned()),
            }
        );
        assert_eq!(partial_usage(salida, "auto", (Some(10), Some(4))), usage);

        let sin_result = r#"{"type":"assistant.message","data":{"content":"hola","model":"otro"}}"#;
        let (err, usage) = parse_with_usage(
            Some(0),
            sin_result,
            "",
            false,
            false,
            "auto",
            (Some(10), Some(4)),
        )
        .unwrap_err();
        assert!(matches!(err, AgentError::InvalidReply(_)));
        assert_eq!(usage.input_tokens, Some(10));
        assert_eq!(usage.output_tokens, Some(4));
        assert_eq!(usage.model.as_deref(), Some("otro"));

        let sin_json = "{\"type\":\"assistant.message\",\"data\":{\"content\":\"no\",\"model\":\"otro\"}}\n{\"type\":\"result\",\"exitCode\":0}\n";
        let (err, usage) = parse_with_usage(
            Some(0),
            sin_json,
            "",
            false,
            true,
            "auto",
            (Some(10), Some(4)),
        )
        .unwrap_err();
        assert!(matches!(err, AgentError::InvalidReply(_)));
        assert_eq!(usage.input_tokens, Some(10));
        assert_eq!(usage.output_tokens, Some(4));
    }

    #[test]
    fn fallo_sin_uso_informado_deja_tokens_y_modelo_desconocidos() {
        let salida = r#"{"type":"session.error","data":{"message":"fallo"}}"#;
        let (_, usage) =
            parse_with_usage(Some(0), salida, "", false, false, "auto", (None, None)).unwrap_err();
        assert_eq!(usage, Usage::unknown());
        let misma = "{\"type\":\"assistant.message\",\"data\":{\"content\":\"hola\",\"model\":\"auto\"}}\n{\"type\":\"result\",\"exitCode\":2}\n";
        let (_, usage) =
            parse_with_usage(Some(0), misma, "", false, false, "auto", (None, None)).unwrap_err();
        assert_eq!(usage, Usage::unknown());
        assert_eq!(
            partial_usage("no es json", "auto", (None, None)),
            Usage::unknown()
        );
    }

    #[test]
    fn falta_result_es_invalid_reply() {
        let salida = r#"{"type":"assistant.message","data":{"content":"hola","model":"auto"}}"#;
        assert!(matches!(
            parse(Some(0), salida, "", false, false, "auto", (None, None)),
            Err(AgentError::InvalidReply(_))
        ));
    }

    #[test]
    fn sin_texto_o_en_blanco_es_failed() {
        for stdout in [
            "{\"type\":\"result\",\"exitCode\":0}\n",
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"   \",\"model\":\"auto\"}}\n{\"type\":\"result\",\"exitCode\":0}\n",
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"\",\"model\":\"auto\"}}\n{\"type\":\"result\",\"exitCode\":0}\n",
        ] {
            assert!(matches!(
                parse(Some(0), stdout, "", false, false, "auto", (None, None)),
                Err(AgentError::Failed(_))
            ));
        }
    }

    #[test]
    fn esquema_extrae_json_o_es_invalid_reply() {
        let salida = "{\"type\":\"assistant.message\",\"data\":{\"content\":\"Aquí: {\\\"a\\\":1}\",\"model\":\"auto\"}}\n{\"type\":\"result\",\"exitCode\":0}";
        let reply = parse(Some(0), salida, "", false, true, "auto", (None, None)).unwrap();
        assert_eq!(reply.json, Some(json!({"a": 1})));
        let salida = "{\"type\":\"assistant.message\",\"data\":{\"content\":\"no\",\"model\":\"auto\"}}\n{\"type\":\"result\",\"exitCode\":0}";
        assert!(matches!(
            parse(Some(0), salida, "", false, true, "auto", (None, None)),
            Err(AgentError::InvalidReply(_))
        ));
    }

    #[test]
    fn recortado_se_refleja_en_los_mensajes() {
        let err = parse(Some(1), "", "error", true, false, "auto", (None, None)).unwrap_err();
        assert!(err.to_string().contains("recortada"));
        let err = parse(Some(0), "", "", true, false, "auto", (None, None)).unwrap_err();
        assert!(err.to_string().contains("recortada"));
        let salida = r#"{"type":"session.error","data":{"message":"fallo"}}"#;
        let err = parse(Some(0), salida, "", true, false, "auto", (None, None)).unwrap_err();
        assert!(err.to_string().contains("recortada"));
    }

    #[test]
    fn usage_suma_todos_los_modelos_y_ignora_ausentes() {
        let text = r#"{"modelMetrics":{"a":{"usage":{"inputTokens":10,"outputTokens":2}},"b":{"usage":{"inputTokens":5,"outputTokens":7,"cacheReadTokens":99}},"c":{}}}"#;
        assert_eq!(parse_usage(text), (Some(15), Some(9)));
        assert_eq!(parse_usage(r#"{"modelMetrics":{}}"#), (None, None));
        assert_eq!(parse_usage("no es json"), (None, None));
        assert_eq!(parse_usage("{}"), (None, None));
    }

    #[test]
    fn stderr_se_limita_a_los_ultimos_2000_caracteres() {
        let stderr = format!("{}FINAL", "c".repeat(2500));
        let err = parse(Some(1), "", &stderr, false, false, "auto", (None, None)).unwrap_err();
        let AgentError::Failed(message) = err else {
            panic!("se esperaba Failed");
        };
        assert_eq!(message.chars().count(), 2000);
        assert!(message.ends_with("FINAL"));
    }
}
