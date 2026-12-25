use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::exec::{self, Access, ExecCli};
use crate::locate::{locate, SearchDirs};
use harness_runner::{Ending, ProcessSpec};

/// Límite de salida para la consulta de modelos.
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

const CLAUDE_ARGS: &[&str] = &[
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--setting-sources",
    "",
    "--strict-mcp-config",
    "--disable-slash-commands",
    "--no-session-persistence",
];

const CLAUDE_INPUT: &str =
    "{\"type\":\"control_request\",\"request_id\":\"models\",\"request\":{\"subtype\":\"initialize\"}}\n";

const OPENCODE_ARGS: &[&str] = &["models", "--standalone"];
const OPENCODE_SERVE_ARGS: &[&str] = &["serve", "--hostname", "127.0.0.1", "--port", "0"];
const OPENCODE_LEVELS_LIMIT: Duration = Duration::from_secs(10);
const OPENCODE_API_RETRY: Duration = Duration::from_millis(300);
/// Tiempo sin modelos nuevos tras el que no se espera a los que faltan.
const OPENCODE_CATALOG_QUIET: Duration = Duration::from_secs(2);

/// Modelo ofrecido por una CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    pub id: String,
    pub name: String,
    /// `None` si no se sabe; `Some([])` si no admite niveles.
    pub efforts: Option<Vec<String>>,
    pub default_effort: Option<String>,
}

/// Resultado de consultar los modelos de una CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliModels {
    pub cli: ExecCli,
    pub models: Vec<ModelOption>,
    pub problem: Option<ModelsProblem>,
}

/// Motivo por el que no se pudieron obtener los modelos de una CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelsProblem {
    NotInstalled,
    Timeout,
    Failed,
}

/// Consulta los modelos de las cuatro CLI a la vez, en el orden del contrato.
pub async fn list_models(dirs: &SearchDirs, timeout: Duration) -> Vec<CliModels> {
    let (claude, codex, copilot, opencode) = tokio::join!(
        query_cli(ExecCli::Claude, dirs, timeout),
        query_cli(ExecCli::Codex, dirs, timeout),
        query_cli(ExecCli::Copilot, dirs, timeout),
        query_cli(ExecCli::OpenCode, dirs, timeout)
    );
    vec![claude, codex, copilot, opencode]
}

async fn query_cli(cli: ExecCli, dirs: &SearchDirs, timeout: Duration) -> CliModels {
    match query_models(cli, dirs, timeout).await {
        Ok(models) => CliModels {
            cli,
            models,
            problem: None,
        },
        Err(problem) => CliModels {
            cli,
            models: Vec::new(),
            problem: Some(problem),
        },
    }
}

async fn query_models(
    cli: ExecCli,
    dirs: &SearchDirs,
    timeout: Duration,
) -> Result<Vec<ModelOption>, ModelsProblem> {
    let program = locate(cli.program(), dirs).ok_or(ModelsProblem::NotInstalled)?;
    let search_path = exec::join_search_path(dirs).map_err(|_| ModelsProblem::Failed)?;
    let work_dir = tempfile::TempDir::new().map_err(|_| ModelsProblem::Failed)?;

    if cli == ExecCli::OpenCode {
        let config_dir = tempfile::TempDir::new().map_err(|_| ModelsProblem::Failed)?;
        let env = exec::opencode::build_env(
            harness_runner::filtered_env(&search_path),
            config_dir.path(),
            Access::ReadOnly,
        );
        let result = query_opencode(&program, env, work_dir.path(), timeout).await;
        drop(config_dir);
        drop(work_dir);
        return result;
    }

    let mut temp_guards = Vec::new();
    let (program, args, env, stdin) = match cli {
        ExecCli::Claude => (
            program,
            os_args(CLAUDE_ARGS),
            harness_runner::filtered_env(&search_path),
            Some(CLAUDE_INPUT.as_bytes().to_vec()),
        ),
        ExecCli::Codex => {
            let program = std::fs::canonicalize(&program).map_err(|_| ModelsProblem::Failed)?;
            let codex_home = tempfile::TempDir::new().map_err(|_| ModelsProblem::Failed)?;
            let user_home = exec::codex::user_codex_home();
            exec::codex::prepare_home(codex_home.path(), user_home.as_deref())
                .map_err(|_| ModelsProblem::Failed)?;
            let mut env = harness_runner::filtered_env(&search_path);
            exec::codex::set_codex_home(&mut env, codex_home.path());
            temp_guards.push(codex_home);
            (program, os_args(&["debug", "models"]), env, None)
        }
        ExecCli::Copilot => {
            let copilot_home = tempfile::TempDir::new().map_err(|_| ModelsProblem::Failed)?;
            let user_home = exec::copilot::user_copilot_home();
            exec::copilot::prepare_home(copilot_home.path(), user_home.as_deref())
                .map_err(|_| ModelsProblem::Failed)?;
            let env = exec::copilot::build_env(
                harness_runner::filtered_env(&search_path),
                copilot_home.path(),
            );
            let initialize = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {"protocolVersion": 1, "clientCapabilities": {}}
            });
            let session = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "session/new",
                "params": {
                    "cwd": work_dir.path().to_string_lossy(),
                    "mcpServers": []
                }
            });
            let input = format!("{initialize}\n{session}\n").into_bytes();
            temp_guards.push(copilot_home);
            (
                program,
                os_args(&[
                    "--acp",
                    "--no-auto-update",
                    "--disable-builtin-mcps",
                    "--no-custom-instructions",
                ]),
                env,
                Some(input),
            )
        }
        ExecCli::OpenCode => unreachable!("OpenCode se consulta aparte"),
    };

    let spec = ProcessSpec {
        program,
        args,
        cwd: work_dir.path().to_path_buf(),
        env,
        stdin,
        timeout,
        max_output_bytes: MAX_OUTPUT_BYTES,
        proc_dir: None,
    };
    let cancel = CancellationToken::new();
    let output = if cli == ExecCli::Copilot {
        harness_runner::run_until(spec, &cancel, copilot_models_done)
            .await
            .map_err(|_| ModelsProblem::Failed)?
    } else {
        harness_runner::run(spec, &cancel)
            .await
            .map_err(|_| ModelsProblem::Failed)?
    };

    let parse = |stdout: &str| -> Result<Vec<ModelOption>, ModelsProblem> {
        let models = match cli {
            ExecCli::Claude => parse_claude_models(stdout),
            ExecCli::Codex => parse_codex_models(stdout),
            ExecCli::Copilot => parse_copilot_models(stdout),
            ExecCli::OpenCode => Some(parse_opencode_models(stdout)),
        };
        match models {
            Some(models) if !models.is_empty() => Ok(models),
            _ => Err(ModelsProblem::Failed),
        }
    };

    let result = match output.ending {
        Ending::TimedOut => Err(ModelsProblem::Timeout),
        Ending::Cancelled => Err(ModelsProblem::Failed),
        Ending::Stopped if cli == ExecCli::Copilot => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            parse(&stdout)
        }
        Ending::Stopped => Err(ModelsProblem::Failed),
        Ending::Exited(Some(0)) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            parse(&stdout)
        }
        Ending::Exited(_) => Err(ModelsProblem::Failed),
    };
    drop(temp_guards);
    drop(work_dir);
    result
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EffortInfo {
    efforts: Option<Vec<String>>,
    default_effort: Option<String>,
}

fn clean_efforts<'a>(items: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for item in items {
        if crate::exec::valid_effort(item) && seen.insert(item) {
            result.push(item.to_owned());
        }
    }
    result
}

async fn query_opencode(
    program: &Path,
    env: Vec<(OsString, OsString)>,
    work_dir: &Path,
    timeout: Duration,
) -> Result<Vec<ModelOption>, ModelsProblem> {
    let list_spec = ProcessSpec {
        program: program.to_path_buf(),
        args: os_args(OPENCODE_ARGS),
        cwd: work_dir.to_path_buf(),
        env: env.clone(),
        stdin: None,
        timeout,
        max_output_bytes: MAX_OUTPUT_BYTES,
        proc_dir: None,
    };
    let levels_cancel = CancellationToken::new();
    let (listed_tx, listed_rx) = tokio::sync::oneshot::channel();
    let levels_handle = tokio::spawn(query_opencode_levels(
        program.to_path_buf(),
        env,
        work_dir.to_path_buf(),
        timeout,
        listed_rx,
        levels_cancel.clone(),
    ));
    let cancel = CancellationToken::new();
    let output = match harness_runner::run(list_spec, &cancel).await {
        Ok(output) => output,
        Err(_) => {
            levels_cancel.cancel();
            let _ = levels_handle.await;
            return Err(ModelsProblem::Failed);
        }
    };
    let result = match output.ending {
        Ending::TimedOut => Err(ModelsProblem::Timeout),
        Ending::Cancelled => Err(ModelsProblem::Failed),
        Ending::Stopped => Err(ModelsProblem::Failed),
        Ending::Exited(Some(0)) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let models = parse_opencode_models(&stdout);
            if models.is_empty() {
                Err(ModelsProblem::Failed)
            } else {
                Ok(models)
            }
        }
        Ending::Exited(_) => Err(ModelsProblem::Failed),
    };
    match result {
        Ok(mut models) => {
            let _ = listed_tx.send(models.iter().map(|model| model.id.clone()).collect());
            if let Ok(Some(levels)) = levels_handle.await {
                for model in &mut models {
                    if let Some(info) = levels.get(&model.id) {
                        model.efforts = info.efforts.clone();
                        model.default_effort = info.default_effort.clone();
                    }
                }
            }
            Ok(models)
        }
        Err(problem) => {
            levels_cancel.cancel();
            let _ = levels_handle.await;
            Err(problem)
        }
    }
}

async fn query_opencode_levels(
    program: PathBuf,
    env: Vec<(OsString, OsString)>,
    work_dir: PathBuf,
    timeout: Duration,
    listed: tokio::sync::oneshot::Receiver<Vec<String>>,
    cancel: CancellationToken,
) -> Option<HashMap<String, EffortInfo>> {
    if cancel.is_cancelled() {
        return None;
    }
    let budget = timeout.min(OPENCODE_LEVELS_LIMIT);
    let deadline = tokio::time::Instant::now() + budget;
    let password = random_password()?;
    let mut server_env = env;
    exec::set_env(&mut server_env, "OPENCODE_PASSWORD", OsStr::new(&password));
    let server_spec = ProcessSpec {
        program: program.clone(),
        args: os_args(OPENCODE_SERVE_ARGS),
        cwd: work_dir.clone(),
        env: server_env.clone(),
        stdin: None,
        timeout: remaining(deadline)?,
        max_output_bytes: MAX_OUTPUT_BYTES,
        proc_dir: None,
    };
    let server_cancel = CancellationToken::new();
    let token = server_cancel.clone();
    let (address_tx, mut address_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let mut server_handle = tokio::spawn(async move {
        harness_runner::run_until(server_spec, &token, move |line| {
            let text = String::from_utf8_lossy(line);
            if let Some(address) = parse_server_address(&text) {
                let _ = address_tx.send(address);
            }
            false
        })
        .await
    });

    let mut server_finished = false;
    let mut address: Option<String> = None;
    {
        let sleep = tokio::time::sleep_until(deadline);
        tokio::pin!(sleep);
        tokio::select! {
            biased;
            _ = cancel.cancelled() => {}
            _ = &mut sleep => {}
            line = address_rx.recv() => {
                address = line;
            }
            joined = &mut server_handle => {
                server_finished = true;
                let _ = joined;
            }
        }
    }

    // El servidor publica su catálogo por partes: se pregunta hasta cubrir la lista.
    let listed = if address.is_some() {
        tokio::select! {
            _ = cancel.cancelled() => None,
            _ = tokio::time::sleep_until(deadline) => None,
            listed = listed => listed.ok(),
        }
    } else {
        None
    };

    let mut levels: Option<HashMap<String, EffortInfo>> = None;
    if let (Some(address), Some(listed)) = (address, listed) {
        let mut last_growth = tokio::time::Instant::now();
        loop {
            if cancel.is_cancelled() || tokio::time::Instant::now() >= deadline {
                break;
            }
            let Some(left) = remaining(deadline) else {
                break;
            };
            let api_spec = ProcessSpec {
                program: program.clone(),
                args: os_args(&["api", "--server", &address, "GET", "/api/model"]),
                cwd: work_dir.clone(),
                env: server_env.clone(),
                stdin: None,
                timeout: left,
                max_output_bytes: MAX_OUTPUT_BYTES,
                proc_dir: None,
            };
            let api_cancel = cancel.child_token();
            if let Ok(output) = harness_runner::run(api_spec, &api_cancel).await {
                if output.ending == Ending::Exited(Some(0)) {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    if let Some(parsed) = parse_opencode_levels(&stdout) {
                        if listed.iter().all(|id| parsed.contains_key(id)) {
                            levels = Some(parsed);
                            break;
                        }
                        if parsed.len() > levels.as_ref().map_or(0, HashMap::len) {
                            levels = Some(parsed);
                            last_growth = tokio::time::Instant::now();
                        } else if last_growth.elapsed() >= OPENCODE_CATALOG_QUIET {
                            break;
                        }
                    }
                }
            }
            let Some(left) = remaining(deadline) else {
                break;
            };
            let pause = OPENCODE_API_RETRY.min(left);
            tokio::select! {
                _ = cancel.cancelled() => break,
                _ = tokio::time::sleep(pause) => {}
            }
        }
    }

    server_cancel.cancel();
    if !server_finished {
        let _ = server_handle.await;
    }
    levels
}

fn remaining(deadline: tokio::time::Instant) -> Option<Duration> {
    let now = tokio::time::Instant::now();
    (deadline > now).then(|| deadline - now)
}

fn random_password() -> Option<String> {
    let mut bytes = [0u8; 32];
    let mut file = std::fs::File::open("/dev/urandom").ok()?;
    file.read_exact(&mut bytes).ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Extrae la dirección del servidor de la única línea admitida.
pub(crate) fn parse_server_address(line: &str) -> Option<String> {
    let line = line.trim_end_matches('\r');
    let rest = line.strip_prefix("server listening on http://127.0.0.1:")?;
    if rest.is_empty() || !rest.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let port: u16 = rest.parse().ok()?;
    if port == 0 {
        return None;
    }
    Some(format!("http://127.0.0.1:{port}"))
}

/// Extrae los niveles de cada modelo de `GET /api/model`.
pub(crate) fn parse_opencode_levels(stdout: &str) -> Option<HashMap<String, EffortInfo>> {
    let value: Value = serde_json::from_str(stdout.trim()).ok()?;
    let data = value.get("data")?.as_array()?;
    if data.is_empty() {
        return None;
    }
    let mut result = HashMap::new();
    for item in data {
        let Some(object) = item.as_object() else {
            continue;
        };
        let Some(provider) = object.get("providerID").and_then(Value::as_str) else {
            continue;
        };
        let Some(id) = object.get("id").and_then(Value::as_str) else {
            continue;
        };
        if provider.is_empty() || id.is_empty() {
            continue;
        }
        let efforts = clean_efforts(
            object
                .get("variants")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|variant| variant.get("id").and_then(Value::as_str)),
        );
        let default_effort = object
            .get("experimental")
            .and_then(|experimental| experimental.get("defaultVariant"))
            .and_then(Value::as_str)
            .filter(|candidate| efforts.iter().any(|effort| effort == candidate))
            .map(str::to_owned);
        result.insert(
            format!("{provider}/{id}"),
            EffortInfo {
                efforts: Some(efforts),
                default_effort,
            },
        );
    }
    Some(result)
}

/// Acepta solo la respuesta `session/new` (id 2) de Copilot.
fn copilot_models_done(line: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<Value>(line) else {
        return false;
    };
    let Some(object) = value.as_object() else {
        return false;
    };
    object.get("id").and_then(Value::as_i64) == Some(2)
        && (object.contains_key("result") || object.contains_key("error"))
}

fn os_args(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// Extrae los modelos de la primera línea `control_response` de Claude.
pub(crate) fn parse_claude_models(stdout: &str) -> Option<Vec<ModelOption>> {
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
        if object.get("type").and_then(Value::as_str) != Some("control_response") {
            continue;
        }
        let models = object
            .get("response")?
            .get("response")?
            .get("models")?
            .as_array()?;
        return Some(collect_claude_models(models));
    }
    None
}

fn collect_claude_models(models: &[Value]) -> Vec<ModelOption> {
    let mut candidates: Vec<(String, String, bool, Option<Vec<String>>)> = Vec::new();
    let mut non_default_ids = HashSet::new();

    for item in models {
        let Some(object) = item.as_object() else {
            continue;
        };
        let Some(value) = object.get("value").and_then(Value::as_str) else {
            continue;
        };
        let efforts = claude_efforts(object);
        let resolved = object
            .get("resolvedModel")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty());
        if value == "default" {
            if let Some(resolved) = resolved {
                candidates.push((resolved.to_owned(), resolved.to_owned(), true, efforts));
            }
            continue;
        }
        let id = resolved.unwrap_or(value).to_owned();
        let name = object
            .get("displayName")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| id.clone());
        non_default_ids.insert(id.clone());
        candidates.push((id, name, false, efforts));
    }

    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for (id, name, is_default, efforts) in candidates {
        if id.is_empty() || id.starts_with('-') {
            continue;
        }
        if is_default && non_default_ids.contains(&id) {
            continue;
        }
        if !seen.insert(id.clone()) {
            continue;
        }
        result.push(ModelOption {
            id,
            name,
            efforts,
            default_effort: None,
        });
    }
    result
}

fn claude_efforts(object: &serde_json::Map<String, Value>) -> Option<Vec<String>> {
    let supports = object
        .get("supportsEffort")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !supports {
        return Some(Vec::new());
    }
    Some(clean_efforts(
        object
            .get("supportedEffortLevels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
    ))
}

/// Extrae los modelos visibles de `codex debug models`.
pub(crate) fn parse_codex_models(stdout: &str) -> Option<Vec<ModelOption>> {
    let value: Value = serde_json::from_str(stdout.trim())
        .ok()
        .or_else(|| exec::schema::extract_json(stdout))?;
    let models = value.get("models")?.as_array()?;
    let mut result = Vec::new();
    for item in models {
        let Some(object) = item.as_object() else {
            continue;
        };
        if object.get("visibility").and_then(Value::as_str) != Some("list") {
            continue;
        }
        let Some(slug) = object
            .get("slug")
            .and_then(Value::as_str)
            .filter(|slug| !slug.is_empty() && !slug.starts_with('-'))
        else {
            continue;
        };
        let name = object
            .get("display_name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .unwrap_or(slug);
        let efforts = object
            .get("supported_reasoning_levels")
            .and_then(Value::as_array)
            .map(|levels| {
                clean_efforts(
                    levels
                        .iter()
                        .filter_map(|level| level.get("effort").and_then(Value::as_str)),
                )
            });
        let default_effort = efforts.as_ref().and_then(|levels| {
            object
                .get("default_reasoning_level")
                .and_then(Value::as_str)
                .filter(|candidate| levels.iter().any(|effort| effort == candidate))
                .map(str::to_owned)
        });
        result.push(ModelOption {
            id: slug.to_owned(),
            name: name.to_owned(),
            efforts,
            default_effort,
        });
    }
    Some(result)
}

/// Extrae los modelos de la respuesta `session/new` de Copilot ACP.
pub(crate) fn parse_copilot_models(stdout: &str) -> Option<Vec<ModelOption>> {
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
        if object.get("id").and_then(Value::as_i64) != Some(2) {
            continue;
        }
        if object.contains_key("error") {
            return None;
        }
        let result = object.get("result")?;
        let candidates = if let Some(items) = result
            .get("models")
            .and_then(|models| models.get("availableModels"))
            .and_then(Value::as_array)
        {
            items
                .iter()
                .filter_map(|item| {
                    let object = item.as_object()?;
                    let id = object.get("modelId").and_then(Value::as_str)?;
                    let name = object
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty())
                        .unwrap_or(id);
                    Some((id, name))
                })
                .collect::<Vec<_>>()
        } else if let Some(items) = result
            .get("configOptions")
            .and_then(Value::as_array)
            .and_then(|options| {
                options
                    .iter()
                    .find(|option| option.get("id").and_then(Value::as_str) == Some("model"))
            })
            .and_then(|option| option.get("options"))
            .and_then(Value::as_array)
        {
            items
                .iter()
                .filter_map(|item| {
                    let object = item.as_object()?;
                    let id = object.get("value").and_then(Value::as_str)?;
                    let name = object
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty())
                        .unwrap_or(id);
                    Some((id, name))
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        let mut seen = HashSet::new();
        let mut result = Vec::new();
        for (id, name) in candidates {
            if id.is_empty() || id.starts_with('-') || !seen.insert(id.to_owned()) {
                continue;
            }
            result.push(ModelOption {
                id: id.to_owned(),
                name: name.to_owned(),
                efforts: None,
                default_effort: None,
            });
        }
        return Some(result);
    }
    None
}

/// Extrae los modelos de la salida de `opencode models --standalone`.
pub(crate) fn parse_opencode_models(stdout: &str) -> Vec<ModelOption> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for line in stdout.lines() {
        if line.is_empty() || line.chars().any(char::is_whitespace) || line.starts_with('-') {
            continue;
        }
        let Some((provider, model)) = line.split_once('/') else {
            continue;
        };
        if provider.is_empty() || model.is_empty() {
            continue;
        }
        if !seen.insert(line.to_owned()) {
            continue;
        }
        result.push(ModelOption {
            id: line.to_owned(),
            name: line.to_owned(),
            efforts: None,
            default_effort: None,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn control_response(models: Value) -> String {
        json!({
            "type": "control_response",
            "response": {"subtype": "success", "response": {"models": models}}
        })
        .to_string()
    }

    fn ids(models: &[ModelOption]) -> Vec<&str> {
        models.iter().map(|model| model.id.as_str()).collect()
    }

    #[test]
    fn claude_ignora_lineas_previas_que_no_son_json_o_de_otro_tipo() {
        let salida = format!(
            "aviso\n{}\n{}",
            r#"{"type":"system","subtype":"init"}"#,
            control_response(json!([
                {"value": "claude-sonnet-5-6", "displayName": "Sonnet 5.6"}
            ]))
        );
        let models = parse_claude_models(&salida).unwrap();
        assert_eq!(
            models,
            [ModelOption {
                id: "claude-sonnet-5-6".to_owned(),
                name: "Sonnet 5.6".to_owned(),
                efforts: Some(Vec::new()),
                default_effort: None,
            }]
        );
    }

    #[test]
    fn claude_resuelve_id_y_nombre() {
        let salida = control_response(json!([
            {"value": "sonnet", "resolvedModel": "claude-sonnet-5-6", "displayName": "Sonnet"},
            {"value": "claude-haiku-5-5", "displayName": "Haiku"},
            {"value": "claude-opus-5-6"}
        ]));
        let models = parse_claude_models(&salida).unwrap();
        assert_eq!(
            models,
            [
                ModelOption {
                    id: "claude-sonnet-5-6".to_owned(),
                    name: "Sonnet".to_owned(),
                    efforts: Some(Vec::new()),
                    default_effort: None,
                },
                ModelOption {
                    id: "claude-haiku-5-5".to_owned(),
                    name: "Haiku".to_owned(),
                    efforts: Some(Vec::new()),
                    default_effort: None,
                },
                ModelOption {
                    id: "claude-opus-5-6".to_owned(),
                    name: "claude-opus-5-6".to_owned(),
                    efforts: Some(Vec::new()),
                    default_effort: None,
                },
            ]
        );
    }

    #[test]
    fn claude_default_sin_resolved_se_omite_y_con_resolved_se_incluye_si_no_repite() {
        let sin_resolved = control_response(json!([
            {"value": "default", "displayName": "Por defecto"},
            {"value": "claude-sonnet-5-6", "displayName": "Sonnet"}
        ]));
        assert_eq!(
            ids(&parse_claude_models(&sin_resolved).unwrap()),
            ["claude-sonnet-5-6"]
        );

        let con_resolved = control_response(json!([
            {"value": "default", "resolvedModel": "claude-opus-5-6", "displayName": "Por defecto"},
            {"value": "claude-sonnet-5-6", "displayName": "Sonnet"}
        ]));
        let models = parse_claude_models(&con_resolved).unwrap();
        assert_eq!(
            models,
            [
                ModelOption {
                    id: "claude-opus-5-6".to_owned(),
                    name: "claude-opus-5-6".to_owned(),
                    efforts: Some(Vec::new()),
                    default_effort: None,
                },
                ModelOption {
                    id: "claude-sonnet-5-6".to_owned(),
                    name: "Sonnet".to_owned(),
                    efforts: Some(Vec::new()),
                    default_effort: None,
                },
            ]
        );

        let repetido = control_response(json!([
            {"value": "default", "resolvedModel": "claude-opus-5-6", "displayName": "Por defecto"},
            {"value": "opus", "resolvedModel": "claude-opus-5-6", "displayName": "Opus"}
        ]));
        let models = parse_claude_models(&repetido).unwrap();
        assert_eq!(
            models,
            [ModelOption {
                id: "claude-opus-5-6".to_owned(),
                name: "Opus".to_owned(),
                efforts: Some(Vec::new()),
                default_effort: None,
            }]
        );
    }

    #[test]
    fn claude_quita_duplicados_vacios_y_los_que_empiezan_por_guion() {
        let salida = control_response(json!([
            {"value": "claude-a", "displayName": "Primero"},
            {"value": "claude-b", "displayName": "B"},
            {"value": "claude-a", "displayName": "Segundo"},
            {"value": "", "displayName": "Vacío"},
            {"value": "-peligro", "displayName": "Guion"},
            {"value": "claude-c", "displayName": ""}
        ]));
        let models = parse_claude_models(&salida).unwrap();
        assert_eq!(
            models,
            [
                ModelOption {
                    id: "claude-a".to_owned(),
                    name: "Primero".to_owned(),
                    efforts: Some(Vec::new()),
                    default_effort: None,
                },
                ModelOption {
                    id: "claude-b".to_owned(),
                    name: "B".to_owned(),
                    efforts: Some(Vec::new()),
                    default_effort: None,
                },
                ModelOption {
                    id: "claude-c".to_owned(),
                    name: "claude-c".to_owned(),
                    efforts: Some(Vec::new()),
                    default_effort: None,
                },
            ]
        );
    }

    #[test]
    fn claude_sin_control_response_o_ilegible_devuelve_none() {
        assert_eq!(parse_claude_models(""), None);
        assert_eq!(parse_claude_models(r#"{"type":"system"}"#), None);
        assert_eq!(
            parse_claude_models(r#"{"type":"control_response","response":{}}"#),
            None
        );
    }

    #[test]
    fn opencode_acepta_solo_proveedor_modelo_sin_espacios() {
        let salida = concat!(
            "opencode-go/deepseek-v4.1-flash\n",
            "\n",
            "sin-barra\n",
            "con espacio/modelo\n",
            "proveedor/con espacio\n",
            "/inicio\n",
            "fin/\n",
            "-guion/modelo\n",
            "opencode-go/deepseek-v4.1-flash\n",
            "otro/proveedor/modelo\n",
        );
        let models = parse_opencode_models(salida);
        assert_eq!(
            models,
            [
                ModelOption {
                    id: "opencode-go/deepseek-v4.1-flash".to_owned(),
                    name: "opencode-go/deepseek-v4.1-flash".to_owned(),
                    efforts: None,
                    default_effort: None,
                },
                ModelOption {
                    id: "otro/proveedor/modelo".to_owned(),
                    name: "otro/proveedor/modelo".to_owned(),
                    efforts: None,
                    default_effort: None,
                },
            ]
        );
    }

    #[test]
    fn codex_toma_solo_visibles_en_su_orden_y_usa_display_name_o_slug() {
        let salida = json!({
            "models": [
                {"slug": "gpt-a", "display_name": "GPT A", "visibility": "list"},
                {"slug": "oculto", "display_name": "Oculto", "visibility": "hidden"},
                {"slug": "gpt-b", "visibility": "list"},
                {"slug": "gpt-c", "display_name": "", "visibility": "list"},
                {"slug": "-malo", "display_name": "Malo", "visibility": "list"},
                {"slug": "", "display_name": "Vacío", "visibility": "list"}
            ]
        })
        .to_string();
        let models = parse_codex_models(&salida).unwrap();
        assert_eq!(
            models,
            [
                ModelOption {
                    id: "gpt-a".to_owned(),
                    name: "GPT A".to_owned(),
                    efforts: None,
                    default_effort: None,
                },
                ModelOption {
                    id: "gpt-b".to_owned(),
                    name: "gpt-b".to_owned(),
                    efforts: None,
                    default_effort: None,
                },
                ModelOption {
                    id: "gpt-c".to_owned(),
                    name: "gpt-c".to_owned(),
                    efforts: None,
                    default_effort: None,
                },
            ]
        );
        assert!(parse_codex_models("no es json").is_none());
        assert_eq!(parse_codex_models(r#"{"models":[]}"#), Some(Vec::new()));
    }

    #[test]
    fn copilot_lee_available_models_y_quita_repetidos() {
        let salida = concat!(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"models\":{\"availableModels\":[",
            "{\"modelId\":\"auto\",\"name\":\"Auto\"},",
            "{\"modelId\":\"gpt-6\",\"name\":\"GPT 6\"},",
            "{\"modelId\":\"auto\",\"name\":\"Otro\"},",
            "{\"modelId\":\"\",\"name\":\"Vacío\"},",
            "{\"modelId\":\"-malo\",\"name\":\"Malo\"},",
            "{\"modelId\":\"sin-nombre\"}]}}}\n"
        );
        assert_eq!(
            parse_copilot_models(salida).unwrap(),
            [
                ModelOption {
                    id: "auto".to_owned(),
                    name: "Auto".to_owned(),
                    efforts: None,
                    default_effort: None,
                },
                ModelOption {
                    id: "gpt-6".to_owned(),
                    name: "GPT 6".to_owned(),
                    efforts: None,
                    default_effort: None,
                },
                ModelOption {
                    id: "sin-nombre".to_owned(),
                    name: "sin-nombre".to_owned(),
                    efforts: None,
                    default_effort: None,
                },
            ]
        );
    }

    #[test]
    fn copilot_usa_config_options_si_falta_available_models_y_falla_con_error() {
        let salida = concat!(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"configOptions\":[",
            "{\"id\":\"otro\",\"options\":[{\"value\":\"x\",\"name\":\"X\"}]},",
            "{\"id\":\"model\",\"options\":[{\"value\":\"auto\",\"name\":\"Automático\"},{\"value\":\"auto\",\"name\":\"Otro\"}]}]}}\n"
        );
        assert_eq!(
            parse_copilot_models(salida).unwrap(),
            [ModelOption {
                id: "auto".to_owned(),
                name: "Automático".to_owned(),
                efforts: None,
                default_effort: None,
            }]
        );

        let error = r#"{"jsonrpc":"2.0","id":2,"error":{"code":-1,"message":"no"}}"#;
        assert!(parse_copilot_models(error).is_none());
        assert!(parse_copilot_models(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#).is_none());
    }

    #[test]
    fn direccion_del_servidor_solo_acepta_la_forma_exacta() {
        assert_eq!(
            parse_server_address("server listening on http://127.0.0.1:43210"),
            Some("http://127.0.0.1:43210".to_owned())
        );
        assert_eq!(
            parse_server_address("server listening on http://127.0.0.1:43210\r"),
            Some("http://127.0.0.1:43210".to_owned())
        );
        for invalid in [
            "",
            "server listening on http://localhost:43210",
            "server listening on http://0.0.0.0:43210",
            "server listening on http://127.0.0.2:43210",
            "server listening on https://127.0.0.1:43210",
            "server listening on http://127.0.0.1:0",
            "server listening on http://127.0.0.1:43210 extra",
            "server listening on http://127.0.0.1:",
            "server listening on http://127.0.0.1:abc",
            "aviso server listening on http://127.0.0.1:43210",
        ] {
            assert_eq!(parse_server_address(invalid), None, "{invalid:?}");
        }
    }

    #[test]
    fn niveles_de_opencode_salen_de_data_con_variantes_validas_y_su_orden() {
        let salida = json!({
            "data": [
                {
                    "providerID": "proveedor",
                    "id": "modelo-a",
                    "variants": [
                        {"id": "low"},
                        {"id": "HIGH"},
                        {"id": "-malo"},
                        {"id": "low"},
                        {"id": "xhigh"}
                    ],
                    "experimental": {"defaultVariant": "xhigh"}
                },
                {
                    "providerID": "proveedor",
                    "id": "modelo-b",
                    "variants": [{"id": "thinking"}],
                    "experimental": {"defaultVariant": "no-existe"}
                }
            ],
            "headers": {"x": "secreto"}
        })
        .to_string();
        let parsed = parse_opencode_levels(&salida).unwrap();
        assert_eq!(
            parsed.get("proveedor/modelo-a"),
            Some(&EffortInfo {
                efforts: Some(vec!["low".to_owned(), "xhigh".to_owned(),]),
                default_effort: Some("xhigh".to_owned()),
            })
        );
        assert_eq!(
            parsed.get("proveedor/modelo-b"),
            Some(&EffortInfo {
                efforts: Some(vec!["thinking".to_owned()]),
                default_effort: None,
            })
        );
        assert!(parse_opencode_levels(r#"{"data":[]}"#).is_none());
        assert!(parse_opencode_levels("no es json").is_none());
        assert!(parse_opencode_levels(r#"{"data":[]}"#).is_none());
    }

    #[test]
    fn claude_lee_supported_effort_levels_solo_si_supports_effort() {
        let salida = control_response(json!([
            {
                "value": "claude-a",
                "displayName": "A",
                "supportsEffort": true,
                "supportedEffortLevels": ["low", "medium", "low", "MALO", "-x", "high"]
            },
            {
                "value": "claude-b",
                "displayName": "B",
                "supportsEffort": false,
                "supportedEffortLevels": ["high"]
            },
            {"value": "claude-c", "displayName": "C"}
        ]));
        let models = parse_claude_models(&salida).unwrap();
        assert_eq!(
            models[0].efforts,
            Some(vec![
                "low".to_owned(),
                "medium".to_owned(),
                "high".to_owned()
            ])
        );
        assert_eq!(models[0].default_effort, None);
        assert_eq!(models[1].efforts, Some(Vec::new()));
        assert_eq!(models[2].efforts, Some(Vec::new()));
    }

    #[test]
    fn codex_lee_niveles_y_default_si_esta_en_la_lista() {
        let salida = json!({
            "models": [
                {
                    "slug": "gpt-a",
                    "display_name": "GPT A",
                    "visibility": "list",
                    "supported_reasoning_levels": [
                        {"effort": "low"},
                        {"effort": "ultra"},
                        {"effort": "low"},
                        {"effort": "MAL"}
                    ],
                    "default_reasoning_level": "ultra"
                },
                {
                    "slug": "gpt-b",
                    "visibility": "list",
                    "supported_reasoning_levels": [{"effort": "medium"}],
                    "default_reasoning_level": "high"
                },
                {"slug": "gpt-c", "visibility": "list"}
            ]
        })
        .to_string();
        let models = parse_codex_models(&salida).unwrap();
        assert_eq!(
            models[0].efforts,
            Some(vec!["low".to_owned(), "ultra".to_owned()])
        );
        assert_eq!(models[0].default_effort.as_deref(), Some("ultra"));
        assert_eq!(models[1].efforts, Some(vec!["medium".to_owned()]));
        assert_eq!(models[1].default_effort, None);
        assert_eq!(models[2].efforts, None);
        assert_eq!(models[2].default_effort, None);
    }
}
