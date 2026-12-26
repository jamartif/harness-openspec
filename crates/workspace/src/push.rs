//! Remotos del repositorio del usuario y subida de la rama entregada.

use std::ffi::OsString;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use harness_runner::{Ending, ProcessOutput};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::git::{run_source, run_source_output};
use crate::workspace::WorkspaceError;

const PUSH_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_DETAIL_LINES: usize = 20;
const MAX_DETAIL_CHARS: usize = 2000;

/// Remoto configurado en el repositorio, con la dirección ya limpia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub name: String,
    pub url: String,
}

/// Motivo por el que falla una subida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PushReason {
    Auth,
    /// El remoto ya tiene la rama con otro contenido.
    Rejected,
    /// El remoto no la acepta: reglas, permisos o un hook suyo.
    Refused,
    Network,
    Hook,
    BranchMissing,
    TimedOut,
    Cancelled,
    Other,
}

/// Error propio de la subida, con lo que git dijo ya limpio de credenciales.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushError {
    pub reason: PushReason,
    pub detail: String,
}

impl PushError {
    fn new(reason: PushReason, detail: impl AsRef<str>) -> Self {
        Self {
            reason,
            detail: clean_detail(detail.as_ref()),
        }
    }
}

impl fmt::Display for PushError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detail.is_empty() {
            write!(f, "{:?}", self.reason)
        } else {
            write!(f, "{:?}: {}", self.reason, self.detail)
        }
    }
}

impl std::error::Error for PushError {}

/// Quita `usuario:clave@` de las direcciones `scheme://…@…` que haya en el texto.
pub fn strip_credentials(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find("://") {
        let split = position + 3;
        result.push_str(&rest[..split]);
        let after = &rest[split..];
        let end = after
            // Una clave puede llevar casi cualquier signo: mejor quitar de más.
            .find(|ch: char| ch == '/' || ch.is_whitespace())
            .unwrap_or(after.len());
        let authority = &after[..end];
        if let Some(at) = authority.rfind('@') {
            result.push_str(&authority[at + 1..]);
        } else {
            result.push_str(authority);
        }
        rest = &after[end..];
    }
    result.push_str(rest);
    result
}

pub(crate) fn clean_detail(raw: &str) -> String {
    let sanitized = hide_github_tokens(&strip_credentials(raw));
    let lines: Vec<&str> = sanitized.lines().collect();
    let start = lines.len().saturating_sub(MAX_DETAIL_LINES);
    let mut detail = lines[start..].join("\n");
    detail = detail.trim().to_owned();
    let chars = detail.chars().count();
    if chars > MAX_DETAIL_CHARS {
        detail = detail.chars().skip(chars - MAX_DETAIL_CHARS).collect();
    }
    detail
}

fn hide_github_tokens(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut result = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    while index < bytes.len() {
        if let Some(end) = github_token_end(bytes, index) {
            result.push_str(&text[copied..index]);
            result.push_str("***");
            index = end;
            copied = end;
        } else {
            index += text[index..].chars().next().map_or(1, char::len_utf8);
        }
    }
    result.push_str(&text[copied..]);
    result
}

fn github_token_end(bytes: &[u8], start: usize) -> Option<usize> {
    let rest = &bytes[start..];
    let prefix_len = if starts_with_ignore_ascii_case(rest, b"github_pat_") {
        11
    } else if rest.len() >= 4
        && rest[0].eq_ignore_ascii_case(&b'g')
        && rest[1].eq_ignore_ascii_case(&b'h')
        && rest[2].is_ascii_alphabetic()
        && rest[3] == b'_'
    {
        4
    } else {
        return None;
    };
    let mut end = start + prefix_len;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    (end > start + prefix_len).then_some(end)
}

fn starts_with_ignore_ascii_case(bytes: &[u8], prefix: &[u8]) -> bool {
    bytes.len() >= prefix.len()
        && bytes[..prefix.len()]
            .iter()
            .zip(prefix)
            .all(|(byte, expected)| byte.eq_ignore_ascii_case(expected))
}

/// Clasifica la salida de git; en la duda, `Other`.
fn classify(raw: &str) -> PushReason {
    let text = raw.to_lowercase();
    if text.contains("src refspec") && text.contains("does not match any") {
        return PushReason::BranchMissing;
    }
    if text.contains("[remote rejected]") {
        return PushReason::Refused;
    }
    // Un hook local corta la subida sin que git llegue a hablar con el remoto.
    let reached_remote = text.lines().any(|line| {
        ["fatal:", "remote:", "error: rpc failed", "send-pack:"]
            .iter()
            .any(|start| line.trim_start().starts_with(start))
    });
    if text.contains("failed to push some refs") && !text.contains("[rejected]") && !reached_remote
    {
        return PushReason::Hook;
    }
    if text.contains("authentication failed")
        || text.contains("invalid username or password")
        || text.contains("could not read username")
        || text.contains("could not read password")
        || text.contains("terminal prompts disabled")
        || text.contains("permission denied")
        || text.contains("publickey")
        || text.contains("access denied")
        || text.contains("repository not found")
        || text.contains("returned error: 401")
        || text.contains("returned error: 403")
    {
        return PushReason::Auth;
    }
    if text.contains("could not resolve host")
        || text.contains("failed to connect")
        || text.contains("couldn't connect to server")
        || text.contains("could not connect")
        || text.contains("connection refused")
        || text.contains("connection timed out")
        || text.contains("operation timed out")
        || text.contains("network is unreachable")
        || text.contains("no route to host")
        || text.contains("connection reset")
        || text.contains("unable to access")
        || text.contains("could not read from remote repository")
        || text.contains("does not appear to be a git repository")
        || text.contains("remote end hung up unexpectedly")
    {
        return PushReason::Network;
    }
    if text.contains("rejected")
        || text.contains("non-fast-forward")
        || text.contains("fetch first")
        || text.contains("failed to push some refs")
        || text.contains("updates were rejected")
    {
        return PushReason::Rejected;
    }
    PushReason::Other
}

/// Lista los remotos del repositorio con la dirección limpia de credenciales.
pub async fn list_remotes(repo: &Path) -> Vec<Remote> {
    let output = match run_source(repo, &[OsString::from("remote")]).await {
        Ok(output) => output,
        Err(_) => return Vec::new(),
    };
    let mut names: Vec<String> = String::from_utf8_lossy(&output)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    names.sort();
    names.sort_by_key(|name| if name == "origin" { 0 } else { 1 });
    let mut remotes = Vec::new();
    for name in names {
        let url_output = match run_source(
            repo,
            &[
                OsString::from("remote"),
                OsString::from("get-url"),
                OsString::from("--push"),
                OsString::from("--"),
                OsString::from(&name),
            ],
        )
        .await
        {
            Ok(output) => output,
            Err(_) => continue,
        };
        let raw = String::from_utf8_lossy(&url_output).trim().to_owned();
        if raw.is_empty() {
            continue;
        }
        let url = strip_credentials(&raw);
        if url.is_empty() {
            continue;
        }
        remotes.push(Remote { name, url });
    }
    remotes
}

fn invalid_ref_name(name: &str) -> bool {
    name.chars().any(|ch| ch.is_whitespace() || ch.is_control())
        || name.contains("..")
        || name.contains(':')
        || name.contains('~')
        || name.contains('^')
        || name.contains('?')
        || name.contains('*')
        || name.contains('[')
        || name.contains('\\')
        || name.contains("@{")
        || name.ends_with('/')
        || name.ends_with('.')
        || name.ends_with(".lock")
}

fn validate_target(target: &str) -> Result<(), PushError> {
    let invalid = || {
        PushError::new(
            PushReason::Other,
            "La rama de destino no es un nombre válido.",
        )
    };
    if !target.starts_with("harness/")
        || target.len() <= "harness/".len()
        || invalid_ref_name(target)
    {
        return Err(invalid());
    }
    Ok(())
}

fn validate_branch(branch: &str) -> Result<(), PushError> {
    if branch.is_empty()
        || branch.starts_with('-')
        || branch.starts_with('.')
        || branch.starts_with('/')
        || branch.contains("//")
        || invalid_ref_name(branch)
    {
        return Err(PushError::new(
            PushReason::Other,
            "La rama no es un nombre válido.",
        ));
    }
    Ok(())
}

async fn check_remote(repo: &Path, remote: &str) -> Result<(), PushError> {
    let missing = || {
        PushError::new(
            PushReason::Other,
            "El remoto no está en la lista del repositorio.",
        )
    };
    if remote.is_empty() || remote.starts_with('-') {
        return Err(missing());
    }
    let remotes = list_remotes(repo).await;
    if !remotes.iter().any(|candidate| candidate.name == remote) {
        return Err(missing());
    }
    Ok(())
}

async fn resolve_branch(repo: &Path, branch: &str) -> Result<String, PushError> {
    let branch_ref = format!("refs/heads/{branch}");
    let commit = match run_source(
        repo,
        &[
            OsString::from("rev-parse"),
            OsString::from("--verify"),
            OsString::from("--quiet"),
            OsString::from(format!("{branch_ref}^{{commit}}")),
        ],
    )
    .await
    {
        Ok(output) => String::from_utf8_lossy(&output).trim().to_owned(),
        Err(WorkspaceError::Cancelled) => {
            return Err(PushError::new(PushReason::Cancelled, ""));
        }
        Err(WorkspaceError::Git(_)) => {
            return Err(PushError::new(PushReason::BranchMissing, ""));
        }
        Err(err) => {
            return Err(PushError::new(PushReason::Other, err.to_string()));
        }
    };
    if commit.is_empty() {
        return Err(PushError::new(PushReason::BranchMissing, ""));
    }
    Ok(commit)
}

async fn run_git_output(
    repo: &Path,
    args: &[OsString],
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<ProcessOutput, PushError> {
    match run_source_output(repo, args, cancel, PUSH_TIMEOUT, proc_dir).await {
        Ok(output) => Ok(output),
        Err(WorkspaceError::Cancelled) => Err(PushError::new(PushReason::Cancelled, "")),
        Err(err) => Err(PushError::new(PushReason::Other, err.to_string())),
    }
}

fn combined_output(output: &ProcessOutput) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    format!("{stdout}\n{stderr}")
}

fn failure_from_ending(output: &ProcessOutput, combined: &str) -> Option<PushError> {
    match output.ending {
        Ending::Exited(Some(0)) => None,
        Ending::TimedOut => Some(PushError::new(PushReason::TimedOut, combined)),
        Ending::Cancelled => Some(PushError::new(PushReason::Cancelled, "")),
        Ending::Stopped => Some(PushError::new(PushReason::Other, combined)),
        Ending::Exited(_) => {
            let reason = classify(combined);
            Some(PushError::new(reason, combined))
        }
    }
}

/// Sube la rama base solo si el remoto todavía no tiene ninguna rama.
/// Devuelve `true` si la ha subido y `false` si el remoto ya tenía ramas.
pub async fn push_base_if_empty(
    repo: &Path,
    remote: &str,
    branch: &str,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<bool, PushError> {
    validate_branch(branch)?;
    check_remote(repo, remote).await?;
    if cancel.is_cancelled() {
        return Err(PushError::new(PushReason::Cancelled, ""));
    }

    let list_args = vec![
        OsString::from("ls-remote"),
        OsString::from("--heads"),
        OsString::from("--"),
        OsString::from(remote),
    ];
    let list_output = run_git_output(repo, &list_args, cancel, proc_dir).await?;
    let list_combined = combined_output(&list_output);
    if let Some(err) = failure_from_ending(&list_output, &list_combined) {
        return Err(err);
    }
    if String::from_utf8_lossy(&list_output.stdout)
        .lines()
        .any(|line| !line.trim().is_empty())
    {
        return Ok(false);
    }

    let _commit = resolve_branch(repo, branch).await?;
    let branch_ref = format!("refs/heads/{branch}");
    let args = vec![
        OsString::from("push"),
        OsString::from("--porcelain"),
        OsString::from("--no-follow-tags"),
        OsString::from("--recurse-submodules=no"),
        OsString::from("--"),
        OsString::from(remote),
        OsString::from(format!("{branch_ref}:{branch_ref}")),
    ];
    let output = run_git_output(repo, &args, cancel, proc_dir).await?;
    let combined = combined_output(&output);
    if let Some(err) = failure_from_ending(&output, &combined) {
        return Err(err);
    }
    Ok(true)
}

/// Sube `refs/heads/<branch>` al remoto tal como está, sin forzar ni tocar
/// etiquetas u otras ramas. Devuelve el commit que tenía la rama al subirla.
pub async fn push_branch(
    repo: &Path,
    remote: &str,
    branch: &str,
    target: &str,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<String, PushError> {
    if !branch.starts_with("harness/") || branch.len() <= "harness/".len() {
        return Err(PushError::new(
            PushReason::Other,
            "La rama no empieza por «harness/».",
        ));
    }
    validate_target(target)?;
    check_remote(repo, remote).await?;
    if cancel.is_cancelled() {
        return Err(PushError::new(PushReason::Cancelled, ""));
    }

    let commit = resolve_branch(repo, branch).await?;
    let branch_ref = format!("refs/heads/{branch}");
    let target_ref = format!("refs/heads/{target}");
    let args = vec![
        OsString::from("push"),
        OsString::from("--porcelain"),
        OsString::from("--no-follow-tags"),
        OsString::from("--recurse-submodules=no"),
        OsString::from("--"),
        OsString::from(remote),
        OsString::from(format!("{branch_ref}:{target_ref}")),
    ];
    let output = run_git_output(repo, &args, cancel, proc_dir).await?;
    let combined = combined_output(&output);
    if let Some(err) = failure_from_ending(&output, &combined) {
        return Err(err);
    }
    Ok(commit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clasifica_textos_reales_de_git() {
        let rejected = "To /tmp/remoto.git\n!\
            \trefs/heads/harness/1:refs/heads/harness/1\t[rejected] (fetch first)\nDone\n\
            error: failed to push some refs to '/tmp/remoto.git'\n\
            hint: Updates were rejected because the remote contains work that you do not\n";
        assert_eq!(classify(rejected), PushReason::Rejected);

        let hook = "motivo del hook\n\
            error: failed to push some refs to '/tmp/remoto.git'";
        assert_eq!(classify(hook), PushReason::Hook);

        let remote_hook = "!\
            \trefs/heads/harness/1:refs/heads/harness/1\t[remote rejected] (pre-receive hook declined)\n\
            error: failed to push some refs to 'github.com:o/r.git'";
        assert_eq!(classify(remote_hook), PushReason::Refused);

        let rules = "remote: error: GH013: Repository rule violations found\n!\
            \trefs/heads/harness/1:refs/heads/harness/1\t[remote rejected] (push declined due to repository rule violations)\n\
            error: failed to push some refs to 'https://github.com/o/r.git'";
        assert_eq!(classify(rules), PushReason::Refused);

        let cut = "error: RPC failed; curl 56 Recv failure: Connection reset by peer\n\
            fatal: the remote end hung up unexpectedly\n\
            error: failed to push some refs to 'https://github.com/o/r.git'";
        assert_eq!(classify(cut), PushReason::Network);

        let missing = "error: src refspec refs/heads/harness/nope does not match any\n\
            error: failed to push some refs to '/tmp/remoto.git'";
        assert_eq!(classify(missing), PushReason::BranchMissing);

        for auth in [
            "remote: Invalid username or password.\n\
             fatal: Authentication failed for 'https://github.com/o/r.git/'",
            "git@github.com: Permission denied (publickey).\n\
             fatal: Could not read from remote repository.",
            "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
            "remote: Repository not found.\n\
             fatal: repository 'https://github.com/o/r.git/' not found",
            "fatal: unable to access 'https://github.com/o/r.git/': The requested URL returned error: 403",
        ] {
            assert_eq!(classify(auth), PushReason::Auth, "{auth}");
        }

        for network in [
            "fatal: unable to access 'https://127.0.0.1:1/repo.git/': Failed to connect to 127.0.0.1 port 1 after 0 ms: Could not connect to server",
            "fatal: unable to access 'https://github.com/o/r.git/': Could not resolve host: github.com",
            "ssh: connect to host github.com port 22: Connection refused\n\
             fatal: Could not read from remote repository.",
            "fatal: '/tmp/noexiste.git' does not appear to be a git repository\n\
             fatal: Could not read from remote repository.\n\n\
             Please make sure you have the correct access rights\n\
             and the repository exists.",
        ] {
            assert_eq!(classify(network), PushReason::Network, "{network}");
        }

        assert_eq!(classify("algo raro pasó"), PushReason::Other);
    }

    #[test]
    fn detail_limpia_credenciales_y_limita_lineas_y_caracteres() {
        let raw = format!(
            "fatal: Authentication failed for 'https://usuario:secreto@github.com/O/R.git/'\n\
             remote: https://otro:clave@gitlab.com/G/R.git no\n{}",
            (1..=30)
                .map(|index| format!("línea {index}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let detail = clean_detail(&raw);
        assert!(!detail.contains("usuario"));
        assert!(!detail.contains("secreto"));
        assert!(!detail.contains("otro:clave"));
        assert_eq!(detail.lines().count(), 20);
        assert!(detail.contains("línea 30"));

        let auth = clean_detail(
            "fatal: Authentication failed for 'https://usuario:secreto@github.com/O/R.git/'",
        );
        assert!(!auth.contains("usuario"));
        assert!(!auth.contains("secreto"));
        assert!(auth.contains("https://github.com/O/R.git/"));

        for clave in ["a,b", "a)b", "a;b", "a'b", "a]b", "a@b"] {
            let limpio = clean_detail(&format!("fatal: 'https://yo:{clave}@host/r.git/' falla"));
            assert_eq!(limpio, "fatal: 'https://host/r.git/' falla");
        }

        let long = "x".repeat(3000);
        assert_eq!(clean_detail(&long).chars().count(), MAX_DETAIL_CHARS);
        assert_eq!(
            strip_credentials("ssh://git@github.com/O/R"),
            "ssh://github.com/O/R"
        );
        assert_eq!(
            strip_credentials("git@github.com:O/R.git"),
            "git@github.com:O/R.git"
        );
    }
}
