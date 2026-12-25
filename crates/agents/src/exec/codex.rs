use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::schema::extract_json;
use super::{
    classify_failure, set_env, tail_chars, with_truncated, Access, AgentError, ParsedReply, Usage,
};

const DISABLED_FEATURES: &[&str] = &[
    "apps",
    "plugins",
    "hooks",
    "multi_agent",
    "browser_use",
    "computer_use",
    "image_generation",
    "goals",
];

/// Configuración TOML en línea del sistema de archivos del sandbox.
pub(crate) fn filesystem_config(access: Access, d: &Path) -> String {
    let mode = match access {
        Access::ReadOnly => "read",
        Access::EditFiles => "write",
    };
    let d_text = d.to_string_lossy();
    let d_json = serde_json::to_string(d_text.as_ref())
        .expect("una ruta convertida a texto siempre se serializa como JSON");
    format!(
        r#"{{":minimal"="read",":slash_tmp"="deny",":tmpdir"="write",{d_json}="read",":project_roots"={{"."="{mode}","**/.env"="deny","**/.env.*"="deny"}}}}"#
    )
}

/// Ruta `D` del sandbox: el ejecutable, o la carpeta superior a la que lo
/// contiene si el ejecutable es un `.js` instalado con npm.
pub(crate) fn root_for_program(program: &Path) -> PathBuf {
    let is_js = program
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".js"));
    if is_js {
        if let Some(parent) = program.parent().and_then(Path::parent) {
            return parent.to_path_buf();
        }
    }
    program.to_path_buf()
}

/// Argumentos exactos de Codex.
pub(crate) fn build_args(
    access: Access,
    model: &str,
    effort: Option<&str>,
    d: &Path,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "exec",
        "--json",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "--skip-git-repo-check",
        "--strict-config",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    args.push(OsString::from("-m"));
    args.push(OsString::from(model));
    let mut configs = vec![
        r#"default_permissions="harness""#.to_owned(),
        format!(
            "permissions.harness.filesystem={}",
            filesystem_config(access, d)
        ),
        "permissions.harness.network.enabled=false".to_owned(),
        r#"approval_policy="never""#.to_owned(),
        "project_doc_max_bytes=0".to_owned(),
        "skills.include_instructions=false".to_owned(),
        r#"web_search="disabled""#.to_owned(),
    ];
    if let Some(effort) = effort {
        configs.push(format!(r#"model_reasoning_effort="{effort}""#));
    }
    for config in configs {
        args.push(OsString::from("-c"));
        args.push(OsString::from(config));
    }
    for feature in DISABLED_FEATURES {
        args.push(OsString::from("--disable"));
        args.push(OsString::from(feature));
    }
    args.push(OsString::from("-"));
    args
}

/// Carpeta `CODEX_HOME` del usuario, leída del entorno de la app.
pub(crate) fn user_codex_home() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("CODEX_HOME") {
        if !value.is_empty() {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                return Some(path);
            }
            return std::env::current_dir()
                .map(|current| current.join(&path))
                .ok()
                .or(Some(path));
        }
    }
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(|home| PathBuf::from(home).join(".codex"))
}

/// Enlaza `auth.json` de la sesión del usuario sin leer ni copiar su contenido.
pub(crate) fn prepare_home(runtime_home: &Path, user_home: Option<&Path>) -> io::Result<()> {
    let Some(user_home) = user_home else {
        return Ok(());
    };
    let source = user_home.join("auth.json");
    let exists = fs::metadata(&source)
        .map(|meta| meta.is_file())
        .unwrap_or(false);
    if !exists {
        return Ok(());
    }
    symlink(&source, runtime_home.join("auth.json"))
}

/// Sustituye `CODEX_HOME` en la lista de entorno.
pub(crate) fn set_codex_home(env: &mut Vec<(OsString, OsString)>, codex_home: &Path) {
    set_env(env, "CODEX_HOME", codex_home.as_os_str());
}

/// Entorno de Codex: `TMPDIR` y `CODEX_HOME` temporales por llamada.
pub(crate) fn build_env(
    mut env: Vec<(OsString, OsString)>,
    tmp_dir: &Path,
    codex_home: &Path,
) -> Vec<(OsString, OsString)> {
    set_env(&mut env, "TMPDIR", tmp_dir.as_os_str());
    set_codex_home(&mut env, codex_home);
    env
}

fn error_message(object: &serde_json::Map<String, Value>, fallback: &str) -> String {
    object
        .get("message")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .or_else(|| {
            object
                .get("error")
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
        })
        .unwrap_or(fallback)
        .to_owned()
}

fn nonzero_error(code: Option<i32>, stderr: &str, truncated: bool) -> AgentError {
    let tail = tail_chars(stderr, 2000);
    let message = if tail.is_empty() {
        match code {
            Some(value) => format!("Codex terminó con código {value}"),
            None => "Codex terminó sin código de salida".to_owned(),
        }
    } else {
        tail
    };
    AgentError::Failed(with_truncated(message, truncated))
}

fn add_turn_usage(
    object: &serde_json::Map<String, Value>,
    input_tokens: &mut Option<u64>,
    output_tokens: &mut Option<u64>,
) {
    let Some(usage) = object.get("usage").and_then(Value::as_object) else {
        return;
    };
    if let Some(count) = usage.get("input_tokens").and_then(Value::as_u64) {
        *input_tokens = Some(input_tokens.unwrap_or(0).saturating_add(count));
    }
    if let Some(count) = usage.get("output_tokens").and_then(Value::as_u64) {
        *output_tokens = Some(output_tokens.unwrap_or(0).saturating_add(count));
    }
}

fn usage_from(input_tokens: Option<u64>, output_tokens: Option<u64>) -> Usage {
    Usage {
        cost_usd: None,
        input_tokens,
        output_tokens,
        model: None,
    }
}

/// Interpreta la salida JSONL de Codex.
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

/// Como `parse`, devolviendo también los tokens informados cuando la llamada falla.
pub(crate) fn parse_with_usage(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    truncated: bool,
    schema_requested: bool,
) -> Result<ParsedReply, (AgentError, Usage)> {
    let mut last_text: Option<String> = None;
    let mut turn_completed = false;
    let mut pending_error: Option<String> = None;
    let mut fatal_error: Option<String> = None;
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
            Some("item.completed") => {
                let Some(item) = object.get("item").and_then(Value::as_object) else {
                    continue;
                };
                if item.get("type").and_then(Value::as_str) == Some("agent_message") {
                    if let Some(text) = item.get("text").and_then(Value::as_str) {
                        last_text = Some(text.to_owned());
                    }
                }
            }
            Some("turn.completed") => {
                turn_completed = true;
                pending_error = None;
                add_turn_usage(object, &mut input_tokens, &mut output_tokens);
            }
            Some("turn.failed") if fatal_error.is_none() => {
                fatal_error = Some(error_message(object, "error de Codex"));
            }
            Some("error") => {
                pending_error = Some(error_message(object, "error de Codex"));
            }
            _ => {}
        }
    }

    let usage = usage_from(input_tokens, output_tokens);
    if let Some(message) = fatal_error {
        return Err((classify_failure(with_truncated(message, truncated)), usage));
    }
    if let Some(message) = pending_error {
        return Err((classify_failure(with_truncated(message, truncated)), usage));
    }
    if code != Some(0) {
        return Err((nonzero_error(code, stderr, truncated), usage));
    }
    if !turn_completed {
        return Err((
            AgentError::InvalidReply(with_truncated(
                "la salida de Codex no contiene turn.completed".to_owned(),
                truncated,
            )),
            usage,
        ));
    }

    let Some(text) = last_text.filter(|text| !text.trim().is_empty()) else {
        return Err((
            AgentError::Failed(with_truncated(
                "Codex no devolvió texto".to_owned(),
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
                        "la respuesta de Codex no contiene un objeto JSON legible".to_owned(),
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

/// Tokens acumulados de los eventos `turn.completed` de una salida interrumpida.
pub(crate) fn partial_usage(stdout: &str) -> Usage {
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
        if object.get("type").and_then(Value::as_str) == Some("turn.completed") {
            add_turn_usage(object, &mut input_tokens, &mut output_tokens);
        }
    }
    usage_from(input_tokens, output_tokens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CODEX_OK: &str = concat!(
        "{\"type\":\"thread.started\",\"thread_id\":\"t\"}\n",
        "{\"type\":\"turn.started\"}\n",
        "{\"type\":\"item.completed\",\"item\":{\"id\":\"i\",\"type\":\"agent_message\",\"text\":\"hola\"}}\n",
        "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":10,\"output_tokens\":4}}\n",
    );

    fn args_as_strings(args: Vec<OsString>) -> Vec<String> {
        args.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn expected_args(access: Access, model: &str, effort: Option<&str>, d: &str) -> Vec<String> {
        let mode = match access {
            Access::ReadOnly => "read",
            Access::EditFiles => "write",
        };
        let d_json = serde_json::to_string(d).unwrap();
        let fs = format!(
            r#"permissions.harness.filesystem={{":minimal"="read",":slash_tmp"="deny",":tmpdir"="write",{d_json}="read",":project_roots"={{"."="{mode}","**/.env"="deny","**/.env.*"="deny"}}}}"#
        );
        let mut args: Vec<String> = vec![
            "exec",
            "--json",
            "--ephemeral",
            "--ignore-user-config",
            "--ignore-rules",
            "--skip-git-repo-check",
            "--strict-config",
            "-m",
            model,
            "-c",
            "default_permissions=\"harness\"",
            "-c",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        args.push(fs);
        args.extend(
            [
                "-c",
                "permissions.harness.network.enabled=false",
                "-c",
                "approval_policy=\"never\"",
                "-c",
                "project_doc_max_bytes=0",
                "-c",
                "skills.include_instructions=false",
                "-c",
                "web_search=\"disabled\"",
            ]
            .into_iter()
            .map(str::to_owned),
        );
        if let Some(effort) = effort {
            args.extend([
                "-c".to_owned(),
                format!(r#"model_reasoning_effort="{effort}""#),
            ]);
        }
        args.extend(
            [
                "--disable",
                "apps",
                "--disable",
                "plugins",
                "--disable",
                "hooks",
                "--disable",
                "multi_agent",
                "--disable",
                "browser_use",
                "--disable",
                "computer_use",
                "--disable",
                "image_generation",
                "--disable",
                "goals",
                "-",
            ]
            .into_iter()
            .map(str::to_owned),
        );
        args
    }

    #[test]
    fn argumentos_exactos_solo_lectura_y_edicion() {
        let d = Path::new("/ruta/codex");
        assert_eq!(
            args_as_strings(build_args(Access::ReadOnly, "gpt-5.6", None, d)),
            expected_args(Access::ReadOnly, "gpt-5.6", None, "/ruta/codex")
        );
        assert_eq!(
            args_as_strings(build_args(Access::EditFiles, "auto", None, d)),
            expected_args(Access::EditFiles, "auto", None, "/ruta/codex")
        );
        assert_eq!(
            args_as_strings(build_args(Access::EditFiles, "auto", Some("high"), d)),
            expected_args(Access::EditFiles, "auto", Some("high"), "/ruta/codex")
        );
    }

    #[test]
    fn la_ruta_se_escribe_como_cadena_json() {
        let d = Path::new("/carpeta con \"comillas\"\\y ñ");
        let config = filesystem_config(Access::ReadOnly, d);
        let expected = format!(
            r#"{{":minimal"="read",":slash_tmp"="deny",":tmpdir"="write",{}="read",":project_roots"={{"."="read","**/.env"="deny","**/.env.*"="deny"}}}}"#,
            serde_json::to_string(&d.to_string_lossy()).unwrap()
        );
        assert_eq!(config, expected);
        assert!(config.contains(r#"\"comillas\""#));
        assert!(config.contains(r#""/carpeta con \"comillas\"\\y ñ""#));
    }

    #[test]
    fn ruta_d_sigue_el_ejecutable_o_la_carpeta_js() {
        assert_eq!(
            root_for_program(Path::new("/opt/homebrew/bin/codex")),
            PathBuf::from("/opt/homebrew/bin/codex")
        );
        assert_eq!(
            root_for_program(Path::new("/npm/node_modules/@openai/codex/bin/codex.js")),
            PathBuf::from("/npm/node_modules/@openai/codex")
        );
    }

    #[test]
    fn entorno_sustituye_tmpdir_y_codex_home() {
        let base = vec![
            (OsString::from("PATH"), OsString::from("/bin")),
            (OsString::from("TMPDIR"), OsString::from("/viejo")),
            (OsString::from("HOME"), OsString::from("/casa")),
        ];
        let env = build_env(base, Path::new("/tmp-propio"), Path::new("/codex-home"));
        let find = |key: &str| -> Vec<String> {
            env.iter()
                .filter(|(name, _)| name == key)
                .map(|(_, value)| value.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(find("TMPDIR"), ["/tmp-propio"]);
        assert_eq!(find("CODEX_HOME"), ["/codex-home"]);
        assert_eq!(find("PATH"), ["/bin"]);
        assert_eq!(find("HOME"), ["/casa"]);
    }

    #[test]
    fn enlace_de_autenticacion_solo_si_existe() {
        let temp = tempfile::tempdir().unwrap();
        let user = temp.path().join("usuario");
        let runtime = temp.path().join("runtime");
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(&runtime).unwrap();
        prepare_home(&runtime, Some(&user)).unwrap();
        assert!(fs::symlink_metadata(runtime.join("auth.json")).is_err());

        let auth = user.join("auth.json");
        fs::write(&auth, "secreto-que-no-debe-leerse\n").unwrap();
        prepare_home(&runtime, Some(&user)).unwrap();
        let link = runtime.join("auth.json");
        let meta = fs::symlink_metadata(&link).unwrap();
        assert!(meta.file_type().is_symlink());
        assert_eq!(fs::read_link(&link).unwrap(), auth);
        assert_eq!(
            fs::read_to_string(&link).unwrap(),
            "secreto-que-no-debe-leerse\n"
        );
    }

    #[test]
    fn muestra_real_correcta() {
        let reply = parse(Some(0), CODEX_OK, "", false, false).unwrap();
        assert_eq!(reply.text, "hola");
        assert_eq!(reply.json, None);
        assert_eq!(
            reply.usage,
            Usage {
                cost_usd: None,
                input_tokens: Some(10),
                output_tokens: Some(4),
                model: None,
            }
        );
    }

    #[test]
    fn toma_el_ultimo_agent_message_e_ignora_lineas_no_json() {
        let salida = format!(
            "aviso\n{}\n{}\n{{\"type\":\"item.completed\",\"item\":{{\"type\":\"agent_message\",\"text\":\"final\"}}}}\n{{\"type\":\"turn.completed\"}}\n",
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"primero"}}"#,
            r#"{"type":"item.completed","item":{"type":"error","message":"aviso de item"}}"#,
        );
        let reply = parse(Some(0), &salida, "", false, false).unwrap();
        assert_eq!(reply.text, "final");
        assert_eq!(reply.usage.input_tokens, None);
        assert_eq!(reply.usage.output_tokens, None);
    }

    #[test]
    fn turn_failed_y_error_modelo_no_disponible_son_model_unavailable() {
        let mensajes = [
            (
                r#"{"type":"turn.failed","error":{"message":"Model gpt-x does not exist"}}"#,
                "Model gpt-x does not exist",
            ),
            (
                r#"{"type":"error","message":"This model is not available"}"#,
                "This model is not available",
            ),
            (
                r#"{"type":"turn.failed","message":"Model NOT FOUND"}"#,
                "Model NOT FOUND",
            ),
            (
                r#"{"type":"error","error":{"message":"MODEL not supported"}}"#,
                "MODEL not supported",
            ),
        ];
        for (line, expected) in mensajes {
            assert_eq!(
                parse(Some(0), line, "", false, false).unwrap_err(),
                AgentError::ModelUnavailable(expected.to_owned()),
                "{line}"
            );
        }
    }

    #[test]
    fn turn_failed_y_error_sin_model_son_failed() {
        let casos = [
            (
                r#"{"type":"turn.failed","message":"se rompió"}"#,
                "se rompió",
            ),
            (
                r#"{"type":"error","error":{"message":"fallo de red"}}"#,
                "fallo de red",
            ),
        ];
        for (line, expected) in casos {
            assert_eq!(
                parse(Some(0), line, "", false, false).unwrap_err(),
                AgentError::Failed(expected.to_owned())
            );
        }
    }

    #[test]
    fn error_seguido_de_turn_completed_no_hace_fallar() {
        let salida = format!(
            "{}\n{}\n{}",
            r#"{"type":"error","message":"aviso recuperado"}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"bien"}}"#,
            r#"{"type":"turn.completed","usage":{"input_tokens":1,"output_tokens":2}}"#
        );
        let reply = parse(Some(0), &salida, "", false, false).unwrap();
        assert_eq!(reply.text, "bien");
        assert_eq!(reply.usage.input_tokens, Some(1));
    }

    #[test]
    fn suma_tokens_de_varios_turnos() {
        let salida = concat!(
            "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":10,\"output_tokens\":4}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"hola\"}}\n",
            "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":5,\"output_tokens\":6}}\n",
        );
        let reply = parse(Some(0), salida, "", false, false).unwrap();
        assert_eq!(
            reply.usage,
            Usage {
                cost_usd: None,
                input_tokens: Some(15),
                output_tokens: Some(10),
                model: None,
            }
        );
    }

    #[test]
    fn error_tras_turn_completed_si_falla() {
        let salida = format!(
            "{}\n{}\n{}",
            r#"{"type":"turn.completed"}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"bien"}}"#,
            r#"{"type":"error","message":"fallo posterior"}"#
        );
        assert_eq!(
            parse(Some(0), &salida, "", false, false).unwrap_err(),
            AgentError::Failed("fallo posterior".to_owned())
        );
    }

    #[test]
    fn fallo_conserva_los_tokens_de_los_turnos_completados() {
        let salida = concat!(
            "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":10,\"output_tokens\":4}}\n",
            "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":2,\"output_tokens\":3}}\n",
            "{\"type\":\"error\",\"message\":\"fallo posterior\"}\n",
        );
        let (err, usage) = parse_with_usage(Some(0), salida, "", false, false).unwrap_err();
        assert_eq!(err, AgentError::Failed("fallo posterior".to_owned()));
        assert_eq!(usage.input_tokens, Some(12));
        assert_eq!(usage.output_tokens, Some(7));
        assert_eq!(partial_usage(salida), usage);

        let salida = concat!(
            "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":10,\"output_tokens\":4}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"no json\"}}\n",
        );
        let (err, usage) = parse_with_usage(Some(0), salida, "", false, true).unwrap_err();
        assert!(matches!(err, AgentError::InvalidReply(_)));
        assert_eq!(usage.input_tokens, Some(10));
        assert_eq!(usage.output_tokens, Some(4));

        let (err, usage) = parse_with_usage(Some(2), CODEX_OK, "fallo", false, false).unwrap_err();
        assert!(matches!(err, AgentError::Failed(_)));
        assert_eq!(usage.input_tokens, Some(10));
        assert_eq!(usage.output_tokens, Some(4));
    }

    #[test]
    fn fallo_sin_uso_deja_los_tokens_desconocidos() {
        let (_, usage) = parse_with_usage(
            Some(0),
            r#"{"type":"turn.failed","message":"se rompió"}"#,
            "",
            false,
            false,
        )
        .unwrap_err();
        assert_eq!(usage, Usage::unknown());
        assert_eq!(partial_usage("no es json"), Usage::unknown());
    }

    #[test]
    fn codigo_distinto_de_cero_es_failed_con_stderr() {
        let err = parse(Some(2), CODEX_OK, "fallo en stderr", false, false).unwrap_err();
        assert_eq!(err, AgentError::Failed("fallo en stderr".to_owned()));
        let err = parse(Some(1), "", "", false, false).unwrap_err();
        assert_eq!(
            err,
            AgentError::Failed("Codex terminó con código 1".to_owned())
        );
    }

    #[test]
    fn falta_turn_completed_es_invalid_reply_aunque_haya_texto() {
        let salida = r#"{"type":"item.completed","item":{"type":"agent_message","text":"hola"}}"#;
        assert!(matches!(
            parse(Some(0), salida, "", false, false),
            Err(AgentError::InvalidReply(_))
        ));
    }

    #[test]
    fn sin_texto_o_en_blanco_es_failed() {
        for stdout in [
            r#"{"type":"turn.completed"}"#,
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"   \"}}\n{\"type\":\"turn.completed\"}",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"\"}}\n{\"type\":\"turn.completed\"}",
        ] {
            assert!(matches!(
                parse(Some(0), stdout, "", false, false),
                Err(AgentError::Failed(_))
            ));
        }
    }

    #[test]
    fn esquema_extrae_json_o_es_invalid_reply() {
        let salida = "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"Aquí: {\\\"a\\\":1}\"}}\n{\"type\":\"turn.completed\"}";
        let reply = parse(Some(0), salida, "", false, true).unwrap();
        assert_eq!(reply.json, Some(json!({"a": 1})));
        let sin_json = "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"no\"}}\n{\"type\":\"turn.completed\"}";
        assert!(matches!(
            parse(Some(0), sin_json, "", false, true),
            Err(AgentError::InvalidReply(_))
        ));
    }

    #[test]
    fn recortado_se_refleja_en_los_mensajes() {
        let err = parse(Some(1), "", "error", true, false).unwrap_err();
        assert!(err.to_string().contains("recortada"));
        let err = parse(Some(0), "", "", true, false).unwrap_err();
        assert!(err.to_string().contains("recortada"));
        let err = parse(
            Some(0),
            r#"{"type":"turn.failed","message":"modelo no encontrado"}"#,
            "",
            true,
            false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("recortada"));
        let salida = concat!(
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"no json\"}}\n",
            "{\"type\":\"turn.completed\"}\n"
        );
        let err = parse(Some(0), salida, "", true, true).unwrap_err();
        assert!(err.to_string().contains("recortada"));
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
}
