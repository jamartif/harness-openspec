mod claude;
pub(crate) mod codex;
pub(crate) mod copilot;
pub(crate) mod opencode;
pub(crate) mod schema;

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use tokio_util::sync::CancellationToken;

use crate::locate::{locate, SearchDirs};
use harness_runner::{Ending, ProcessSpec};

/// Límite de salida por flujo para cada llamada a un agente.
const MAX_OUTPUT_BYTES: usize = 32 * 1024 * 1024;

/// CLI que ejecuta al agente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExecCli {
    Claude,
    Codex,
    Copilot,
    OpenCode,
}

impl ExecCli {
    const fn name(self) -> &'static str {
        match self {
            ExecCli::Claude => "claude",
            ExecCli::Codex => "codex",
            ExecCli::Copilot => "copilot",
            ExecCli::OpenCode => "opencode",
        }
    }

    pub(crate) const fn program(self) -> &'static str {
        match self {
            ExecCli::Claude => "claude",
            ExecCli::Codex => "codex",
            ExecCli::Copilot => "copilot",
            ExecCli::OpenCode => "opencode",
        }
    }
}

impl fmt::Display for ExecCli {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Comprueba que el nivel de esfuerzo tiene la forma admitida.
pub fn valid_effort(effort: &str) -> bool {
    let mut chars = effort.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first == '-' || effort.chars().count() > 32 {
        return false;
    }
    effort
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
}

/// Elección de CLI, modelo y esfuerzo opcional.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    pub cli: ExecCli,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

impl fmt::Display for ModelChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.cli, self.model)?;
        if let Some(effort) = &self.effort {
            write!(f, "#{effort}")?;
        }
        Ok(())
    }
}

impl FromStr for ModelChoice {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let Some((cli, rest)) = text.split_once(':') else {
            return Err("formato esperado cli:modelo".to_owned());
        };
        let cli = match cli {
            "claude" => ExecCli::Claude,
            "codex" => ExecCli::Codex,
            "copilot" => ExecCli::Copilot,
            "opencode" => ExecCli::OpenCode,
            otra => return Err(format!("CLI desconocida: {otra}")),
        };
        let (model, effort) = match rest.rsplit_once('#') {
            Some((model, effort)) => {
                if !valid_effort(effort) {
                    return Err("el esfuerzo elegido no es válido".to_owned());
                }
                (model, Some(effort.to_owned()))
            }
            None => (rest, None),
        };
        if model.is_empty() {
            return Err("el modelo no puede estar vacío".to_owned());
        }
        Ok(Self {
            cli,
            model: model.to_owned(),
            effort,
        })
    }
}

/// Permisos de acceso del agente sobre la carpeta de trabajo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    EditFiles,
}

/// Petición completa a un agente.
#[derive(Debug, Clone)]
pub struct AgentRequest {
    pub choice: ModelChoice,
    pub access: Access,
    pub cwd: PathBuf,
    pub prompt: String,
    pub schema: Option<Value>,
    pub timeout: Duration,
    pub proc_dir: Option<PathBuf>,
}

/// Uso que informa la CLI; los datos ausentes quedan como desconocidos.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub cost_usd: Option<f64>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    #[serde(default)]
    pub model: Option<String>,
}

impl Usage {
    pub const fn unknown() -> Self {
        Self {
            cost_usd: None,
            input_tokens: None,
            output_tokens: None,
            model: None,
        }
    }
}

/// Error de una llamada con el uso que la CLI llegara a informar.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentCallError {
    pub error: AgentError,
    pub usage: Usage,
    pub duration_ms: Option<u64>,
}

/// Respuesta interpretada de un agente.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentReply {
    pub text: String,
    pub json: Option<Value>,
    pub usage: Usage,
    pub duration_ms: u64,
}

/// Errores de una llamada a un agente.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AgentError {
    #[error("la CLI del agente no está instalada")]
    NotInstalled,
    #[error("modelo no disponible: {0}")]
    ModelUnavailable(String),
    #[error("la llamada al agente agotó el tiempo límite")]
    Timeout,
    #[error("la llamada al agente se canceló")]
    Cancelled,
    #[error("{0}")]
    Failed(String),
    #[error("respuesta inválida: {0}")]
    InvalidReply(String),
}

/// Ejecutor de agentes.
pub trait AgentRunner: Send + Sync {
    fn run<'a>(
        &'a self,
        req: AgentRequest,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<AgentReply, AgentError>>;

    fn run_with_usage<'a>(
        &'a self,
        req: AgentRequest,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<AgentReply, AgentCallError>> {
        Box::pin(async move {
            self.run(req, cancel).await.map_err(|error| AgentCallError {
                error,
                usage: Usage::unknown(),
                duration_ms: None,
            })
        })
    }
}

/// Ejecutor que localiza las CLI en las carpetas indicadas.
#[derive(Debug, Clone)]
pub struct CliAgentRunner {
    dirs: SearchDirs,
}

impl CliAgentRunner {
    pub fn new(dirs: SearchDirs) -> Self {
        Self { dirs }
    }

    pub fn from_system() -> Self {
        Self {
            dirs: SearchDirs::from_system(),
        }
    }

    async fn execute(
        &self,
        req: AgentRequest,
        cancel: &CancellationToken,
    ) -> Result<AgentReply, AgentCallError> {
        if req.choice.model.starts_with('-') {
            return Err(bare_error(AgentError::Failed(
                "el modelo no puede empezar por «-»".to_owned(),
            )));
        }
        if req
            .choice
            .effort
            .as_deref()
            .is_some_and(|effort| !valid_effort(effort))
        {
            return Err(bare_error(AgentError::Failed(
                "el esfuerzo elegido no es válido".to_owned(),
            )));
        }

        let cli = req.choice.cli;
        let path = locate(cli.program(), &self.dirs)
            .ok_or_else(|| bare_error(AgentError::NotInstalled))?;
        let search_path = join_search_path(&self.dirs).map_err(bare_error)?;
        let base_env = harness_runner::filtered_env(&search_path);
        let schema_requested = req.schema.is_some();

        let mut temp_guards: Vec<tempfile::TempDir> = Vec::new();
        let mut copilot_usage_file: Option<PathBuf> = None;
        let (program, args, env, stdin) = match cli {
            ExecCli::Claude => {
                let args = claude::build_args(
                    req.access,
                    &req.choice.model,
                    req.choice.effort.as_deref(),
                    req.schema.as_ref(),
                );
                let env = claude::build_env(&search_path);
                (path, args, env, req.prompt.clone().into_bytes())
            }
            ExecCli::Codex => {
                let program = std::fs::canonicalize(&path).map_err(|err| {
                    bare_error(AgentError::Failed(format!(
                        "no se pudo resolver la ruta de Codex: {err}"
                    )))
                })?;
                let d = codex::root_for_program(&program);
                let tmp_dir = tempfile::TempDir::new().map_err(|err| {
                    bare_error(AgentError::Failed(format!(
                        "no se pudo crear la carpeta temporal de Codex: {err}"
                    )))
                })?;
                let codex_home = tempfile::TempDir::new().map_err(|err| {
                    bare_error(AgentError::Failed(format!(
                        "no se pudo crear la carpeta de sesión temporal de Codex: {err}"
                    )))
                })?;
                let user_home = codex::user_codex_home();
                codex::prepare_home(codex_home.path(), user_home.as_deref()).map_err(|err| {
                    bare_error(AgentError::Failed(format!(
                        "no se pudo enlazar la sesión de Codex: {err}"
                    )))
                })?;
                let env = codex::build_env(base_env, tmp_dir.path(), codex_home.path());
                let args = codex::build_args(
                    req.access,
                    &req.choice.model,
                    req.choice.effort.as_deref(),
                    &d,
                );
                let prompt = schema::build_prompt(&req.prompt, req.schema.as_ref());
                temp_guards.push(tmp_dir);
                temp_guards.push(codex_home);
                (program, args, env, prompt.into_bytes())
            }
            ExecCli::Copilot => {
                let copilot_home = tempfile::TempDir::new().map_err(|err| {
                    bare_error(AgentError::Failed(format!(
                        "no se pudo crear la carpeta temporal de Copilot: {err}"
                    )))
                })?;
                let user_home = copilot::user_copilot_home();
                copilot::prepare_home(copilot_home.path(), user_home.as_deref()).map_err(
                    |err| {
                        bare_error(AgentError::Failed(format!(
                            "no se pudo preparar la sesión de Copilot: {err}"
                        )))
                    },
                )?;
                let usage_dir = tempfile::TempDir::new().map_err(|err| {
                    bare_error(AgentError::Failed(format!(
                        "no se pudo crear la carpeta temporal de uso de Copilot: {err}"
                    )))
                })?;
                let usage_file = usage_dir.path().join("usage.json");
                let env = copilot::build_env(base_env, copilot_home.path());
                let args = copilot::build_args(
                    req.access,
                    &req.choice.model,
                    req.choice.effort.as_deref(),
                    &usage_file,
                );
                let prompt = schema::build_prompt(&req.prompt, req.schema.as_ref());
                temp_guards.push(copilot_home);
                temp_guards.push(usage_dir);
                copilot_usage_file = Some(usage_file);
                (path, args, env, prompt.into_bytes())
            }
            ExecCli::OpenCode => {
                let config_dir = tempfile::TempDir::new().map_err(|err| {
                    bare_error(AgentError::Failed(format!(
                        "no se pudo crear la carpeta temporal de configuración: {err}"
                    )))
                })?;
                let env = opencode::build_env(base_env, config_dir.path(), req.access);
                let args = opencode::build_args(&req.choice.model, req.choice.effort.as_deref());
                let prompt = schema::build_prompt(&req.prompt, req.schema.as_ref());
                temp_guards.push(config_dir);
                (path, args, env, prompt.into_bytes())
            }
        };

        let spec = ProcessSpec {
            program,
            args,
            cwd: req.cwd,
            env,
            stdin: Some(stdin),
            timeout: req.timeout,
            max_output_bytes: MAX_OUTPUT_BYTES,
            proc_dir: req.proc_dir,
        };
        let output = harness_runner::run(spec, cancel).await.map_err(|err| {
            bare_error(AgentError::Failed(format!(
                "no se pudo ejecutar la CLI: {err}"
            )))
        })?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let duration_ms = u64::try_from(output.duration.as_millis()).unwrap_or(u64::MAX);
        let copilot_tokens = copilot_usage_file
            .as_deref()
            .map(copilot::read_usage_tokens)
            .unwrap_or((None, None));
        let reply = match output.ending {
            Ending::TimedOut => {
                let usage = match cli {
                    ExecCli::Claude => claude::partial_usage(&stdout),
                    ExecCli::Codex => codex::partial_usage(&stdout),
                    ExecCli::Copilot => {
                        copilot::partial_usage(&stdout, &req.choice.model, copilot_tokens)
                    }
                    ExecCli::OpenCode => opencode::partial_usage(&stdout),
                };
                Err(AgentCallError {
                    error: AgentError::Timeout,
                    usage,
                    duration_ms: Some(duration_ms),
                })
            }
            Ending::Cancelled => {
                let usage = match cli {
                    ExecCli::Claude => claude::partial_usage(&stdout),
                    ExecCli::Codex => codex::partial_usage(&stdout),
                    ExecCli::Copilot => {
                        copilot::partial_usage(&stdout, &req.choice.model, copilot_tokens)
                    }
                    ExecCli::OpenCode => opencode::partial_usage(&stdout),
                };
                Err(AgentCallError {
                    error: AgentError::Cancelled,
                    usage,
                    duration_ms: Some(duration_ms),
                })
            }
            Ending::Stopped => {
                let usage = match cli {
                    ExecCli::Claude => claude::partial_usage(&stdout),
                    ExecCli::Codex => codex::partial_usage(&stdout),
                    ExecCli::Copilot => {
                        copilot::partial_usage(&stdout, &req.choice.model, copilot_tokens)
                    }
                    ExecCli::OpenCode => opencode::partial_usage(&stdout),
                };
                Err(AgentCallError {
                    error: AgentError::Failed("la CLI se detuvo inesperadamente".to_owned()),
                    usage,
                    duration_ms: Some(duration_ms),
                })
            }
            Ending::Exited(code) => {
                let parsed = match cli {
                    ExecCli::Claude => claude::parse_with_usage(
                        code,
                        &stdout,
                        &stderr,
                        output.truncated,
                        schema_requested,
                    ),
                    ExecCli::Codex => codex::parse_with_usage(
                        code,
                        &stdout,
                        &stderr,
                        output.truncated,
                        schema_requested,
                    ),
                    ExecCli::Copilot => copilot::parse_with_usage(
                        code,
                        &stdout,
                        &stderr,
                        output.truncated,
                        schema_requested,
                        &req.choice.model,
                        copilot_tokens,
                    ),
                    ExecCli::OpenCode => opencode::parse_with_usage(
                        code,
                        &stdout,
                        &stderr,
                        output.truncated,
                        schema_requested,
                    ),
                };
                match parsed {
                    Ok(parsed) => Ok(AgentReply {
                        text: parsed.text,
                        json: parsed.json,
                        usage: parsed.usage,
                        duration_ms,
                    }),
                    Err((error, usage)) => Err(AgentCallError {
                        error,
                        usage,
                        duration_ms: Some(duration_ms),
                    }),
                }
            }
        };
        drop(temp_guards);
        reply
    }
}

fn bare_error(error: AgentError) -> AgentCallError {
    AgentCallError {
        error,
        usage: Usage::unknown(),
        duration_ms: None,
    }
}

impl AgentRunner for CliAgentRunner {
    fn run<'a>(
        &'a self,
        req: AgentRequest,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<AgentReply, AgentError>> {
        Box::pin(async move {
            self.run_with_usage(req, cancel)
                .await
                .map_err(|err| err.error)
        })
    }

    fn run_with_usage<'a>(
        &'a self,
        req: AgentRequest,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<AgentReply, AgentCallError>> {
        Box::pin(async move { self.execute(req, cancel).await })
    }
}

pub(crate) fn join_search_path(dirs: &SearchDirs) -> Result<OsString, AgentError> {
    std::env::join_paths(dirs.as_slice().iter().map(|dir| dir.as_os_str()))
        .map_err(|_| AgentError::Failed("no se pudo construir el PATH de búsqueda".to_owned()))
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParsedReply {
    pub text: String,
    pub json: Option<Value>,
    pub usage: Usage,
}

/// Últimos `max` caracteres de un texto.
pub(crate) fn tail_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_owned();
    }
    text.chars().skip(count - max).collect()
}

/// Clasifica un mensaje de error de Codex o Copilot como modelo no disponible o fallo.
pub(crate) fn classify_failure(message: String) -> AgentError {
    let lower = message.to_lowercase();
    let mentions_model = lower.contains("model");
    let unavailable = [
        "not supported",
        "does not exist",
        "not found",
        "not available",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase));
    if mentions_model && unavailable {
        AgentError::ModelUnavailable(message)
    } else {
        AgentError::Failed(message)
    }
}

/// Añade al mensaje el aviso de salida recortada cuando corresponde.
pub(crate) fn with_truncated(mut message: String, truncated: bool) -> String {
    if truncated {
        if message.is_empty() {
            message.push_str("la salida quedó recortada y no se pudo interpretar");
        } else {
            message.push_str(" (la salida quedó recortada)");
        }
    }
    message
}

/// Sustituye o añade una variable en la lista de entorno.
pub(crate) fn set_env(env: &mut Vec<(OsString, OsString)>, key: &str, value: &OsStr) {
    env.retain(|(existing, _)| existing.as_os_str() != OsStr::new(key));
    env.push((OsString::from(key), value.to_os_string()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exec_cli_se_serializa_en_minusculas() {
        assert_eq!(
            serde_json::to_value(ExecCli::Claude).unwrap(),
            json!("claude")
        );
        assert_eq!(
            serde_json::to_value(ExecCli::Codex).unwrap(),
            json!("codex")
        );
        assert_eq!(
            serde_json::to_value(ExecCli::Copilot).unwrap(),
            json!("copilot")
        );
        assert_eq!(
            serde_json::to_value(ExecCli::OpenCode).unwrap(),
            json!("opencode")
        );
        for cli in [
            ExecCli::Claude,
            ExecCli::Codex,
            ExecCli::Copilot,
            ExecCli::OpenCode,
        ] {
            let value = serde_json::to_value(cli).unwrap();
            assert_eq!(serde_json::from_value::<ExecCli>(value).unwrap(), cli);
        }
        assert!(serde_json::from_value::<ExecCli>(json!("gemini")).is_err());
    }

    #[test]
    fn model_choice_y_usage_usan_camel_case() {
        let choice = ModelChoice {
            cli: ExecCli::OpenCode,
            model: "opencode-go/deepseek-v4.1-flash".to_owned(),
            effort: None,
        };
        assert_eq!(
            serde_json::to_value(&choice).unwrap(),
            json!({"cli": "opencode", "model": "opencode-go/deepseek-v4.1-flash"})
        );
        let roundtrip: ModelChoice = serde_json::from_value(json!({
            "cli": "claude",
            "model": "claude-opus-5-6"
        }))
        .unwrap();
        assert_eq!(
            roundtrip,
            ModelChoice {
                cli: ExecCli::Claude,
                model: "claude-opus-5-6".to_owned(),
                effort: None,
            }
        );

        let usage = Usage {
            cost_usd: Some(0.005),
            input_tokens: Some(45277),
            output_tokens: Some(4026),
            model: Some("gpt-6-luna".to_owned()),
        };
        assert_eq!(
            serde_json::to_value(&usage).unwrap(),
            json!({
                "costUsd": 0.005,
                "inputTokens": 45277,
                "outputTokens": 4026,
                "model": "gpt-6-luna"
            })
        );
        let without_model = Usage {
            cost_usd: Some(0.005),
            input_tokens: Some(45277),
            output_tokens: Some(4026),
            model: None,
        };
        assert_eq!(
            serde_json::to_value(&without_model).unwrap(),
            json!({
                "costUsd": 0.005,
                "inputTokens": 45277,
                "outputTokens": 4026,
                "model": null
            })
        );
        let unknown: Usage = serde_json::from_value(
            json!({"costUsd": null, "inputTokens": null, "outputTokens": null}),
        )
        .unwrap();
        assert_eq!(
            unknown,
            Usage {
                cost_usd: None,
                input_tokens: None,
                output_tokens: None,
                model: None,
            }
        );
    }

    #[test]
    fn model_choice_display_y_from_str_con_barras_y_dos_puntos() {
        let choice = ModelChoice {
            cli: ExecCli::Claude,
            model: "claude-haiku-5-5".to_owned(),
            effort: None,
        };
        assert_eq!(choice.to_string(), "claude:claude-haiku-5-5");
        assert_eq!(
            "claude:claude-haiku-5-5".parse::<ModelChoice>().unwrap(),
            choice
        );

        let opencode = ModelChoice {
            cli: ExecCli::OpenCode,
            model: "opencode-go/deepseek-v4.1-flash".to_owned(),
            effort: None,
        };
        assert_eq!(
            opencode.to_string(),
            "opencode:opencode-go/deepseek-v4.1-flash"
        );
        assert_eq!(
            "opencode:opencode-go/deepseek-v4.1-flash"
                .parse::<ModelChoice>()
                .unwrap(),
            opencode
        );

        let con_dos_puntos = ModelChoice {
            cli: ExecCli::OpenCode,
            model: "proveedor:modelo/con:barra".to_owned(),
            effort: None,
        };
        let text = con_dos_puntos.to_string();
        assert_eq!(text, "opencode:proveedor:modelo/con:barra");
        assert_eq!(text.parse::<ModelChoice>().unwrap(), con_dos_puntos);
    }

    #[test]
    fn model_choice_from_str_rechaza_cli_desconocida_y_modelo_vacio() {
        assert_eq!(
            "codex:gpt-5".parse::<ModelChoice>().unwrap(),
            ModelChoice {
                cli: ExecCli::Codex,
                model: "gpt-5".to_owned(),
                effort: None,
            }
        );
        assert_eq!(
            "copilot:auto".parse::<ModelChoice>().unwrap(),
            ModelChoice {
                cli: ExecCli::Copilot,
                model: "auto".to_owned(),
                effort: None,
            }
        );
        assert!("gemini:gpt-5".parse::<ModelChoice>().is_err());
        assert!("claude:".parse::<ModelChoice>().is_err());
        assert!("opencode:".parse::<ModelChoice>().is_err());
        assert!("sin-separador".parse::<ModelChoice>().is_err());
        assert!(":modelo".parse::<ModelChoice>().is_err());
    }

    #[test]
    fn valid_effort_admite_solo_la_forma_indicada() {
        for valid in ["none", "high", "x_high-1", &"a".repeat(32)] {
            assert!(valid_effort(valid), "{valid}");
        }
        for invalid in [
            "",
            "-alto",
            "Alto",
            "con espacio",
            "ñ",
            &"a".repeat(33),
            "a/b",
        ] {
            assert!(!valid_effort(invalid), "{invalid}");
        }
    }

    #[test]
    fn eleccion_con_esfuerzo_se_muestra_parsea_y_serializa() {
        let choice = ModelChoice {
            cli: ExecCli::Claude,
            model: "claude-opus-5-6".to_owned(),
            effort: Some("high".to_owned()),
        };
        assert_eq!(choice.to_string(), "claude:claude-opus-5-6#high");
        assert_eq!(
            "claude:claude-opus-5-6#high"
                .parse::<ModelChoice>()
                .unwrap(),
            choice
        );
        assert_eq!(
            serde_json::to_value(&choice).unwrap(),
            json!({
                "cli": "claude",
                "model": "claude-opus-5-6",
                "effort": "high"
            })
        );
        let sin: ModelChoice = serde_json::from_value(json!({
            "cli": "claude",
            "model": "claude-opus-5-6"
        }))
        .unwrap();
        assert_eq!(sin.effort, None);
        assert_eq!(
            serde_json::to_value(&sin).unwrap(),
            json!({"cli": "claude", "model": "claude-opus-5-6"})
        );

        let con_almohadilla = ModelChoice {
            cli: ExecCli::OpenCode,
            model: "proveedor/modelo#viejo".to_owned(),
            effort: Some("high".to_owned()),
        };
        assert_eq!(
            con_almohadilla.to_string(),
            "opencode:proveedor/modelo#viejo#high"
        );
        assert_eq!(
            con_almohadilla.to_string().parse::<ModelChoice>().unwrap(),
            con_almohadilla
        );
        for invalid in [
            "claude:modelo#-malo",
            "claude:modelo#ALTO",
            "claude:modelo#",
            "claude:modelo#con espacio",
        ] {
            assert!(invalid.parse::<ModelChoice>().is_err(), "{invalid}");
        }
    }

    #[test]
    fn tail_chars_conserva_el_final_por_caracteres() {
        assert_eq!(tail_chars("abc", 5), "abc");
        assert_eq!(tail_chars("abc", 2), "bc");
        assert_eq!(tail_chars("añéñ", 2), "éñ");
        assert_eq!(tail_chars("", 2), "");
    }

    #[test]
    fn set_env_sustituye_sin_duplicar() {
        let mut env = vec![
            (OsString::from("PATH"), OsString::from("/bin")),
            (OsString::from("XDG_CONFIG_HOME"), OsString::from("/viejo")),
        ];
        set_env(&mut env, "XDG_CONFIG_HOME", OsStr::new("/nuevo"));
        let values: Vec<&OsString> = env
            .iter()
            .filter(|(key, _)| key == "XDG_CONFIG_HOME")
            .map(|(_, value)| value)
            .collect();
        assert_eq!(values, [&OsString::from("/nuevo")]);
        assert_eq!(env.len(), 2);
    }
}
