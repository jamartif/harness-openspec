use std::ffi::{OsStr, OsString};

use serde_json::Value;

use super::{tail_chars, with_truncated, Access, AgentError, ParsedReply, Usage};

const SETTINGS: &str = r#"{"permissions":{"deny":["Read(**/.env)","Read(**/.env.*)"]}}"#;

/// Argumentos exactos de Claude según el acceso, el esfuerzo y el esquema opcional.
pub(crate) fn build_args(
    access: Access,
    model: &str,
    effort: Option<&str>,
    schema: Option<&Value>,
) -> Vec<OsString> {
    let tools = match access {
        Access::ReadOnly => "Read,Glob,Grep",
        Access::EditFiles => "Read,Glob,Grep,Edit,Write",
    };
    let permission_mode = match access {
        Access::ReadOnly => "default",
        Access::EditFiles => "acceptEdits",
    };
    let mut args = vec![
        OsString::from("-p"),
        OsString::from("--model"),
        OsString::from(model),
        OsString::from("--setting-sources"),
        OsString::from(""),
        OsString::from("--strict-mcp-config"),
        OsString::from("--disable-slash-commands"),
        OsString::from("--no-session-persistence"),
        OsString::from("--output-format"),
        OsString::from("json"),
        OsString::from("--tools"),
        OsString::from(tools),
        OsString::from("--permission-mode"),
        OsString::from(permission_mode),
        OsString::from("--settings"),
        OsString::from(SETTINGS),
    ];
    if let Some(effort) = effort {
        args.push(OsString::from("--effort"));
        args.push(OsString::from(effort));
    }
    if let Some(schema) = schema {
        // Claude 2.1.358 rechaza cualquier esquema que declare su dialecto.
        let mut schema = schema.clone();
        if let Some(fields) = schema.as_object_mut() {
            fields.remove("$schema");
        }
        args.push(OsString::from("--json-schema"));
        args.push(OsString::from(schema.to_string()));
    }
    args
}

/// Entorno filtrado con el PATH de búsqueda indicado.
pub(crate) fn build_env(search_path: &OsStr) -> Vec<(OsString, OsString)> {
    harness_runner::filtered_env(search_path)
}

/// Interpreta la salida de Claude, mirando el JSON antes que el código de salida.
#[cfg(test)]
pub(crate) fn parse(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    truncated: bool,
    schema_requested: bool,
) -> Result<ParsedReply, AgentError> {
    parse_with_usage(code, stdout, stderr, truncated, schema_requested)
        .map_err(|(error, _usage)| error)
}

/// Como `parse`, devolviendo también el uso informado cuando la llamada falla.
pub(crate) fn parse_with_usage(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    truncated: bool,
    schema_requested: bool,
) -> Result<ParsedReply, (AgentError, Usage)> {
    let Some(object) = result_object(stdout) else {
        return Err((no_result_error(code, stderr, truncated), Usage::unknown()));
    };

    let usage = usage_from(&object);
    let result_text = object
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let is_error = object
        .get("is_error")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if is_error {
        let message = if result_text.is_empty() {
            "Claude informó de un error".to_owned()
        } else {
            result_text.to_owned()
        };
        let status = object.get("api_error_status").and_then(Value::as_u64);
        if status == Some(404) {
            return Err((AgentError::ModelUnavailable(message), usage));
        }
        return Err((AgentError::Failed(message), usage));
    }

    let text = result_text.to_owned();
    let json = object
        .get("structured_output")
        .filter(|value| !value.is_null())
        .cloned();
    if schema_requested && json.is_none() {
        return Err((
            AgentError::InvalidReply(with_truncated(
                "la respuesta de Claude no contiene structured_output".to_owned(),
                truncated,
            )),
            usage,
        ));
    }

    Ok(ParsedReply { text, json, usage })
}

/// Uso parcial de la salida de Claude aunque la llamada se interrumpa.
pub(crate) fn partial_usage(stdout: &str) -> Usage {
    result_object(stdout)
        .map(|object| usage_from(&object))
        .unwrap_or_else(Usage::unknown)
}

fn result_object(stdout: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(stdout.trim()).ok()?;
    match value {
        Value::Array(items) => items
            .into_iter()
            .rev()
            .find(|item| item.get("type").and_then(Value::as_str) == Some("result")),
        other => {
            if other.get("type").and_then(Value::as_str) == Some("result") {
                Some(other)
            } else {
                None
            }
        }
    }
}

fn no_result_error(code: Option<i32>, stderr: &str, truncated: bool) -> AgentError {
    if code == Some(0) {
        return AgentError::InvalidReply(with_truncated(
            "la salida de Claude no contiene un objeto result legible".to_owned(),
            truncated,
        ));
    }
    let tail = tail_chars(stderr, 2000);
    let message = if tail.is_empty() {
        match code {
            Some(value) => format!("Claude terminó con código {value}"),
            None => "Claude terminó sin código de salida".to_owned(),
        }
    } else {
        tail
    };
    AgentError::Failed(with_truncated(message, truncated))
}

fn usage_from(object: &Value) -> Usage {
    let cost_usd = object.get("total_cost_usd").and_then(Value::as_f64);
    let mut input_tokens: Option<u64> = None;
    let mut output_tokens: Option<u64> = None;
    if let Some(models) = object.get("modelUsage").and_then(Value::as_object) {
        for entry in models.values() {
            for key in [
                "inputTokens",
                "cacheReadInputTokens",
                "cacheCreationInputTokens",
            ] {
                if let Some(count) = entry.get(key).and_then(Value::as_u64) {
                    input_tokens = Some(input_tokens.unwrap_or(0).saturating_add(count));
                }
            }
            if let Some(count) = entry.get("outputTokens").and_then(Value::as_u64) {
                output_tokens = Some(output_tokens.unwrap_or(0).saturating_add(count));
            }
        }
    }
    let mut usage = Usage {
        cost_usd,
        input_tokens,
        output_tokens,
        model: None,
    };
    let is_error = object
        .get("is_error")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if is_error
        && usage.input_tokens.is_none()
        && usage.output_tokens.is_none()
        && usage.cost_usd == Some(0.0)
    {
        usage.cost_usd = None;
    }
    usage
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CLAUDE_OK: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"texto","structured_output":{"a":1},"total_cost_usd":0.005,"api_error_status":null,"modelUsage":{"claude-haiku-5-5":{"inputTokens":1553,"outputTokens":4026,"cacheReadInputTokens":30846,"cacheCreationInputTokens":12878,"costUSD":0.005}}}"#;
    const CLAUDE_MODELO_INEXISTENTE: &str = r#"{"type":"result","subtype":"success","is_error":true,"api_error_status":404,"result":"There's an issue with the selected model (no-existe). It may not exist or you may not have access to it.","total_cost_usd":0,"modelUsage":{}}"#;

    fn args_as_strings(args: Vec<OsString>) -> Vec<String> {
        args.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn argumentos_exactos_solo_lectura() {
        let args = args_as_strings(build_args(Access::ReadOnly, "claude-haiku-5-5", None, None));
        assert_eq!(
            args,
            [
                "-p",
                "--model",
                "claude-haiku-5-5",
                "--setting-sources",
                "",
                "--strict-mcp-config",
                "--disable-slash-commands",
                "--no-session-persistence",
                "--output-format",
                "json",
                "--tools",
                "Read,Glob,Grep",
                "--permission-mode",
                "default",
                "--settings",
                r#"{"permissions":{"deny":["Read(**/.env)","Read(**/.env.*)"]}}"#,
            ]
        );
    }

    #[test]
    fn argumentos_exactos_edicion_y_esquema() {
        let schema = json!({"type": "object", "properties": {"a": {"type": "number"}}});
        let args = args_as_strings(build_args(
            Access::EditFiles,
            "claude-opus-5-6",
            None,
            Some(&schema),
        ));
        assert_eq!(
            args,
            [
                "-p",
                "--model",
                "claude-opus-5-6",
                "--setting-sources",
                "",
                "--strict-mcp-config",
                "--disable-slash-commands",
                "--no-session-persistence",
                "--output-format",
                "json",
                "--tools",
                "Read,Glob,Grep,Edit,Write",
                "--permission-mode",
                "acceptEdits",
                "--settings",
                r#"{"permissions":{"deny":["Read(**/.env)","Read(**/.env.*)"]}}"#,
                "--json-schema",
                &schema.to_string(),
            ]
        );
    }

    #[test]
    fn argumentos_con_esfuerzo_añaden_effort() {
        let schema = json!({"type": "object"});
        let args = args_as_strings(build_args(
            Access::ReadOnly,
            "claude-opus-5-6",
            Some("high"),
            Some(&schema),
        ));
        let effort = args.iter().position(|arg| arg == "--effort").unwrap();
        assert_eq!(args[effort + 1], "high");
        assert_eq!(args.last().unwrap(), &schema.to_string());
    }

    #[test]
    fn el_esquema_va_sin_dialecto() {
        let schema =
            json!({"$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object"});
        let args = args_as_strings(build_args(Access::ReadOnly, "m", None, Some(&schema)));
        assert_eq!(args.last().unwrap(), r#"{"type":"object"}"#);
    }

    #[test]
    fn interpreta_muestra_real_correcta() {
        let reply = parse(Some(0), CLAUDE_OK, "", false, true).unwrap();
        assert_eq!(reply.text, "texto");
        assert_eq!(reply.json, Some(json!({"a": 1})));
        assert_eq!(
            reply.usage,
            Usage {
                cost_usd: Some(0.005),
                input_tokens: Some(1553 + 30846 + 12878),
                output_tokens: Some(4026),
                model: None,
            }
        );
    }

    #[test]
    fn sin_esquema_no_exige_structured_output() {
        let salida = r#"{"type":"result","is_error":false,"result":"hola"}"#;
        let reply = parse(Some(0), salida, "", false, false).unwrap();
        assert_eq!(reply.text, "hola");
        assert_eq!(reply.json, None);
        assert_eq!(
            reply.usage,
            Usage {
                cost_usd: None,
                input_tokens: None,
                output_tokens: None,
                model: None,
            }
        );
    }

    #[test]
    fn con_esquema_sin_structured_output_es_invalid_reply() {
        let salida = r#"{"type":"result","is_error":false,"result":"hola"}"#;
        assert!(matches!(
            parse(Some(0), salida, "", false, true),
            Err(AgentError::InvalidReply(_))
        ));
        let err = parse(Some(0), salida, "", true, true).unwrap_err();
        assert!(err.to_string().contains("recortada"));
    }

    #[test]
    fn modelo_inexistente_es_model_unavailable() {
        let err = parse(Some(1), CLAUDE_MODELO_INEXISTENTE, "", false, false).unwrap_err();
        assert_eq!(
            err,
            AgentError::ModelUnavailable(
                "There's an issue with the selected model (no-existe). It may not exist or you may not have access to it.".to_owned()
            )
        );
    }

    #[test]
    fn modelo_inexistente_sin_tokens_no_inventa_coste_cero() {
        let (err, usage) =
            parse_with_usage(Some(1), CLAUDE_MODELO_INEXISTENTE, "", false, false).unwrap_err();
        assert!(matches!(err, AgentError::ModelUnavailable(_)));
        assert_eq!(usage, Usage::unknown());
        assert_eq!(partial_usage(CLAUDE_MODELO_INEXISTENTE), Usage::unknown());
    }

    #[test]
    fn error_sin_404_es_failed_con_result() {
        let salida =
            r#"{"type":"result","is_error":true,"api_error_status":500,"result":"se rompió"}"#;
        assert_eq!(
            parse(Some(0), salida, "", false, false).unwrap_err(),
            AgentError::Failed("se rompió".to_owned())
        );
    }

    #[test]
    fn error_con_uso_informado_conserva_tokens_y_coste() {
        let salida = r#"{"type":"result","is_error":true,"api_error_status":500,"result":"se rompió","total_cost_usd":0.02,"modelUsage":{"m":{"inputTokens":15,"outputTokens":7}}}"#;
        let (err, usage) = parse_with_usage(Some(1), salida, "", false, false).unwrap_err();
        assert_eq!(err, AgentError::Failed("se rompió".to_owned()));
        assert_eq!(
            usage,
            Usage {
                cost_usd: Some(0.02),
                input_tokens: Some(15),
                output_tokens: Some(7),
                model: None,
            }
        );
        assert_eq!(partial_usage(salida), usage);
    }

    #[test]
    fn invalid_reply_conserva_el_uso_informado() {
        let salida = r#"{"type":"result","is_error":false,"result":"hola","total_cost_usd":0.01,"modelUsage":{"m":{"inputTokens":10,"outputTokens":4}}}"#;
        let (err, usage) = parse_with_usage(Some(0), salida, "", false, true).unwrap_err();
        assert!(matches!(err, AgentError::InvalidReply(_)));
        assert_eq!(usage.cost_usd, Some(0.01));
        assert_eq!(usage.input_tokens, Some(10));
        assert_eq!(usage.output_tokens, Some(4));
    }

    #[test]
    fn fallo_sin_datos_deja_el_uso_desconocido() {
        let salida =
            r#"{"type":"result","is_error":true,"api_error_status":500,"result":"se rompió"}"#;
        let (_, usage) = parse_with_usage(Some(1), salida, "", false, false).unwrap_err();
        assert_eq!(usage, Usage::unknown());
        let (_, usage) =
            parse_with_usage(Some(1), "no es json", "fallo", false, false).unwrap_err();
        assert_eq!(usage, Usage::unknown());
        assert_eq!(partial_usage("no es json"), Usage::unknown());
    }

    #[test]
    fn acepta_lista_y_toma_el_result_final() {
        let salida = r#"[{"type":"system"},{"type":"result","is_error":false,"result":"último"}]"#;
        let reply = parse(Some(0), salida, "", false, false).unwrap();
        assert_eq!(reply.text, "último");
    }

    #[test]
    fn json_valido_con_codigo_1_se_acepta() {
        let salida = r#"{"type":"result","is_error":false,"result":"bien","total_cost_usd":0}"#;
        let reply = parse(Some(1), salida, "aviso", false, false).unwrap();
        assert_eq!(reply.text, "bien");
        assert_eq!(reply.usage.cost_usd, Some(0.0));
    }

    #[test]
    fn coste_y_tokens_ausentes_son_none() {
        let salida = r#"{"type":"result","is_error":false,"result":"x","modelUsage":{}}"#;
        let reply = parse(Some(0), salida, "", false, false).unwrap();
        assert_eq!(reply.usage.cost_usd, None);
        assert_eq!(reply.usage.input_tokens, None);
        assert_eq!(reply.usage.output_tokens, None);
    }

    #[test]
    fn suma_tokens_de_varios_modelos() {
        let salida = r#"{"type":"result","is_error":false,"result":"x","modelUsage":{"a":{"inputTokens":1,"outputTokens":2},"b":{"cacheReadInputTokens":3,"cacheCreationInputTokens":4,"outputTokens":5}}}"#;
        let reply = parse(Some(0), salida, "", false, false).unwrap();
        assert_eq!(reply.usage.input_tokens, Some(8));
        assert_eq!(reply.usage.output_tokens, Some(7));
    }

    #[test]
    fn codigo_uno_sin_json_falla_con_stderr() {
        let err = parse(Some(1), "no es json", "fallo real", false, false).unwrap_err();
        assert_eq!(err, AgentError::Failed("fallo real".to_owned()));
    }

    #[test]
    fn codigo_cero_sin_json_es_invalid_reply() {
        assert!(matches!(
            parse(Some(0), "no es json", "", false, false),
            Err(AgentError::InvalidReply(_))
        ));
    }

    #[test]
    fn salida_recortada_no_interpretable_lo_dice() {
        let err = parse(Some(1), "{\"type\":\"res", "error", true, false).unwrap_err();
        assert!(err.to_string().contains("recortada"));
    }

    #[test]
    fn stderr_se_limita_a_los_ultimos_2000_caracteres() {
        let stderr = format!("{}FINAL", "a".repeat(2500));
        let err = parse(Some(1), "", &stderr, false, false).unwrap_err();
        let AgentError::Failed(message) = err else {
            panic!("se esperaba Failed");
        };
        assert_eq!(message.chars().count(), 2000);
        assert!(message.ends_with("FINAL"));
    }
}
