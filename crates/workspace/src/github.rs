//! Llamadas a la CLI de GitHub (`gh`) para crear y consultar pull requests.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use harness_runner::{filtered_env, run, Ending, ProcessOutput, ProcessSpec};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::hosting::{components, parse_remote};
use crate::push::clean_detail;

const GH_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_GH_OUTPUT: usize = 4 * 1024 * 1024;
const LIST_FIELDS: &str =
    "number,url,state,isDraft,reviewDecision,statusCheckRollup,isCrossRepository";

/// Repositorio de GitHub deducido de una dirección de remoto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepo {
    pub owner: String,
    pub name: String,
}

impl GitHubRepo {
    /// Nombre `owner/name` del repositorio.
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

/// Reconoce un remoto de `github.com` con el mismo análisis que `web_links`.
pub fn github_repo(url: &str) -> Option<GitHubRepo> {
    let (host, path) = parse_remote(url)?;
    if !host.eq_ignore_ascii_case("github.com") {
        return None;
    }
    let parts = components(&path);
    if parts.len() != 2 {
        return None;
    }
    Some(GitHubRepo {
        owner: parts[0].to_owned(),
        name: parts[1].to_owned(),
    })
}

/// Ejecutable de `gh` y `PATH` con el que se lanza.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GhCli {
    pub program: PathBuf,
    pub search_path: OsString,
}

/// Estado de la pull request en GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PullState {
    Open,
    Closed,
    Merged,
}

/// Decisión de revisión de la pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PullReview {
    Approved,
    ChangesRequested,
    Required,
}

/// Resumen de las comprobaciones de la pull request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullChecks {
    pub passed: u32,
    pub pending: u32,
    pub failed: Vec<String>,
}

/// Pull request tal como la devuelve `gh`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u64,
    pub url: String,
    pub state: PullState,
    pub draft: bool,
    pub review: Option<PullReview>,
    pub checks: PullChecks,
}

/// Datos para crear una pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPull {
    pub head: String,
    pub base: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
}

/// Motivo por el que falla una llamada a `gh`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GhReason {
    NotInstalled,
    Auth,
    NoAccess,
    NoChanges,
    BaseMissing,
    Network,
    TimedOut,
    Cancelled,
    Other,
}

/// Error de `gh`, con el detalle ya limpio de credenciales y tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhError {
    pub reason: GhReason,
    pub detail: String,
}

impl GhError {
    fn new(reason: GhReason, detail: impl AsRef<str>) -> Self {
        Self {
            reason,
            detail: clean_detail(detail.as_ref()),
        }
    }
}

impl fmt::Display for GhError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detail.is_empty() {
            write!(f, "{:?}", self.reason)
        } else {
            write!(f, "{:?}: {}", self.reason, self.detail)
        }
    }
}

impl std::error::Error for GhError {}

/// Busca la pull request de una rama, descartando las que vienen de un fork.
pub async fn find_pull(
    cli: &GhCli,
    repo: &GitHubRepo,
    head: &str,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<Option<PullRequest>, GhError> {
    find_pull_with_timeout(cli, repo, head, cancel, proc_dir, GH_TIMEOUT).await
}

async fn find_pull_with_timeout(
    cli: &GhCli,
    repo: &GitHubRepo,
    head: &str,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
    timeout: Duration,
) -> Result<Option<PullRequest>, GhError> {
    validate_head(head)?;
    let args = vec![
        OsString::from("pr"),
        OsString::from("list"),
        OsString::from("--repo"),
        OsString::from(format!("github.com/{}", repo.slug())),
        OsString::from(format!("--head={head}")),
        OsString::from("--state"),
        OsString::from("all"),
        OsString::from("--limit"),
        OsString::from("20"),
        OsString::from("--json"),
        OsString::from(LIST_FIELDS),
    ];
    let output = run_gh(cli, args, None, cancel, proc_dir, timeout).await?;
    if output.ending != Ending::Exited(Some(0)) {
        let text = output_text(&output);
        return Err(error_from_output(&output, &text));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_pull_list(&stdout, repo)
}

/// Crea la pull request de la rama entregada, o devuelve la abierta que ya exista.
pub async fn create_pull(
    cli: &GhCli,
    repo: &GitHubRepo,
    new: NewPull,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<PullRequest, GhError> {
    create_pull_with_timeout(cli, repo, &new, cancel, proc_dir, GH_TIMEOUT).await
}

async fn create_pull_with_timeout(
    cli: &GhCli,
    repo: &GitHubRepo,
    new: &NewPull,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
    timeout: Duration,
) -> Result<PullRequest, GhError> {
    validate_head(&new.head)?;
    if let Some(existing) =
        find_pull_with_timeout(cli, repo, &new.head, cancel, proc_dir, timeout).await?
    {
        if existing.state == PullState::Open {
            return Ok(existing);
        }
    }

    let mut args = vec![
        OsString::from("pr"),
        OsString::from("create"),
        OsString::from("--repo"),
        OsString::from(format!("github.com/{}", repo.slug())),
        OsString::from(format!("--head={}", new.head)),
        OsString::from(format!("--base={}", new.base)),
        OsString::from(format!("--title={}", new.title)),
        OsString::from("--body-file"),
        OsString::from("-"),
    ];
    if new.draft {
        args.push(OsString::from("--draft"));
    }
    let stdin = Some(new.body.as_bytes().to_vec());
    let output = run_gh(cli, args, stdin, cancel, proc_dir, timeout).await?;
    let combined = output_text(&output);

    match output.ending {
        Ending::Exited(Some(0)) => {
            let printed = parse_created_url(&output.stdout, repo);
            match find_pull_with_timeout(cli, repo, &new.head, cancel, proc_dir, timeout).await {
                // La búsqueda puede ir por detrás y devolver una anterior ya cerrada.
                Ok(Some(pull))
                    if printed
                        .as_ref()
                        .map_or(pull.state == PullState::Open, |(number, _)| {
                            *number == pull.number
                        }) =>
                {
                    Ok(pull)
                }
                Ok(_) => match printed {
                    Some((number, url)) => Ok(created_pull(number, url, new)),
                    None => Err(ambiguous_creation(None)),
                },
                Err(err) => match printed {
                    Some((number, url)) => Ok(created_pull(number, url, new)),
                    None => Err(ambiguous_creation(Some(&err))),
                },
            }
        }
        Ending::Exited(_) => {
            let lower = combined.to_lowercase();
            if lower.contains("already exists") || lower.contains("ya existe") {
                match find_pull_with_timeout(cli, repo, &new.head, cancel, proc_dir, timeout).await
                {
                    Ok(Some(pull)) if pull.state == PullState::Open => return Ok(pull),
                    Ok(_) => return Err(error_from_output(&output, &combined)),
                    Err(err) => return Err(err),
                }
            }
            Err(error_from_output(&output, &combined))
        }
        Ending::Cancelled | Ending::TimedOut | Ending::Stopped => {
            Err(error_from_output(&output, &combined))
        }
    }
}

fn validate_head(head: &str) -> Result<(), GhError> {
    if !head.starts_with("harness/") || head.len() <= "harness/".len() {
        return Err(GhError::new(
            GhReason::Other,
            "La rama no empieza por «harness/».",
        ));
    }
    Ok(())
}

fn created_pull(number: u64, url: String, new: &NewPull) -> PullRequest {
    PullRequest {
        number,
        url,
        state: PullState::Open,
        draft: new.draft,
        review: None,
        checks: PullChecks::default(),
    }
}

fn ambiguous_creation(search_error: Option<&GhError>) -> GhError {
    let mut detail =
        "GitHub pudo haberla creado, pero no se pudo confirmar su URL ni su estado.".to_owned();
    if let Some(err) = search_error {
        if !err.detail.is_empty() {
            detail.push(' ');
            detail.push_str(&err.detail);
        }
    }
    GhError::new(GhReason::Other, detail)
}

fn gh_env(cli: &GhCli) -> Vec<(OsString, OsString)> {
    let mut env = filtered_env(&cli.search_path);
    const MANAGED: &[&str] = &[
        "GH_CONFIG_DIR",
        "XDG_CONFIG_HOME",
        "GH_PROMPT_DISABLED",
        "GH_NO_UPDATE_NOTIFIER",
        "NO_COLOR",
    ];
    env.retain(|(key, _)| {
        !MANAGED
            .iter()
            .any(|name| key.as_os_str() == OsStr::new(name))
    });
    for name in ["GH_CONFIG_DIR", "XDG_CONFIG_HOME"] {
        if let Some(value) = std::env::var_os(name) {
            env.push((OsString::from(name), value));
        }
    }
    env.push((OsString::from("GH_PROMPT_DISABLED"), OsString::from("1")));
    env.push((OsString::from("GH_NO_UPDATE_NOTIFIER"), OsString::from("1")));
    env.push((OsString::from("NO_COLOR"), OsString::from("1")));
    env
}

async fn run_gh(
    cli: &GhCli,
    args: Vec<OsString>,
    stdin: Option<Vec<u8>>,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
    timeout: Duration,
) -> Result<ProcessOutput, GhError> {
    let work_dir = tempfile::TempDir::new().map_err(|err| {
        GhError::new(
            GhReason::Other,
            format!("no se pudo crear la carpeta temporal: {err}"),
        )
    })?;
    let spec = ProcessSpec {
        program: cli.program.clone(),
        args,
        cwd: work_dir.path().to_path_buf(),
        env: gh_env(cli),
        stdin,
        timeout,
        max_output_bytes: MAX_GH_OUTPUT,
        proc_dir: proc_dir.map(Path::to_path_buf),
    };
    let result = run(spec, cancel).await;
    drop(work_dir);
    match result {
        Ok(output) => Ok(output),
        Err(err)
            if matches!(
                err.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied
            ) =>
        {
            Err(GhError::new(GhReason::NotInstalled, ""))
        }
        Err(err) => Err(GhError::new(GhReason::Other, err.to_string())),
    }
}

fn output_text(output: &ProcessOutput) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut text = stdout.trim().to_owned();
    if !stderr.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(stderr.trim());
    }
    text
}

fn error_from_output(output: &ProcessOutput, text: &str) -> GhError {
    match output.ending {
        Ending::TimedOut => GhError::new(GhReason::TimedOut, text),
        Ending::Cancelled => GhError::new(GhReason::Cancelled, ""),
        Ending::Stopped => GhError::new(GhReason::Other, text),
        Ending::Exited(code) => GhError::new(classify(code, text), text),
    }
}

fn classify(code: Option<i32>, raw: &str) -> GhReason {
    let text = raw.to_lowercase();
    if code == Some(4)
        || text.contains("gh auth login")
        || text.contains("http 401")
        || text.contains("bad credentials")
    {
        return GhReason::Auth;
    }
    if text.contains("could not resolve to a repository")
        || text.contains("http 403")
        || text.contains("http 404")
        || text.contains("resource not accessible")
        || text.contains("must be a collaborator")
    {
        return GhReason::NoAccess;
    }
    if text.contains("no commits between") {
        return GhReason::NoChanges;
    }
    if text.contains("base ref must be a branch") || text.contains("base sha can't be blank") {
        return GhReason::BaseMissing;
    }
    if text.contains("error connecting to")
        || text.contains("could not resolve host")
        || text.contains("dial tcp")
        || text.contains("timeout")
        || text.contains("timed out")
        || text.contains("deadline exceeded")
        || text.contains("connection refused")
        || text.contains("connection reset")
        || text.contains("network is unreachable")
        || text.contains("no route to host")
        || text.contains("no such host")
        || text.contains("temporary failure in name resolution")
    {
        return GhReason::Network;
    }
    GhReason::Other
}

fn parse_pr_url(line: &str, repo: &GitHubRepo) -> Option<(u64, String)> {
    let url = line.trim();
    let rest = url.strip_prefix("https://github.com/")?;
    let (slug, number_text) = rest.split_once("/pull/")?;
    if !slug.eq_ignore_ascii_case(&repo.slug()) {
        return None;
    }
    if number_text.is_empty() || !number_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number = number_text.parse::<u64>().ok()?;
    Some((number, url.to_owned()))
}

fn parse_created_url(stdout: &[u8], repo: &GitHubRepo) -> Option<(u64, String)> {
    let text = String::from_utf8_lossy(stdout);
    let mut found = None;
    for line in text.lines() {
        if let Some(parsed) = parse_pr_url(line, repo) {
            found = Some(parsed);
        }
    }
    found
}

fn parse_pull_list(stdout: &str, repo: &GitHubRepo) -> Result<Option<PullRequest>, GhError> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let value: serde_json::Value = serde_json::from_str(trimmed).map_err(|err| {
        GhError::new(GhReason::Other, format!("respuesta de gh no válida: {err}"))
    })?;
    let Some(items) = value.as_array() else {
        return Err(GhError::new(
            GhReason::Other,
            "respuesta de gh no válida: se esperaba una lista",
        ));
    };
    let mut best: Option<PullRequest> = None;
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        if object
            .get("isCrossRepository")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            continue;
        }
        let Some(pull) = pull_from_value(item, repo) else {
            continue;
        };
        let better = match &best {
            None => true,
            Some(current) => match (
                pull.state == PullState::Open,
                current.state == PullState::Open,
            ) {
                (true, false) => true,
                (false, true) => false,
                _ => pull.number > current.number,
            },
        };
        if better {
            best = Some(pull);
        }
    }
    Ok(best)
}

fn pull_from_value(value: &serde_json::Value, repo: &GitHubRepo) -> Option<PullRequest> {
    let object = value.as_object()?;
    let number = object.get("number")?.as_u64()?;
    let raw_url = object.get("url")?.as_str()?;
    let (url_number, url) = parse_pr_url(raw_url, repo)?;
    if url_number != number {
        return None;
    }
    let state_text = object.get("state")?.as_str()?.trim().to_ascii_uppercase();
    let state = match state_text.as_str() {
        "OPEN" => PullState::Open,
        "CLOSED" => PullState::Closed,
        "MERGED" => PullState::Merged,
        _ => return None,
    };
    let draft = object
        .get("isDraft")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let review = parse_review(object.get("reviewDecision"));
    let checks = parse_checks(object.get("statusCheckRollup"));
    Some(PullRequest {
        number,
        url,
        state,
        draft,
        review,
        checks,
    })
}

fn parse_review(value: Option<&serde_json::Value>) -> Option<PullReview> {
    let text = value?.as_str()?.trim();
    if text.is_empty() {
        return None;
    }
    match text.to_ascii_uppercase().as_str() {
        "APPROVED" => Some(PullReview::Approved),
        "CHANGES_REQUESTED" => Some(PullReview::ChangesRequested),
        "REVIEW_REQUIRED" => Some(PullReview::Required),
        _ => None,
    }
}

fn parse_checks(value: Option<&serde_json::Value>) -> PullChecks {
    let mut checks = PullChecks::default();
    let Some(items) = value.and_then(serde_json::Value::as_array) else {
        return checks;
    };
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let name = ["name", "context"]
            .iter()
            .find_map(|key| {
                object
                    .get(*key)
                    .and_then(serde_json::Value::as_str)
                    .filter(|text| !text.is_empty())
            })
            .unwrap_or("sin nombre");
        let status = object.get("status").and_then(serde_json::Value::as_str);
        let state = object.get("state").and_then(serde_json::Value::as_str);
        let conclusion = object.get("conclusion").and_then(serde_json::Value::as_str);

        if let Some(status) = status {
            if !status.eq_ignore_ascii_case("COMPLETED") {
                checks.pending += 1;
                continue;
            }
        } else if let Some(state) = state {
            if matches!(state.to_ascii_uppercase().as_str(), "PENDING" | "EXPECTED") {
                checks.pending += 1;
                continue;
            }
        } else if conclusion.is_none() {
            // Una entrada desconocida o sin campos no rompe la lectura.
            continue;
        }

        let outcome = conclusion
            .filter(|text| !text.is_empty())
            .or_else(|| state.filter(|text| !text.is_empty()));
        match outcome.map(str::to_ascii_uppercase) {
            Some(token) if matches!(token.as_str(), "SUCCESS" | "NEUTRAL" | "SKIPPED") => {
                checks.passed += 1;
            }
            _ => checks.failed.push(name.to_owned()),
        }
    }
    checks
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;
    use std::time::Instant;

    fn shell_quote(value: &str) -> String {
        format!("'{}'", value.replace('\'', "'\\''"))
    }

    fn process_alive(pid: &str) -> bool {
        Command::new("/bin/kill")
            .arg("-0")
            .arg(pid)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    #[tokio::test]
    async fn find_pull_agota_el_tiempo_y_no_deja_procesos() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let script = bin.join("gh");
        let pidfile = tmp.path().join("pid");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$$\" > {}\n/bin/sleep 30\n",
                shell_quote(&pidfile.to_string_lossy())
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let procs = tmp.path().join("procs");
        fs::create_dir_all(&procs).unwrap();
        let cli = GhCli {
            program: script,
            search_path: OsString::from("/usr/bin:/bin"),
        };
        let repo = GitHubRepo {
            owner: "O".to_owned(),
            name: "R".to_owned(),
        };
        let cancel = CancellationToken::new();
        let started = Instant::now();
        let error = find_pull_with_timeout(
            &cli,
            &repo,
            "harness/1",
            &cancel,
            Some(&procs),
            Duration::from_millis(500),
        )
        .await
        .unwrap_err();
        assert_eq!(error.reason, GhReason::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
        let remaining: Vec<_> = fs::read_dir(&procs)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(remaining.is_empty(), "proc_dir quedó con {remaining:?}");
        let pid = fs::read_to_string(&pidfile).unwrap().trim().to_owned();
        assert!(!pid.is_empty());
        let mut alive = process_alive(&pid);
        for _ in 0..50 {
            if !alive {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            alive = process_alive(&pid);
        }
        assert!(!alive, "el proceso {pid} sigue vivo");
    }
}
