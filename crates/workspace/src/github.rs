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
const MAX_COMMENT_CHARS: usize = 4000;
const MAX_SUMMARY_CHARS: usize = 2000;
const MAX_JOB_LOG_CHARS: usize = 6000;
const MAX_LOG_JOBS: usize = 5;
const PULL_COMMENTS_QUERY: &str = "query($owner:String!,$name:String!,$number:Int!){repository(owner:$owner,name:$name){pullRequest(number:$number){number url state isDraft headRefName headRefOid isCrossRepository reviewThreads(last:100){totalCount nodes{id isResolved isOutdated path line originalLine comments(first:30){totalCount nodes{author{login} body url createdAt isMinimized}}}} reviews(last:50){totalCount nodes{id state author{login} body url submittedAt isMinimized}} comments(last:50){totalCount nodes{id author{login} body url createdAt isMinimized}}commits(last:1){nodes{commit{oid statusCheckRollup{contexts(last:100){totalCount nodes{__typename ... on CheckRun{databaseId name status conclusion detailsUrl title summary checkSuite{app{slug} workflowRun{workflow{name}}}} ... on StatusContext{context state description targetUrl}}}}}}}}}}";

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

/// Tipo de entrada de un comentario pendiente de la pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PullCommentKind {
    Thread,
    Review,
    Comment,
}

/// Respuesta a un hilo de comentarios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullReply {
    pub author: Option<String>,
    pub body: String,
}

/// Comentario pendiente de una pull request, ya limpio y acotado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullComment {
    pub id: String,
    pub kind: PullCommentKind,
    pub author: Option<String>,
    pub body: String,
    pub path: Option<String>,
    pub line: Option<u64>,
    pub outdated: bool,
    pub url: String,
    pub at: Option<String>,
    pub replies: Vec<PullReply>,
}

/// Comprobación que falla en el último commit de una pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedCheck {
    pub id: String,
    pub name: String,
    pub workflow: Option<String>,
    #[serde(skip)]
    pub job: Option<u64>,
    pub summary: Option<String>,
    pub log: Option<String>,
    pub log_error: bool,
    pub url: String,
}

/// Comentarios pendientes y metadatos de una pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullComments {
    pub number: u64,
    pub state: PullState,
    pub head_branch: String,
    pub head_commit: String,
    pub truncated: bool,
    pub comments: Vec<PullComment>,
    pub failed_checks: Vec<FailedCheck>,
    pub checks_pending: bool,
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
    NameTaken,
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

/// Crea un repositorio privado en GitHub y lo añade como remoto `origin`.
pub async fn create_github_repo(
    cli: &GhCli,
    repo: &Path,
    name: &str,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<(), GhError> {
    validate_repo_name(name)?;
    let mut source = OsString::from("--source=");
    source.push(repo.as_os_str());
    let args = vec![
        OsString::from("repo"),
        OsString::from("create"),
        OsString::from(name),
        OsString::from("--private"),
        source,
        OsString::from("--remote=origin"),
    ];
    let output = run_gh(cli, args, None, cancel, proc_dir, GH_TIMEOUT).await?;
    let combined = output_text(&output);
    match output.ending {
        Ending::Exited(Some(0)) => Ok(()),
        Ending::Exited(_) if combined.to_lowercase().contains("already exists") => {
            Err(GhError::new(GhReason::NameTaken, combined))
        }
        _ => Err(error_from_output(&output, &combined)),
    }
}

/// Lee los comentarios pendientes de una pull request.
pub async fn pull_comments(
    cli: &GhCli,
    repo: &GitHubRepo,
    number: u64,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<PullComments, GhError> {
    pull_comments_with_timeout(cli, repo, number, cancel, proc_dir, GH_TIMEOUT).await
}

async fn pull_comments_with_timeout(
    cli: &GhCli,
    repo: &GitHubRepo,
    number: u64,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
    timeout: Duration,
) -> Result<PullComments, GhError> {
    let args = vec![
        OsString::from("api"),
        OsString::from("graphql"),
        OsString::from("--hostname"),
        OsString::from("github.com"),
        OsString::from("-f"),
        OsString::from(format!("query={PULL_COMMENTS_QUERY}")),
        OsString::from("-f"),
        OsString::from(format!("owner={}", repo.owner)),
        OsString::from("-f"),
        OsString::from(format!("name={}", repo.name)),
        OsString::from("-F"),
        OsString::from(format!("number={number}")),
    ];
    let output = run_gh(cli, args, None, cancel, proc_dir, timeout).await?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    match output.ending {
        Ending::Exited(Some(0)) => parse_pull_comments(&stdout, repo, number),
        Ending::Exited(_) => {
            if is_graphql_without_pull(&stdout) {
                parse_pull_comments(&stdout, repo, number)
            } else {
                let text = output_text(&output);
                Err(error_from_output(&output, &text))
            }
        }
        Ending::Cancelled | Ending::TimedOut | Ending::Stopped => {
            let text = output_text(&output);
            Err(error_from_output(&output, &text))
        }
    }
}

/// Lee el final del registro de las comprobaciones que fallan.
pub async fn failed_check_logs(
    cli: &GhCli,
    repo: &GitHubRepo,
    checks: &mut [FailedCheck],
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) {
    failed_check_logs_with_timeout(cli, repo, checks, cancel, proc_dir, GH_TIMEOUT).await
}

async fn failed_check_logs_with_timeout(
    cli: &GhCli,
    repo: &GitHubRepo,
    checks: &mut [FailedCheck],
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
    timeout: Duration,
) {
    let targets: Vec<(usize, u64)> = checks
        .iter()
        .enumerate()
        .filter_map(|(index, check)| check.job.map(|job| (index, job)))
        .take(MAX_LOG_JOBS)
        .collect();
    if targets.is_empty() {
        return;
    }
    let mut handles = Vec::new();
    for (index, job) in targets {
        if cancel.is_cancelled() {
            break;
        }
        let cli = cli.clone();
        let repo = repo.clone();
        let cancel = cancel.clone();
        let proc_dir = proc_dir.map(Path::to_path_buf);
        let handle = tokio::spawn(async move {
            let outcome =
                read_job_log(&cli, &repo, job, &cancel, proc_dir.as_deref(), timeout).await;
            (index, outcome)
        });
        handles.push(handle);
    }
    for handle in handles {
        let Ok((index, outcome)) = handle.await else {
            continue;
        };
        match outcome {
            JobLogOutcome::Excerpt(excerpt) => {
                checks[index].log = excerpt;
                checks[index].log_error = false;
            }
            JobLogOutcome::Failed => {
                checks[index].log = None;
                checks[index].log_error = true;
            }
            JobLogOutcome::Cancelled => {}
        }
    }
}

enum JobLogOutcome {
    Excerpt(Option<String>),
    Failed,
    Cancelled,
}

async fn read_job_log(
    cli: &GhCli,
    repo: &GitHubRepo,
    job: u64,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
    timeout: Duration,
) -> JobLogOutcome {
    let path = OsString::from(format!("repos/{}/actions/jobs/{job}/logs", repo.slug()));
    let args = vec![
        OsString::from("api"),
        OsString::from("--hostname"),
        OsString::from("github.com"),
        path.clone(),
    ];
    let output = match run_gh(cli, args, None, cancel, proc_dir, timeout).await {
        Ok(output) => output,
        Err(_) => {
            return if cancel.is_cancelled() {
                JobLogOutcome::Cancelled
            } else {
                JobLogOutcome::Failed
            };
        }
    };
    match output.ending {
        Ending::Cancelled => JobLogOutcome::Cancelled,
        Ending::Exited(Some(0)) => {
            let text = String::from_utf8_lossy(&output.stdout);
            JobLogOutcome::Excerpt(job_log_excerpt(&text))
        }
        Ending::Exited(code) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if code != Some(0)
                && stderr.contains("--allow-escape-sequences")
                && !cancel.is_cancelled()
            {
                let retry = vec![
                    OsString::from("api"),
                    OsString::from("--hostname"),
                    OsString::from("github.com"),
                    OsString::from("--allow-escape-sequences"),
                    path,
                ];
                let output = match run_gh(cli, retry, None, cancel, proc_dir, timeout).await {
                    Ok(output) => output,
                    Err(_) => {
                        return if cancel.is_cancelled() {
                            JobLogOutcome::Cancelled
                        } else {
                            JobLogOutcome::Failed
                        };
                    }
                };
                return match output.ending {
                    Ending::Exited(Some(0)) => {
                        let text = String::from_utf8_lossy(&output.stdout);
                        JobLogOutcome::Excerpt(job_log_excerpt(&text))
                    }
                    Ending::Cancelled => JobLogOutcome::Cancelled,
                    _ => JobLogOutcome::Failed,
                };
            }
            JobLogOutcome::Failed
        }
        Ending::TimedOut | Ending::Stopped => JobLogOutcome::Failed,
    }
}

fn is_graphql_without_pull(stdout: &str) -> bool {
    let trimmed = stdout.trim();
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return false;
    };
    let Some(object) = value.as_object() else {
        return false;
    };
    if !object.contains_key("errors") && !object.contains_key("data") {
        return false;
    }
    graphql_pull(&value).is_none()
}

fn graphql_pull(value: &serde_json::Value) -> Option<&serde_json::Map<String, serde_json::Value>> {
    value
        .get("data")?
        .get("repository")?
        .get("pullRequest")?
        .as_object()
}

fn parse_pull_comments(
    stdout: &str,
    repo: &GitHubRepo,
    number: u64,
) -> Result<PullComments, GhError> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err(GhError::new(
            GhReason::Other,
            "respuesta de gh no válida: vacía",
        ));
    }
    let value: serde_json::Value = serde_json::from_str(trimmed).map_err(|err| {
        GhError::new(GhReason::Other, format!("respuesta de gh no válida: {err}"))
    })?;
    let Some(pull) = graphql_pull(&value) else {
        let reason = match classify(Some(0), trimmed) {
            GhReason::Auth => GhReason::Auth,
            GhReason::Network => GhReason::Network,
            _ => GhReason::NoAccess,
        };
        return Err(GhError::new(reason, trimmed));
    };
    if pull
        .get("isCrossRepository")
        .and_then(serde_json::Value::as_bool)
        == Some(true)
    {
        return Err(GhError::new(
            GhReason::Other,
            "La pull request viene de un repositorio bifurcado.",
        ));
    }
    let incomplete = || GhError::new(GhReason::Other, "respuesta de gh incompleta");
    let pr_number = pull
        .get("number")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(incomplete)?;
    let state_text = pull
        .get("state")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(incomplete)?
        .trim()
        .to_ascii_uppercase();
    let state = match state_text.as_str() {
        "OPEN" => PullState::Open,
        "CLOSED" => PullState::Closed,
        "MERGED" => PullState::Merged,
        _ => return Err(incomplete()),
    };
    let head_branch = required_field(pull, "headRefName").ok_or_else(incomplete)?;
    let head_commit = required_field(pull, "headRefOid").ok_or_else(incomplete)?;

    let mut truncated = false;
    let mut threads = Vec::new();
    let (thread_nodes, thread_total) = section(pull, "reviewThreads");
    truncated |= total_exceeds(thread_total, thread_nodes.len());
    for node in thread_nodes {
        let Some(thread) = node.as_object() else {
            continue;
        };
        let (comment_nodes, comment_total) = section(thread, "comments");
        if thread
            .get("isResolved")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            continue;
        }
        truncated |= total_exceeds(comment_total, comment_nodes.len());
        let mut visible = Vec::new();
        for comment in comment_nodes {
            let Some(object) = comment.as_object() else {
                continue;
            };
            if is_minimized(object) {
                continue;
            }
            let body = clean_body(
                object
                    .get("body")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
            );
            if body.is_empty() {
                continue;
            }
            visible.push((object, body));
        }
        let Some((first, first_body)) = visible.first() else {
            continue;
        };
        let replies = visible
            .iter()
            .skip(1)
            .map(|(object, body)| PullReply {
                author: author_of(object),
                body: truncate_text(body, &mut truncated),
            })
            .collect();
        let path = optional_text(thread.get("path").and_then(serde_json::Value::as_str));
        let line = thread
            .get("line")
            .and_then(serde_json::Value::as_u64)
            .or_else(|| {
                thread
                    .get("originalLine")
                    .and_then(serde_json::Value::as_u64)
            });
        threads.push(PullComment {
            id: clean_string(first_id(thread)),
            kind: PullCommentKind::Thread,
            author: author_of(first),
            body: truncate_text(first_body, &mut truncated),
            path,
            line,
            outdated: thread
                .get("isOutdated")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            url: safe_url(
                first.get("url").and_then(serde_json::Value::as_str),
                repo,
                number,
            ),
            at: optional_text(first.get("createdAt").and_then(serde_json::Value::as_str)),
            replies,
        });
    }

    let mut reviews = Vec::new();
    let (review_nodes, review_total) = section(pull, "reviews");
    truncated |= total_exceeds(review_total, review_nodes.len());
    for node in review_nodes {
        let Some(object) = node.as_object() else {
            continue;
        };
        let review_state = object
            .get("state")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        if matches!(review_state.as_str(), "PENDING" | "DISMISSED") || is_minimized(object) {
            continue;
        }
        let body = clean_body(
            object
                .get("body")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(""),
        );
        if body.is_empty() {
            continue;
        }
        reviews.push(PullComment {
            id: clean_string(object.get("id").and_then(serde_json::Value::as_str)),
            kind: PullCommentKind::Review,
            author: author_of(object),
            body: truncate_text(&body, &mut truncated),
            path: None,
            line: None,
            outdated: false,
            url: safe_url(
                object.get("url").and_then(serde_json::Value::as_str),
                repo,
                number,
            ),
            at: optional_text(
                object
                    .get("submittedAt")
                    .and_then(serde_json::Value::as_str),
            ),
            replies: Vec::new(),
        });
    }

    let mut comments = Vec::new();
    let (comment_nodes, comment_total) = section(pull, "comments");
    truncated |= total_exceeds(comment_total, comment_nodes.len());
    for node in comment_nodes {
        let Some(object) = node.as_object() else {
            continue;
        };
        if is_minimized(object) {
            continue;
        }
        let body = clean_body(
            object
                .get("body")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(""),
        );
        if body.is_empty() {
            continue;
        }
        comments.push(PullComment {
            id: clean_string(object.get("id").and_then(serde_json::Value::as_str)),
            kind: PullCommentKind::Comment,
            author: author_of(object),
            body: truncate_text(&body, &mut truncated),
            path: None,
            line: None,
            outdated: false,
            url: safe_url(
                object.get("url").and_then(serde_json::Value::as_str),
                repo,
                number,
            ),
            at: optional_text(object.get("createdAt").and_then(serde_json::Value::as_str)),
            replies: Vec::new(),
        });
    }

    let (failed_checks, checks_pending) = parse_failed_checks(pull, repo, &mut truncated);

    threads.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then_with(|| left.line.cmp(&right.line))
    });
    reviews.sort_by(at_order);
    comments.sort_by(at_order);
    let mut ordered = threads;
    ordered.extend(reviews);
    ordered.extend(comments);

    Ok(PullComments {
        number: pr_number,
        state,
        head_branch,
        head_commit,
        truncated,
        comments: ordered,
        failed_checks,
        checks_pending,
    })
}

struct CheckRunCandidate {
    name: String,
    workflow: Option<String>,
    database_id: Option<u64>,
    completed: bool,
    conclusion: Option<String>,
    job: Option<u64>,
    title: Option<String>,
    summary: Option<String>,
    url: String,
}

fn parse_failed_checks(
    pull: &serde_json::Map<String, serde_json::Value>,
    repo: &GitHubRepo,
    truncated: &mut bool,
) -> (Vec<FailedCheck>, bool) {
    let commit = pull
        .get("commits")
        .and_then(serde_json::Value::as_object)
        .and_then(|commits| commits.get("nodes"))
        .and_then(serde_json::Value::as_array)
        .and_then(|nodes| {
            nodes
                .iter()
                .rev()
                .find_map(|node| node.get("commit").and_then(serde_json::Value::as_object))
        });
    let Some(commit) = commit else {
        return (Vec::new(), false);
    };
    let Some(rollup) = commit
        .get("statusCheckRollup")
        .and_then(serde_json::Value::as_object)
    else {
        return (Vec::new(), false);
    };
    let (nodes, total) = section(rollup, "contexts");
    *truncated |= total_exceeds(total, nodes.len());

    let mut check_runs: Vec<CheckRunCandidate> = Vec::new();
    let mut statuses: Vec<FailedCheck> = Vec::new();
    let mut pending = false;

    for node in nodes {
        let Some(object) = node.as_object() else {
            continue;
        };
        let typename = object
            .get("__typename")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        match typename {
            "CheckRun" => {
                let Some(name) = required_field(object, "name") else {
                    continue;
                };
                let workflow = object
                    .get("checkSuite")
                    .and_then(|suite| suite.get("workflowRun"))
                    .and_then(|run| run.get("workflow"))
                    .and_then(|workflow| workflow.get("name"))
                    .and_then(serde_json::Value::as_str)
                    .and_then(|name| optional_text(Some(name)));
                let database_id = object.get("databaseId").and_then(serde_json::Value::as_u64);
                let app = object
                    .get("checkSuite")
                    .and_then(|suite| suite.get("app"))
                    .and_then(|app| app.get("slug"))
                    .and_then(serde_json::Value::as_str);
                let job = if app == Some("github-actions") {
                    database_id
                } else {
                    None
                };
                let status = object
                    .get("status")
                    .and_then(serde_json::Value::as_str)
                    .map(|value| value.trim().to_ascii_uppercase());
                let conclusion = object
                    .get("conclusion")
                    .and_then(serde_json::Value::as_str)
                    .map(|value| value.trim().to_ascii_uppercase())
                    .filter(|value| !value.is_empty());
                let completed = match status.as_deref() {
                    Some(status) => status == "COMPLETED",
                    None => conclusion.is_some(),
                };
                let title = object
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .map(clean_body)
                    .filter(|text| !text.is_empty());
                let summary = object
                    .get("summary")
                    .and_then(serde_json::Value::as_str)
                    .map(clean_body)
                    .filter(|text| !text.is_empty());
                let url = check_url(
                    object.get("detailsUrl").and_then(serde_json::Value::as_str),
                    repo,
                );
                let candidate = CheckRunCandidate {
                    name,
                    workflow,
                    database_id,
                    completed,
                    conclusion,
                    job,
                    title,
                    summary,
                    url,
                };
                match check_runs.iter_mut().find(|existing| {
                    existing.workflow == candidate.workflow && existing.name == candidate.name
                }) {
                    Some(existing) => {
                        if candidate.database_id > existing.database_id {
                            *existing = candidate;
                        }
                    }
                    None => check_runs.push(candidate),
                }
            }
            "StatusContext" => {
                let Some(context) = required_field(object, "context") else {
                    continue;
                };
                let state = object
                    .get("state")
                    .and_then(serde_json::Value::as_str)
                    .map(|value| value.trim().to_ascii_uppercase())
                    .unwrap_or_default();
                if matches!(state.as_str(), "PENDING" | "EXPECTED") {
                    pending = true;
                    continue;
                }
                if !matches!(state.as_str(), "FAILURE" | "ERROR") {
                    continue;
                }
                let summary = object
                    .get("description")
                    .and_then(serde_json::Value::as_str)
                    .map(clean_body)
                    .filter(|text| !text.is_empty());
                let summary =
                    summary.map(|text| truncate_chars(&text, MAX_SUMMARY_CHARS, truncated));
                statuses.push(FailedCheck {
                    id: format!("status:{context}"),
                    name: context,
                    workflow: None,
                    job: None,
                    summary,
                    log: None,
                    log_error: false,
                    url: check_url(
                        object.get("targetUrl").and_then(serde_json::Value::as_str),
                        repo,
                    ),
                });
            }
            _ => {}
        }
    }

    let mut checks = Vec::new();
    for candidate in check_runs {
        if !candidate.completed {
            pending = true;
            continue;
        }
        if !matches!(
            candidate.conclusion.as_deref(),
            Some("FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE")
        ) {
            continue;
        }
        let summary = join_summary(
            [candidate.title.as_deref(), candidate.summary.as_deref()],
            truncated,
        );
        checks.push(FailedCheck {
            id: format!(
                "check:{}/{}",
                candidate.workflow.as_deref().unwrap_or(""),
                candidate.name
            ),
            name: candidate.name,
            workflow: candidate.workflow,
            job: candidate.job,
            summary,
            log: None,
            log_error: false,
            url: candidate.url,
        });
    }
    checks.extend(statuses);
    checks.sort_by(|left, right| {
        left.workflow
            .cmp(&right.workflow)
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.id.cmp(&right.id))
    });
    (checks, pending)
}

fn join_summary(parts: [Option<&str>; 2], truncated: &mut bool) -> Option<String> {
    let joined = parts
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    (!joined.is_empty()).then(|| truncate_chars(&joined, MAX_SUMMARY_CHARS, truncated))
}

fn check_url(raw: Option<&str>, repo: &GitHubRepo) -> String {
    let Some(raw) = raw else {
        return String::new();
    };
    let clean = sanitize_text(raw);
    let clean = clean.trim();
    let prefix = format!("https://github.com/{}/", repo.slug());
    let Some(head) = clean.get(..prefix.len()) else {
        return String::new();
    };
    if !head.eq_ignore_ascii_case(&prefix) || clean.len() <= prefix.len() {
        return String::new();
    }
    clean.to_owned()
}

fn section<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> (&'a [serde_json::Value], Option<u64>) {
    let Some(section) = object.get(key).and_then(serde_json::Value::as_object) else {
        return (&[], None);
    };
    let nodes = section
        .get("nodes")
        .and_then(serde_json::Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let total = section
        .get("totalCount")
        .and_then(serde_json::Value::as_u64);
    (nodes, total)
}

fn total_exceeds(total: Option<u64>, received: usize) -> bool {
    total.is_some_and(|total| total > received as u64)
}

fn is_minimized(object: &serde_json::Map<String, serde_json::Value>) -> bool {
    object
        .get("isMinimized")
        .and_then(serde_json::Value::as_bool)
        == Some(true)
}

fn first_id(thread: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
    thread.get("id").and_then(serde_json::Value::as_str)
}

fn required_field(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Option<String> {
    let raw = object.get(key)?.as_str()?;
    let clean = sanitize_text(raw).trim().to_owned();
    (!clean.is_empty()).then_some(clean)
}

fn clean_string(value: Option<&str>) -> String {
    value.map(sanitize_text).unwrap_or_default()
}

fn optional_text(value: Option<&str>) -> Option<String> {
    let clean = sanitize_text(value?).trim().to_owned();
    (!clean.is_empty()).then_some(clean)
}

fn author_of(object: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
    let login = object.get("author")?.get("login")?.as_str()?;
    let clean = sanitize_text(login).trim().to_owned();
    (!clean.is_empty()).then_some(clean)
}

fn sanitize_text(raw: &str) -> String {
    raw.chars()
        .filter(|ch| *ch == '\n' || *ch == '\t' || !ch.is_control())
        .collect()
}

fn strip_html_comments(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        result.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        let Some(end) = after.find("-->") else {
            return result;
        };
        rest = &after[end + 3..];
    }
    result.push_str(rest);
    result
}

fn clean_body(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n");
    let without_html = strip_html_comments(&normalized);
    let cleaned = sanitize_text(&without_html);
    cleaned.trim().to_owned()
}

fn truncate_text(text: &str, truncated: &mut bool) -> String {
    truncate_chars(text, MAX_COMMENT_CHARS, truncated)
}

fn truncate_chars(text: &str, max_chars: usize, truncated: &mut bool) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    *truncated = true;
    let mut cut: String = text.chars().take(max_chars - 1).collect();
    cut.push('…');
    cut
}

fn safe_url(raw: Option<&str>, repo: &GitHubRepo, number: u64) -> String {
    let Some(raw) = raw else {
        return String::new();
    };
    let clean = sanitize_text(raw);
    let clean = clean.trim();
    let prefix = format!("https://github.com/{}/pull/{number}", repo.slug());
    let Some(head) = clean.get(..prefix.len()) else {
        return String::new();
    };
    if !head.eq_ignore_ascii_case(&prefix) {
        return String::new();
    }
    let rest = &clean[prefix.len()..];
    if rest.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        return String::new();
    }
    clean.to_owned()
}

fn at_order(left: &PullComment, right: &PullComment) -> std::cmp::Ordering {
    match (left.at.as_deref(), right.at.as_deref()) {
        (Some(left), Some(right)) => left.cmp(right),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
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

fn validate_repo_name(name: &str) -> Result<(), GhError> {
    let length = name.chars().count();
    let valid = (1..=100).contains(&length)
        && !name.starts_with('-')
        && !name.starts_with('.')
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'));
    if !valid {
        return Err(GhError::new(
            GhReason::Other,
            "El nombre del repositorio no es válido.",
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

fn job_log_excerpt(raw: &str) -> Option<String> {
    let normalized = raw
        .replace('\u{feff}', "")
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let stripped = strip_terminal_sequences(&normalized);
    let lines: Vec<String> = stripped
        .split('\n')
        .map(|line| strip_log_timestamp(line).to_owned())
        .collect();
    let last_error = lines.iter().rposition(|line| line.contains("##[error]"));
    let mut selected: Vec<String> = Vec::new();
    if let Some(error_index) = last_error {
        let run_index = lines[..=error_index]
            .iter()
            .rposition(|line| line.contains("##[group]Run "));
        let mut start_index = 0;
        if let Some(run_index) = run_index {
            selected.push(replace_log_markers(&lines[run_index]));
            let endgroup = lines[run_index + 1..=error_index]
                .iter()
                .position(|line| line.contains("##[endgroup]"))
                .map(|offset| run_index + 1 + offset);
            start_index = endgroup.map_or(run_index + 1, |endgroup| endgroup + 1);
        }
        if start_index <= error_index {
            for line in &lines[start_index..=error_index] {
                append_log_line(&mut selected, line);
            }
        }
    } else {
        for line in &lines {
            append_log_line(&mut selected, line);
        }
    }
    while selected.first().is_some_and(|line| line.trim().is_empty()) {
        selected.remove(0);
    }
    while selected.last().is_some_and(|line| line.trim().is_empty()) {
        selected.pop();
    }
    if selected.is_empty() {
        return None;
    }
    Some(limit_log_excerpt(&selected))
}

fn append_log_line(out: &mut Vec<String>, line: &str) {
    let had_marker = line.contains("##[");
    let processed = replace_log_markers(line);
    if had_marker && processed.trim().is_empty() {
        return;
    }
    out.push(processed);
}

fn replace_log_markers(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(start) = rest.find("##[") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 3..];
        let Some(end) = after.find(']') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = &after[..end];
        rest = &after[end + 1..];
        if name == "error" {
            out.push_str("Error: ");
            rest = rest.trim_start();
        }
    }
    out.push_str(rest);
    out
}

fn limit_log_excerpt(lines: &[String]) -> String {
    let full = lines.join("\n");
    if full.chars().count() <= MAX_JOB_LOG_CHARS {
        return full;
    }
    let first = lines.first().map(String::as_str).unwrap_or("");
    let separator = "\n…\n";
    let prefix_chars = first.chars().count() + separator.chars().count();
    if prefix_chars >= MAX_JOB_LOG_CHARS {
        let mut cut: String = full.chars().take(MAX_JOB_LOG_CHARS - 1).collect();
        cut.push('…');
        return cut;
    }
    let budget = MAX_JOB_LOG_CHARS - prefix_chars;
    let mut tail_lines: Vec<&str> = Vec::new();
    let mut used = 0usize;
    for line in lines.iter().skip(1).rev() {
        let line_chars = line.chars().count();
        let need = line_chars + usize::from(!tail_lines.is_empty());
        if used + need <= budget {
            tail_lines.push(line);
            used += need;
        } else {
            break;
        }
    }
    tail_lines.reverse();
    let mut tail = tail_lines.join("\n");
    if tail.is_empty() {
        let last = lines.last().map(String::as_str).unwrap_or("");
        tail = last
            .chars()
            .rev()
            .take(budget)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
    }
    format!("{first}{separator}{tail}")
}

fn strip_log_timestamp(line: &str) -> &str {
    let trimmed = line.trim_start_matches(['\u{feff}', '\u{fffd}']);
    let bytes = trimmed.as_bytes();
    if bytes.len() < 20 {
        return line;
    }
    let digit = |index: usize| bytes[index].is_ascii_digit();
    if !(digit(0)
        && digit(1)
        && digit(2)
        && digit(3)
        && bytes[4] == b'-'
        && digit(5)
        && digit(6)
        && bytes[7] == b'-'
        && digit(8)
        && digit(9)
        && bytes[10] == b'T'
        && digit(11)
        && digit(12)
        && bytes[13] == b':'
        && digit(14)
        && digit(15)
        && bytes[16] == b':'
        && digit(17)
        && digit(18))
    {
        return line;
    }
    let mut index = 19;
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == start {
            return line;
        }
    }
    if index >= bytes.len() || bytes[index] != b'Z' {
        return line;
    }
    index += 1;
    if index < bytes.len() && bytes[index] == b' ' {
        index += 1;
    }
    &trimmed[index..]
}

fn strip_terminal_sequences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    let mut previous_esc = false;
                    for next in chars.by_ref() {
                        if next == '\u{07}' || (previous_esc && next == '\\') {
                            break;
                        }
                        previous_esc = next == '\u{1b}';
                    }
                }
                _ => {}
            }
            continue;
        }
        if ch == '\n' || ch == '\t' || !ch.is_control() {
            out.push(ch);
        }
    }
    out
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

    #[tokio::test]
    async fn pull_comments_agota_el_tiempo_y_no_deja_procesos() {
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
        let error = pull_comments_with_timeout(
            &cli,
            &repo,
            12,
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

    #[tokio::test]
    async fn failed_check_logs_agota_el_tiempo_marca_error_y_no_deja_procesos() {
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
        let mut checks = vec![FailedCheck {
            id: "check:CI/tests".to_owned(),
            name: "tests".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(1),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        }];
        let started = Instant::now();
        failed_check_logs_with_timeout(
            &cli,
            &repo,
            &mut checks,
            &cancel,
            Some(&procs),
            Duration::from_millis(500),
        )
        .await;
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(checks[0].log, None);
        assert!(checks[0].log_error);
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

    #[test]
    fn extracto_del_registro_lee_el_formato_real() {
        let raw = "\u{feff}2026-12-25T18:32:42.9610130Z ##[group]Run cargo clippy --locked\n2026-12-25T18:32:42.9611450Z shell: /bin/bash -e {0}\n2026-12-25T18:32:42.9611600Z env:\n2026-12-25T18:32:42.9611750Z   CARGO: x\n2026-12-25T18:32:42.9611900Z ##[endgroup]\n2026-12-25T18:32:43.0000000Z error[E0425]: no se encontró\n2026-12-25T18:32:44.0000000Z ##[error]Process completed with exit code 1.\n2026-12-25T18:32:44.1000000Z Post job cleanup.\n2026-12-25T18:32:44.2000000Z [command]/usr/bin/git status\n";
        assert_eq!(
            job_log_excerpt(raw).as_deref(),
            Some(
                "Run cargo clippy --locked\nerror[E0425]: no se encontró\nError: Process completed with exit code 1."
            )
        );
    }

    #[test]
    fn extracto_del_registro_convierte_varios_errores_y_conserva_grupos_sin_marca() {
        let raw = "2026-12-25T18:32:42.9610130Z ##[group]Run cargo test\n2026-12-25T18:32:42.9611450Z shell: /bin/bash -e {0}\n2026-12-25T18:32:42.9611900Z ##[endgroup]\n2026-12-25T18:32:43.0000000Z salida previa\n2026-12-25T18:32:43.1000000Z ##[group]Detalles\n2026-12-25T18:32:43.2000000Z ##[error]src/a.rs:1: error de compilación\n2026-12-25T18:32:43.3000000Z más detalle\n2026-12-25T18:32:43.4000000Z ##[endgroup]\n2026-12-25T18:32:44.0000000Z ##[error]Process completed with exit code 1.\n2026-12-25T18:32:44.1000000Z Post job cleanup.\n";
        assert_eq!(
            job_log_excerpt(raw).as_deref(),
            Some(
                "Run cargo test\nsalida previa\nDetalles\nError: src/a.rs:1: error de compilación\nmás detalle\nError: Process completed with exit code 1."
            )
        );
    }

    #[test]
    fn extracto_del_registro_sin_error_toma_el_texto_limpio() {
        let raw = "mitad de una línea sin fecha\n2026-12-25T18:32:42.9610130Z ##[group]grupo\n2026-12-25T18:32:43.0000000Z luego\n";
        assert_eq!(
            job_log_excerpt(raw).as_deref(),
            Some("mitad de una línea sin fecha\ngrupo\nluego")
        );
    }

    #[test]
    fn extracto_del_registro_largo_conserva_primera_linea_elipsis_y_final() {
        let mut raw = String::from("##[group]Run paso\n##[endgroup]\n");
        let mut body = Vec::new();
        for index in 0..1000 {
            let line = format!("línea {index} con texto");
            raw.push_str(&line);
            raw.push('\n');
            body.push(line);
        }
        raw.push_str("##[error]fin\n");
        let excerpt = job_log_excerpt(&raw).unwrap();
        assert!(
            excerpt.chars().count() <= 6000,
            "{}",
            excerpt.chars().count()
        );
        let mut parts = excerpt.split('\n');
        assert_eq!(parts.next(), Some("Run paso"));
        assert_eq!(parts.next(), Some("…"));
        let tail: Vec<&str> = parts.collect();
        assert_eq!(tail.last().copied(), Some("Error: fin"));
        assert!(tail.len() > 10);
        for line in &tail[..tail.len() - 1] {
            assert!(
                body.iter().any(|body_line| body_line == line),
                "línea partida: {line}"
            );
        }
        assert!(excerpt.contains("\nlínea "));
    }

    #[test]
    fn extracto_del_registro_largo_no_parte_caracteres() {
        let raw = format!(
            "##[group]Run paso\n##[endgroup]\n##[error]{}\n",
            "😀".repeat(7000)
        );
        let excerpt = job_log_excerpt(&raw).unwrap();
        assert_eq!(excerpt.chars().count(), 6000);
        assert!(excerpt.starts_with("Run paso\n…\n"));
        assert!(excerpt.ends_with('😀'));
    }

    #[test]
    fn extracto_del_registro_quita_secuencias_de_terminal_y_controles() {
        let raw = "\u{feff}2026-12-25T18:32:42.9610130Z \x1b[32m##[group]Run cargo test\x1b[0m\r\n2026-12-25T18:32:42.9611450Z shell: /bin/bash -e {0}\r\n2026-12-25T18:32:42.9611900Z ##[endgroup]\r\n2026-12-25T18:32:43.0000000Z \x1b]8;;https://example.test\x1b\\enlace\x1b]8;;\x1b\\ ok\u{0007}\u{0008}\n2026-12-25T18:32:44.0000000Z ##[error]\x1b[1mFalla\x1b[0m\n";
        assert_eq!(
            job_log_excerpt(raw).as_deref(),
            Some("Run cargo test\nenlace ok\nError: Falla")
        );
    }

    #[test]
    fn extracto_del_registro_vacio_devuelve_none() {
        for raw in [
            "",
            "\u{feff}",
            "\n\n",
            "2026-12-25T18:32:42.9610130Z   \n",
            "\x1b[31m\x1b[0m\n",
        ] {
            assert_eq!(job_log_excerpt(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn extracto_del_registro_empieza_a_mitad_de_linea() {
        let raw = "resto de una línea cortada\n2026-12-25T18:32:42.9610130Z ##[group]Run cargo test\n2026-12-25T18:32:42.9611450Z shell: /bin/bash -e {0}\n2026-12-25T18:32:42.9611900Z ##[endgroup]\n2026-12-25T18:32:43.0000000Z salida\n2026-12-25T18:32:44.0000000Z ##[error]Falla\n";
        assert_eq!(
            job_log_excerpt(raw).as_deref(),
            Some("Run cargo test\nsalida\nError: Falla")
        );
    }
}
