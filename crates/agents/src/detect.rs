use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use ariadna_process::{run, CancellationToken, EnvPolicy, ProcessSpec};
use futures::future::join_all;

use crate::locate::{locate, SearchDirs};
use crate::parse::{
    combine, copilot_session, parse_claude_session, parse_codex_session, parse_opencode_session,
    parse_version, SessionResult, VersionResult,
};
use crate::report::{AgentId, AgentReport, Problem, Session};

/// Consulta los cuatro agentes en paralelo y conserva el orden del contrato.
pub async fn detect_all(dirs: &SearchDirs, timeout: Duration) -> Vec<AgentReport> {
    let env_path = std::env::join_paths(dirs.as_slice().iter().map(|dir| dir.as_os_str())).ok();
    let policy = agent_env_policy();
    let tasks = AgentId::ALL
        .iter()
        .map(|&id| detect_one(id, dirs, env_path.as_deref(), &policy, timeout));
    join_all(tasks).await
}

/// Entorno permitido para las CLI, con los secretos filtrados.
fn agent_env_policy() -> EnvPolicy {
    let allow = [
        "HOME",
        "USER",
        "LOGNAME",
        "LANG",
        "LC_*",
        "TMPDIR",
        "SHELL",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
        "CLAUDE_CONFIG_DIR",
        "CODEX_HOME",
        "COPILOT_HOME",
    ];
    let deny_substrings = ["TOKEN", "SECRET", "PASSWORD", "PASSWD", "API_KEY"];
    EnvPolicy::AllowlistSecretFiltered {
        allow: allow.map(String::from).to_vec(),
        deny_substrings: deny_substrings.map(String::from).to_vec(),
    }
}

async fn detect_one(
    id: AgentId,
    dirs: &SearchDirs,
    env_path: Option<&OsStr>,
    policy: &EnvPolicy,
    timeout: Duration,
) -> AgentReport {
    let Some(found) = locate(id.program(), dirs) else {
        return AgentReport::not_installed(id);
    };
    let path = found.to_string_lossy().into_owned();
    let (version, session) = tokio::join!(
        check_version(&found, env_path, policy, timeout),
        check_session(id, &found, env_path, policy, timeout)
    );
    let outcome = combine(version, session);
    AgentReport::installed(id, path, outcome.version, outcome.session, outcome.problem)
}

struct Captured {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

enum QueryResult {
    Timeout,
    Finished(Captured),
}

async fn run_query(
    path: &Path,
    args: &[&str],
    env_path: Option<&OsStr>,
    policy: &EnvPolicy,
    timeout: Duration,
) -> QueryResult {
    let Some(env_path) = env_path else {
        // Sin PATH válido no se lanza la consulta; se interpreta como código None.
        return QueryResult::Finished(Captured {
            code: None,
            stdout: String::new(),
            stderr: String::new(),
        });
    };
    let spec = ProcessSpec::new(path)
        .args(args.iter().copied())
        .env_policy(policy.clone())
        .env("PATH", env_path)
        .timeout(Some(timeout));
    let cancel = CancellationToken::new();
    match tokio::time::timeout(timeout + Duration::from_secs(1), run(spec, cancel)).await {
        Err(_) => QueryResult::Timeout,
        Ok(Err(_)) => QueryResult::Finished(Captured {
            code: None,
            stdout: String::new(),
            stderr: String::new(),
        }),
        Ok(Ok(output)) if output.timed_out => QueryResult::Timeout,
        Ok(Ok(output)) => QueryResult::Finished(Captured {
            code: output.code,
            stdout: output.stdout_lossy(),
            stderr: output.stderr_lossy(),
        }),
    }
}

async fn check_version(
    path: &Path,
    env_path: Option<&OsStr>,
    policy: &EnvPolicy,
    timeout: Duration,
) -> VersionResult {
    match run_query(path, &["--version"], env_path, policy, timeout).await {
        QueryResult::Timeout => VersionResult {
            version: None,
            problem: Some(Problem::Timeout),
        },
        QueryResult::Finished(captured) => parse_version(captured.code, &captured.stdout),
    }
}

async fn check_session(
    id: AgentId,
    path: &Path,
    env_path: Option<&OsStr>,
    policy: &EnvPolicy,
    timeout: Duration,
) -> SessionResult {
    let args: &[&str] = match id {
        AgentId::Claude => &["auth", "status"],
        AgentId::Codex => &["login", "status"],
        AgentId::OpenCode => &["auth", "list", "--format", "json"],
        AgentId::Copilot => return copilot_session(),
    };
    match run_query(path, args, env_path, policy, timeout).await {
        QueryResult::Timeout => SessionResult {
            session: Session::Unknown,
            problem: Some(Problem::Timeout),
        },
        QueryResult::Finished(captured) => match id {
            AgentId::Claude => parse_claude_session(captured.code, &captured.stdout),
            AgentId::Codex => {
                parse_codex_session(captured.code, &captured.stdout, &captured.stderr)
            }
            AgentId::OpenCode => parse_opencode_session(captured.code, &captured.stdout),
            AgentId::Copilot => copilot_session(),
        },
    }
}
