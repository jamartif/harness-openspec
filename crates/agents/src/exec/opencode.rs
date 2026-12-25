use std::ffi::{OsStr, OsString};
use std::path::Path;

use serde_json::Value;

use super::schema::extract_json;
use super::{set_env, tail_chars, with_truncated, Access, AgentError, ParsedReply, Usage};

const CONFIG_READ_ONLY: &str = r#"{"permission":{"*":"deny","read":{"*":"allow","*.env":"deny","*.env.*":"deny"},"glob":"allow","grep":"allow","external_directory":"deny"}}"#;
const CONFIG_EDIT: &str = r#"{"permission":{"*":"deny","read":{"*":"allow","*.env":"deny","*.env.*":"deny"},"glob":"allow","grep":"allow","external_directory":"deny","edit":"allow","write":"allow"}}"#;

/// Argumentos exactos de OpenCode.
pub(crate) fn build_args(model: &str, effort: Option<&str>) -> Vec<OsString> {
    let model = match effort {
        Some(effort) => format!("{model}#{effort}"),
        None => model.to_owned(),
    };
    vec![
        OsString::from("run"),
        OsString::from("--standalone"),
        OsString::from("--format"),
        OsString::from("json"),
        OsString::from("-m"),
        OsString::from(model),
    ]
}

/// Contenido de `OPENCODE_CONFIG_CONTENT` según el acceso.
pub(crate) fn config_content(access: Access) -> &'static str {
    match access {
        Access::ReadOnly => CONFIG_READ_ONLY,
        Access::EditFiles => CONFIG_EDIT,
    }
}

/// Entorno de OpenCode: sustituye XDG_CONFIG_HOME y añade la configuración.
pub(crate) fn build_env(
    mut env: Vec<(OsString, OsString)>,
    config_dir: &Path,
    access: Access,
) -> Vec<(OsString, OsString)> {
    set_env(&mut env, "XDG_CONFIG_HOME", config_dir.as_os_str());
    set_env(&mut env, "OPENCODE_DISABLE_CLAUDE_CODE", OsStr::new("1"));
    set_env(
        &mut env,
        "OPENCODE_CONFIG_CONTENT",
        OsStr::new(config_content(access)),
    );
    env
}

fn add_step_finish(
    part: &Value,
    cost: &mut Option<f64>,
    input_tokens: &mut Option<u64>,
    output_tokens: &mut Option<u64>,
) {
    if let Some(step_cost) = part.get("cost").and_then(Value::as_f64) {
        *cost = Some(cost.unwrap_or(0.0) + step_cost);
    }
    let Some(tokens) = part.get("tokens").and_then(Value::as_object) else {
        return;
    };
    let mut has_input = false;
    let mut add_input = 0u64;
    if let Some(count) = tokens.get("input").and_then(Value::as_u64) {
        has_input = true;
        add_input = add_input.saturating_add(count);
    }
    if let Some(cache) = tokens.get("cache").and_then(Value::as_object) {
        if let Some(count) = cache.get("read").and_then(Value::as_u64) {
            has_input = true;
            add_input = add_input.saturating_add(count);
        }
        if let Some(count) = cache.get("write").and_then(Value::as_u64) {
            has_input = true;
            add_input = add_input.saturating_add(count);
        }
    }
    if has_input {
        *input_tokens = Some(input_tokens.unwrap_or(0).saturating_add(add_input));
    }

    let mut has_output = false;
    let mut add_output = 0u64;
    if let Some(count) = tokens.get("output").and_then(Value::as_u64) {
        has_output = true;
        add_output = add_output.saturating_add(count);
    }
    if let Some(count) = tokens.get("reasoning").and_then(Value::as_u64) {
        has_output = true;
        add_output = add_output.saturating_add(count);
    }
    if has_output {
        *output_tokens = Some(output_tokens.unwrap_or(0).saturating_add(add_output));
    }
}

fn usage_from(cost: Option<f64>, input_tokens: Option<u64>, output_tokens: Option<u64>) -> Usage {
    let cost_usd = match cost {
        Some(value) if value != 0.0 => Some(value),
        _ => None,
    };
    Usage {
        cost_usd,
        input_tokens,
        output_tokens,
        model: None,
    }
}

/// Uso parcial de la salida de OpenCode aunque la llamada se interrumpa.
pub(crate) fn partial_usage(stdout: &str) -> Usage {
    let mut cost: Option<f64> = None;
    let mut input_tokens: Option<u64> = None;
    let mut output_tokens: Option<u64> = None;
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
        if object.get("type").and_then(Value::as_str) == Some("step_finish") {
            if let Some(part) = object.get("part") {
                add_step_finish(part, &mut cost, &mut input_tokens, &mut output_tokens);
            }
        }
    }
    usage_from(cost, input_tokens, output_tokens)
}

/// Interpreta la salida de OpenCode, un evento JSON por línea.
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
    let mut last_text: Option<String> = None;
    let mut error: Option<AgentError> = None;
    let mut cost: Option<f64> = None;
    let mut input_tokens: Option<u64> = None;
    let mut output_tokens: Option<u64> = None;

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
            Some("text") => {
                if let Some(text) = object
                    .get("part")
                    .and_then(|part| part.get("text"))
                    .and_then(Value::as_str)
                {
                    last_text = Some(text.to_owned());
                }
            }
            Some("step_finish") => {
                if let Some(part) = object.get("part") {
                    add_step_finish(part, &mut cost, &mut input_tokens, &mut output_tokens);
                }
            }
            Some("error") if error.is_none() => {
                error = Some(parse_error(object.get("error")));
            }
            _ => {}
        }
    }

    let usage = usage_from(cost, input_tokens, output_tokens);
    if let Some(error) = error {
        return Err((error, usage));
    }
    if code != Some(0) {
        let tail = tail_chars(stderr, 2000);
        let message = if tail.is_empty() {
            match code {
                Some(value) => format!("OpenCode terminó con código {value}"),
                None => "OpenCode terminó sin código de salida".to_owned(),
            }
        } else {
            tail
        };
        return Err((
            AgentError::Failed(with_truncated(message, truncated)),
            usage,
        ));
    }

    let Some(text) = last_text.filter(|text| !text.is_empty()) else {
        return Err((
            AgentError::Failed(with_truncated(
                "OpenCode no devolvió texto".to_owned(),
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
                        "la respuesta de OpenCode no contiene un objeto JSON legible".to_owned(),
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

fn parse_error(error: Option<&Value>) -> AgentError {
    let kind = error
        .and_then(|value| value.get("type"))
        .and_then(Value::as_str);
    let message = error
        .and_then(|value| value.get("message"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if kind == Some("provider.no-route") {
        let message = if message.is_empty() {
            "modelo no disponible".to_owned()
        } else {
            message.to_owned()
        };
        return AgentError::ModelUnavailable(message);
    }
    if !message.is_empty() {
        return AgentError::Failed(message.to_owned());
    }
    if let Some(kind) = kind {
        return AgentError::Failed(kind.to_owned());
    }
    AgentError::Failed("error de OpenCode".to_owned())
}

#[cfg(test)]
mod tests {
    use super::super::schema::build_prompt;
    use super::*;
    use serde_json::json;

    const OPENCODE_OK: &str = "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"hola\"}}\n{\"type\":\"step_finish\",\"part\":{\"type\":\"step-finish\",\"reason\":\"stop\",\"cost\":0,\"tokens\":{\"input\":256,\"output\":198,\"reasoning\":365,\"cache\":{\"read\":4096,\"write\":0}}}}";
    const OPENCODE_MODELO_INEXISTENTE: &str = r#"{"type":"error","error":{"type":"provider.no-route","message":"Model unavailable: opencode-go/no-existe"}}"#;

    fn args_as_strings(args: Vec<OsString>) -> Vec<String> {
        args.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn argumentos_exactos() {
        let args = args_as_strings(build_args("opencode-go/deepseek-v4.1-flash", None));
        assert_eq!(
            args,
            [
                "run",
                "--standalone",
                "--format",
                "json",
                "-m",
                "opencode-go/deepseek-v4.1-flash",
            ]
        );
        let args = args_as_strings(build_args("opencode-go/deepseek-v4.1-flash", Some("high")));
        assert_eq!(
            args,
            [
                "run",
                "--standalone",
                "--format",
                "json",
                "-m",
                "opencode-go/deepseek-v4.1-flash#high",
            ]
        );
    }

    #[test]
    fn configuracion_de_acceso_exacta() {
        assert_eq!(
            config_content(Access::ReadOnly),
            r#"{"permission":{"*":"deny","read":{"*":"allow","*.env":"deny","*.env.*":"deny"},"glob":"allow","grep":"allow","external_directory":"deny"}}"#
        );
        let edit: Value = serde_json::from_str(config_content(Access::EditFiles)).unwrap();
        assert_eq!(edit["permission"]["edit"], json!("allow"));
        assert_eq!(edit["permission"]["write"], json!("allow"));
        assert_eq!(edit["permission"]["*"], json!("deny"));
        assert_eq!(edit["permission"]["read"]["*.env"], json!("deny"));
        assert_eq!(edit["permission"]["external_directory"], json!("deny"));
    }

    #[test]
    fn entorno_sustituye_xdg_y_añade_variables() {
        let base = vec![
            (OsString::from("PATH"), OsString::from("/bin")),
            (OsString::from("XDG_CONFIG_HOME"), OsString::from("/viejo")),
            (OsString::from("HOME"), OsString::from("/casa")),
        ];
        let env = build_env(base, Path::new("/temporal/vacio"), Access::ReadOnly);
        let find = |key: &str| -> Vec<String> {
            env.iter()
                .filter(|(name, _)| name == key)
                .map(|(_, value)| value.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(find("XDG_CONFIG_HOME"), ["/temporal/vacio"]);
        assert_eq!(find("OPENCODE_DISABLE_CLAUDE_CODE"), ["1"]);
        assert_eq!(find("OPENCODE_CONFIG_CONTENT"), [CONFIG_READ_ONLY]);
        assert_eq!(find("PATH"), ["/bin"]);
        assert_eq!(find("HOME"), ["/casa"]);
    }

    #[test]
    fn prompt_sin_esquema_no_cambia_y_con_esquema_lo_añade() {
        assert_eq!(build_prompt("hola", None), "hola");
        let schema = json!({"type": "object"});
        let prompt = build_prompt("hola", Some(&schema));
        assert!(prompt.starts_with("hola\n\n"));
        assert!(prompt.contains("objeto JSON"));
        assert!(prompt.contains(&schema.to_string()));
    }

    #[test]
    fn interpreta_muestra_real_correcta() {
        let reply = parse(Some(0), OPENCODE_OK, "", false, false).unwrap();
        assert_eq!(reply.text, "hola");
        assert_eq!(reply.json, None);
        assert_eq!(
            reply.usage,
            Usage {
                cost_usd: None,
                input_tokens: Some(256 + 4096),
                output_tokens: Some(198 + 365),
                model: None,
            }
        );
    }

    #[test]
    fn modelo_inexistente_es_model_unavailable() {
        assert_eq!(
            parse(Some(1), OPENCODE_MODELO_INEXISTENTE, "", false, false).unwrap_err(),
            AgentError::ModelUnavailable("Model unavailable: opencode-go/no-existe".to_owned())
        );
    }

    #[test]
    fn evento_de_error_gana_aunque_haya_texto_antes() {
        let salida = format!(
            "{}\n{}",
            r#"{"type":"text","part":{"type":"text","text":"hola"}}"#, OPENCODE_MODELO_INEXISTENTE
        );
        assert_eq!(
            parse(Some(1), &salida, "", false, false).unwrap_err(),
            AgentError::ModelUnavailable("Model unavailable: opencode-go/no-existe".to_owned())
        );
    }

    #[test]
    fn fallo_conserva_tokens_y_coste_de_step_finish() {
        let salida = format!(
            "{}\n{}\n{}",
            r#"{"type":"step_finish","part":{"cost":0.002,"tokens":{"input":10,"output":5,"reasoning":2,"cache":{"read":3,"write":1}}}}"#,
            r#"{"type":"text","part":{"text":"hola"}}"#,
            OPENCODE_MODELO_INEXISTENTE
        );
        let (err, usage) = parse_with_usage(Some(1), &salida, "", false, false).unwrap_err();
        assert!(matches!(err, AgentError::ModelUnavailable(_)));
        assert_eq!(
            usage,
            Usage {
                cost_usd: Some(0.002),
                input_tokens: Some(14),
                output_tokens: Some(7),
                model: None,
            }
        );
        assert_eq!(partial_usage(&salida), usage);

        let sin_json = format!(
            "{}\n{}\n{}",
            r#"{"type":"step_finish","part":{"cost":0.002,"tokens":{"input":10,"output":5}}}"#,
            r#"{"type":"text","part":{"text":"no json"}}"#,
            ""
        );
        let (err, usage) = parse_with_usage(Some(0), &sin_json, "", false, true).unwrap_err();
        assert!(matches!(err, AgentError::InvalidReply(_)));
        assert_eq!(usage.cost_usd, Some(0.002));
        assert_eq!(usage.input_tokens, Some(10));
        assert_eq!(usage.output_tokens, Some(5));

        let codigo = format!(
            "{}\n{}",
            r#"{"type":"step_finish","part":{"cost":0.003,"tokens":{"input":4,"output":2}}}"#,
            r#"{"type":"text","part":{"text":"hola"}}"#
        );
        let (err, usage) = parse_with_usage(Some(2), &codigo, "fallo", false, false).unwrap_err();
        assert!(matches!(err, AgentError::Failed(_)));
        assert_eq!(usage.cost_usd, Some(0.003));
        assert_eq!(usage.input_tokens, Some(4));
        assert_eq!(usage.output_tokens, Some(2));
    }

    #[test]
    fn fallo_sin_uso_informado_deja_uso_desconocido() {
        let (_, usage) =
            parse_with_usage(Some(1), OPENCODE_MODELO_INEXISTENTE, "", false, false).unwrap_err();
        assert_eq!(usage, Usage::unknown());
        let (_, usage) = parse_with_usage(Some(0), "", "", false, false).unwrap_err();
        assert_eq!(usage, Usage::unknown());
        assert_eq!(partial_usage("no es json"), Usage::unknown());
    }

    #[test]
    fn error_desconocido_es_failed() {
        let salida = r#"{"type":"error","error":{"type":"otro","message":"falló algo"}}"#;
        assert_eq!(
            parse(Some(0), salida, "", false, false).unwrap_err(),
            AgentError::Failed("falló algo".to_owned())
        );
    }

    #[test]
    fn ignora_lineas_no_json_y_toma_el_ultimo_texto() {
        let salida = "aviso\n{\"type\":\"text\",\"part\":{\"text\":\"primero\"}}\nno json\n{\"type\":\"text\",\"part\":{\"text\":\"segundo\"}}\n";
        let reply = parse(Some(0), salida, "", false, false).unwrap();
        assert_eq!(reply.text, "segundo");
    }

    #[test]
    fn suma_varios_step_finish_y_conserva_coste_no_nulo() {
        let salida = concat!(
            "{\"type\":\"step_finish\",\"part\":{\"cost\":0.001,\"tokens\":{\"input\":1,\"output\":2,\"reasoning\":3,\"cache\":{\"read\":4,\"write\":5}}}}\n",
            "{\"type\":\"text\",\"part\":{\"text\":\"fin\"}}\n",
            "{\"type\":\"step_finish\",\"part\":{\"cost\":0.002,\"tokens\":{\"input\":10,\"output\":20,\"reasoning\":30,\"cache\":{\"read\":40,\"write\":50}}}}\n",
        );
        let reply = parse(Some(0), salida, "", false, false).unwrap();
        assert_eq!(reply.usage.cost_usd, Some(0.003));
        assert_eq!(reply.usage.input_tokens, Some(1 + 4 + 5 + 10 + 40 + 50));
        assert_eq!(reply.usage.output_tokens, Some(2 + 3 + 20 + 30));
    }

    #[test]
    fn coste_cero_y_tokens_ausentes_son_none() {
        let salida = r#"{"type":"text","part":{"text":"hola"}}
{"type":"step_finish","part":{"cost":0}}"#;
        let reply = parse(Some(0), salida, "", false, false).unwrap();
        assert_eq!(reply.usage.cost_usd, None);
        assert_eq!(reply.usage.input_tokens, None);
        assert_eq!(reply.usage.output_tokens, None);
    }

    #[test]
    fn sin_texto_y_sin_error_es_failed() {
        let salida = r#"{"type":"step_finish","part":{"cost":0.1}}"#;
        assert!(matches!(
            parse(Some(0), salida, "", false, false),
            Err(AgentError::Failed(_))
        ));
        assert!(matches!(
            parse(Some(0), "", "", false, false),
            Err(AgentError::Failed(_))
        ));
    }

    #[test]
    fn codigo_distinto_de_cero_sin_error_falla_con_stderr() {
        let err = parse(Some(2), OPENCODE_OK, "fallo en stderr", false, false).unwrap_err();
        assert_eq!(err, AgentError::Failed("fallo en stderr".to_owned()));
    }

    #[test]
    fn stderr_se_limita_a_los_ultimos_2000_caracteres() {
        let stderr = format!("{}FINAL", "b".repeat(2500));
        let err = parse(Some(1), "", &stderr, false, false).unwrap_err();
        let AgentError::Failed(message) = err else {
            panic!("se esperaba Failed");
        };
        assert_eq!(message.chars().count(), 2000);
        assert!(message.ends_with("FINAL"));
    }

    #[test]
    fn extrae_json_en_bloque_markdown_y_entre_llaves() {
        let salida = "{\"type\":\"text\",\"part\":{\"text\":\"Aquí está:\\n```json\\n{\\\"a\\\":1}\\n```\"}}";
        let reply = parse(Some(0), salida, "", false, true).unwrap();
        assert_eq!(reply.json, Some(json!({"a": 1})));

        let salida = "{\"type\":\"text\",\"part\":{\"text\":\"texto antes {\\\"a\\\":{\\\"b\\\":2}} texto después\"}}";
        let reply = parse(Some(0), salida, "", false, true).unwrap();
        assert_eq!(reply.json, Some(json!({"a": {"b": 2}})));
    }

    #[test]
    fn esquema_sin_json_legible_es_invalid_reply() {
        let salida = r#"{"type":"text","part":{"text":"no hay json"}}"#;
        assert!(matches!(
            parse(Some(0), salida, "", false, true),
            Err(AgentError::InvalidReply(_))
        ));
        let err = parse(Some(0), salida, "", true, true).unwrap_err();
        assert!(err.to_string().contains("recortada"));
    }

    #[test]
    fn salida_recortada_sin_texto_lo_dice() {
        let err = parse(Some(0), "{\"type\":\"text\"", "", true, false).unwrap_err();
        assert!(err.to_string().contains("recortada"));
    }
}
