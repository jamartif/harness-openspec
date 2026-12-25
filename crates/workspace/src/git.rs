use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use harness_runner::{run, Ending, ProcessOutput, ProcessSpec};
use tokio_util::sync::CancellationToken;

use crate::workspace::{ChangeStatus, WorkspaceError};

const GIT_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_GIT_OUTPUT: usize = usize::MAX / 2;

#[derive(Debug, Clone)]
pub(crate) struct TreeEntry {
    pub mode: String,
    pub oid: String,
    pub path: Vec<u8>,
}

#[derive(Debug, Clone)]
pub(crate) struct NameStatusEntry {
    pub status: ChangeStatus,
    pub path: Vec<u8>,
    pub old_path: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub(crate) struct NumStatEntry {
    pub path: Vec<u8>,
    pub added: Option<u64>,
    pub deleted: Option<u64>,
}

#[derive(Debug, Clone)]
pub(crate) struct RawEntry {
    pub path: Vec<u8>,
    pub old_mode: String,
    pub new_mode: String,
}

pub(crate) struct GitContext {
    pub root: PathBuf,
}

impl GitContext {
    pub fn git_dir(&self) -> PathBuf {
        self.root.join("git")
    }

    pub fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    pub async fn copy(&self, args: &[OsString]) -> Result<Vec<u8>, WorkspaceError> {
        self.copy_with(&[], args).await
    }

    pub async fn copy_with(
        &self,
        extra: &[OsString],
        args: &[OsString],
    ) -> Result<Vec<u8>, WorkspaceError> {
        let mut full = self.copy_prefix();
        full.extend(extra.iter().cloned());
        full.extend(args.iter().cloned());
        let cancel = CancellationToken::new();
        execute(&self.work(), copy_env(), &full, &cancel, None).await
    }

    pub async fn copy_with_index(
        &self,
        index_file: &Path,
        extra: &[OsString],
        args: &[OsString],
    ) -> Result<Vec<u8>, WorkspaceError> {
        let mut full = self.copy_prefix();
        full.extend(extra.iter().cloned());
        full.extend(args.iter().cloned());
        let mut env = copy_env();
        env.push((
            OsString::from("GIT_INDEX_FILE"),
            index_file.as_os_str().to_os_string(),
        ));
        let cancel = CancellationToken::new();
        execute(&self.work(), env, &full, &cancel, None).await
    }

    fn copy_prefix(&self) -> Vec<OsString> {
        vec![
            opt_path("--git-dir=", &self.git_dir()),
            opt_path("--work-tree=", &self.work()),
            OsString::from("-c"),
            OsString::from("core.hooksPath=/dev/null"),
            OsString::from("-c"),
            OsString::from("core.fsmonitor=false"),
        ]
    }

    pub async fn resolve_commit(&self, commit: &str) -> Result<String, WorkspaceError> {
        if commit.is_empty() || commit.starts_with('-') {
            return Err(WorkspaceError::Git(format!("commit no válido: {commit}")));
        }
        let spec = OsString::from(format!("{commit}^{{commit}}"));
        let out = self
            .copy(&[
                OsString::from("rev-parse"),
                OsString::from("--verify"),
                OsString::from("--quiet"),
                spec,
            ])
            .await?;
        let hash = String::from_utf8_lossy(&out).trim().to_string();
        if hash.is_empty() {
            return Err(WorkspaceError::Git(format!(
                "no se encontró el commit {commit}"
            )));
        }
        Ok(hash)
    }

    pub async fn rev_parse_head(&self) -> Result<String, WorkspaceError> {
        let out = self
            .copy(&[
                OsString::from("rev-parse"),
                OsString::from("--verify"),
                OsString::from("HEAD"),
            ])
            .await?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    pub async fn entries_at(&self, commit: &str) -> Result<Vec<TreeEntry>, WorkspaceError> {
        let out = self
            .copy(&[
                OsString::from("ls-tree"),
                OsString::from("-r"),
                OsString::from("-z"),
                OsString::from(commit),
            ])
            .await?;
        parse_ls_tree(&out)
    }

    pub async fn head_entries(&self) -> Result<Vec<TreeEntry>, WorkspaceError> {
        self.entries_at("HEAD").await
    }

    pub async fn empty_tree(&self) -> Result<String, WorkspaceError> {
        let out = self
            .copy(&[
                OsString::from("hash-object"),
                OsString::from("-t"),
                OsString::from("tree"),
                OsString::from("/dev/null"),
            ])
            .await?;
        let oid = String::from_utf8_lossy(&out).trim().to_string();
        if oid.is_empty() {
            return Err(WorkspaceError::Git(
                "git hash-object no devolvió el árbol vacío".to_string(),
            ));
        }
        Ok(oid)
    }

    pub async fn cat_file_blob(&self, oid: &str) -> Result<Vec<u8>, WorkspaceError> {
        self.copy(&[
            OsString::from("cat-file"),
            OsString::from("blob"),
            OsString::from(oid),
        ])
        .await
    }
}

pub(crate) fn source_args(source: &Path, args: &[OsString]) -> Vec<OsString> {
    let mut full = vec![
        OsString::from("-C"),
        source.as_os_str().to_os_string(),
        OsString::from("--no-optional-locks"),
    ];
    full.extend(args.iter().cloned());
    full
}

pub(crate) async fn run_source(
    source: &Path,
    args: &[OsString],
) -> Result<Vec<u8>, WorkspaceError> {
    let full = source_args(source, args);
    let cancel = CancellationToken::new();
    execute(source, source_env(), &full, &cancel, None).await
}

/// Ejecuta git sobre el repositorio del usuario y devuelve el resultado en bruto,
/// con su código, salida y error, sin meter la orden en el error.
pub(crate) async fn run_source_output(
    source: &Path,
    args: &[OsString],
    cancel: &CancellationToken,
    timeout: Duration,
    proc_dir: Option<&Path>,
) -> Result<ProcessOutput, WorkspaceError> {
    let full = source_args(source, args);
    execute_raw(
        source,
        source_env(),
        &full,
        cancel,
        timeout,
        MAX_GIT_OUTPUT,
        proc_dir,
    )
    .await
}

pub(crate) async fn run_plain_copy(
    cwd: &Path,
    args: &[OsString],
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<Vec<u8>, WorkspaceError> {
    execute(cwd, copy_env(), args, cancel, proc_dir).await
}

pub(crate) fn opt_path(prefix: &str, path: &Path) -> OsString {
    let mut bytes = prefix.as_bytes().to_vec();
    bytes.extend_from_slice(path.as_os_str().as_bytes());
    OsString::from_vec(bytes)
}

async fn execute_raw(
    cwd: &Path,
    env: Vec<(OsString, OsString)>,
    args: &[OsString],
    cancel: &CancellationToken,
    timeout: Duration,
    max_output_bytes: usize,
    proc_dir: Option<&Path>,
) -> Result<ProcessOutput, WorkspaceError> {
    let spec = ProcessSpec {
        program: locate_git(),
        args: args.to_vec(),
        cwd: cwd.to_path_buf(),
        env,
        stdin: None,
        timeout,
        max_output_bytes,
        proc_dir: proc_dir.map(Path::to_path_buf),
    };
    run(spec, cancel).await.map_err(WorkspaceError::Io)
}

async fn execute(
    cwd: &Path,
    env: Vec<(OsString, OsString)>,
    args: &[OsString],
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<Vec<u8>, WorkspaceError> {
    let output = execute_raw(
        cwd,
        env,
        args,
        cancel,
        GIT_TIMEOUT,
        MAX_GIT_OUTPUT,
        proc_dir,
    )
    .await?;
    match output.ending {
        Ending::Exited(Some(0)) => Ok(output.stdout),
        Ending::Exited(code) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let detail = if !stderr.trim().is_empty() {
                stderr.trim()
            } else {
                stdout.trim()
            };
            let summary = args
                .iter()
                .map(|arg| arg.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ");
            Err(WorkspaceError::Git(format!(
                "git {summary} terminó con {code:?}: {detail}"
            )))
        }
        Ending::TimedOut => Err(WorkspaceError::Git(format!(
            "git superó el límite de tiempo: {}",
            args.iter()
                .map(|arg| arg.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ")
        ))),
        Ending::Cancelled => Err(WorkspaceError::Cancelled),
        Ending::Stopped => Err(WorkspaceError::Git(format!(
            "git se detuvo inesperadamente: {}",
            args.iter()
                .map(|arg| arg.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ")
        ))),
    }
}

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    for fixed in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs.push(PathBuf::from(fixed));
    }
    let mut unique = Vec::new();
    for dir in dirs {
        if !unique.contains(&dir) {
            unique.push(dir);
        }
    }
    unique
}

pub(crate) fn search_path() -> OsString {
    let dirs = search_dirs();
    std::env::join_paths(dirs).unwrap_or_else(|_| OsString::from("/usr/bin:/bin"))
}

pub(crate) fn locate_git() -> PathBuf {
    for dir in search_dirs() {
        let candidate = dir.join("git");
        if let Ok(meta) = std::fs::metadata(&candidate) {
            if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
                return candidate;
            }
        }
    }
    PathBuf::from("git")
}

fn base_env() -> Vec<(OsString, OsString)> {
    std::env::vars_os()
        .filter(|(key, _)| key.as_bytes() != b"PATH")
        .collect()
}

fn copy_env() -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = base_env()
        .into_iter()
        .filter(|(key, _)| !key.as_bytes().starts_with(b"GIT_"))
        .collect();
    env.push((OsString::from("PATH"), search_path()));
    env.push((
        OsString::from("GIT_CONFIG_GLOBAL"),
        OsString::from("/dev/null"),
    ));
    env.push((OsString::from("GIT_CONFIG_NOSYSTEM"), OsString::from("1")));
    env.push((OsString::from("GIT_TERMINAL_PROMPT"), OsString::from("0")));
    env
}

fn source_env() -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = base_env()
        .into_iter()
        .filter(|(key, _)| {
            let bytes = key.as_bytes();
            if !bytes.starts_with(b"GIT_") {
                return true;
            }
            matches!(
                bytes,
                b"GIT_CONFIG_GLOBAL" | b"GIT_CONFIG_SYSTEM" | b"GIT_CONFIG_NOSYSTEM"
            )
        })
        .collect();
    env.push((OsString::from("PATH"), search_path()));
    env.push((OsString::from("GIT_TERMINAL_PROMPT"), OsString::from("0")));
    env
}

pub(crate) fn parse_ls_tree(bytes: &[u8]) -> Result<Vec<TreeEntry>, WorkspaceError> {
    let mut entries = Vec::new();
    for record in bytes.split(|byte| *byte == 0) {
        if record.is_empty() {
            continue;
        }
        let Some(tab) = record.iter().position(|byte| *byte == b'\t') else {
            return Err(WorkspaceError::Git(
                "salida de ls-tree inesperada".to_string(),
            ));
        };
        let header = String::from_utf8_lossy(&record[..tab]);
        let mut parts = header.split_whitespace();
        let mode = parts.next().unwrap_or_default().to_string();
        let _kind = parts.next();
        let oid = parts.next().unwrap_or_default().to_string();
        if mode.is_empty() || oid.is_empty() {
            return Err(WorkspaceError::Git(
                "salida de ls-tree inesperada".to_string(),
            ));
        }
        entries.push(TreeEntry {
            mode,
            oid,
            path: record[tab + 1..].to_vec(),
        });
    }
    Ok(entries)
}

pub(crate) fn parse_name_status_z(bytes: &[u8]) -> Result<Vec<NameStatusEntry>, WorkspaceError> {
    let fields: Vec<&[u8]> = bytes
        .split(|byte| *byte == 0)
        .filter(|field| !field.is_empty())
        .collect();
    let mut entries = Vec::new();
    let mut index = 0;
    while index < fields.len() {
        let status_text = fields[index];
        index += 1;
        let Some(first_path) = fields.get(index) else {
            return Err(WorkspaceError::Git(
                "salida de diff --name-status inesperada".to_string(),
            ));
        };
        index += 1;
        let code = status_text.first().copied().unwrap_or(b'M');
        let status = match code {
            b'A' => ChangeStatus::Added,
            b'D' => ChangeStatus::Deleted,
            b'R' => ChangeStatus::Renamed,
            b'C' => ChangeStatus::Added,
            _ => ChangeStatus::Modified,
        };
        let (path, old_path) = if code == b'R' || code == b'C' {
            let Some(second_path) = fields.get(index) else {
                return Err(WorkspaceError::Git(
                    "salida de diff --name-status inesperada".to_string(),
                ));
            };
            index += 1;
            (
                (*second_path).to_vec(),
                if code == b'R' {
                    Some((*first_path).to_vec())
                } else {
                    None
                },
            )
        } else {
            ((*first_path).to_vec(), None)
        };
        entries.push(NameStatusEntry {
            status,
            path,
            old_path,
        });
    }
    Ok(entries)
}

pub(crate) fn parse_numstat_z(bytes: &[u8]) -> Result<Vec<NumStatEntry>, WorkspaceError> {
    let fields: Vec<&[u8]> = bytes.split(|byte| *byte == 0).collect();
    let mut entries = Vec::new();
    let mut index = 0;
    while index < fields.len() {
        let header = fields[index];
        index += 1;
        if header.is_empty() {
            continue;
        }
        let mut parts = header.splitn(3, |byte| *byte == b'\t');
        let added_raw = parts.next().unwrap_or_default();
        let deleted_raw = parts.next().ok_or_else(|| {
            WorkspaceError::Git("salida de diff --numstat inesperada".to_string())
        })?;
        let rest = parts.next().ok_or_else(|| {
            WorkspaceError::Git("salida de diff --numstat inesperada".to_string())
        })?;
        let path = if rest.is_empty() {
            if fields.get(index).is_none() {
                return Err(WorkspaceError::Git(
                    "salida de diff --numstat inesperada".to_string(),
                ));
            }
            let Some(new_path) = fields.get(index + 1) else {
                return Err(WorkspaceError::Git(
                    "salida de diff --numstat inesperada".to_string(),
                ));
            };
            index += 2;
            (*new_path).to_vec()
        } else {
            rest.to_vec()
        };
        let (added, deleted) = if added_raw == b"-" || deleted_raw == b"-" {
            (None, None)
        } else {
            let added = std::str::from_utf8(added_raw)
                .ok()
                .and_then(|text| text.parse::<u64>().ok())
                .ok_or_else(|| {
                    WorkspaceError::Git("salida de diff --numstat inesperada".to_string())
                })?;
            let deleted = std::str::from_utf8(deleted_raw)
                .ok()
                .and_then(|text| text.parse::<u64>().ok())
                .ok_or_else(|| {
                    WorkspaceError::Git("salida de diff --numstat inesperada".to_string())
                })?;
            (Some(added), Some(deleted))
        };
        entries.push(NumStatEntry {
            path,
            added,
            deleted,
        });
    }
    Ok(entries)
}

pub(crate) fn parse_raw_z(bytes: &[u8]) -> Result<Vec<RawEntry>, WorkspaceError> {
    let fields: Vec<&[u8]> = bytes
        .split(|byte| *byte == 0)
        .filter(|field| !field.is_empty())
        .collect();
    let mut entries = Vec::new();
    let mut index = 0;
    while index < fields.len() {
        let header = fields[index];
        index += 1;
        let header = header
            .strip_prefix(b":")
            .ok_or_else(|| WorkspaceError::Git("salida de diff --raw inesperada".to_string()))?;
        let text = String::from_utf8_lossy(header);
        let mut parts = text.split_whitespace();
        let old_mode = parts.next().unwrap_or_default().to_string();
        let new_mode = parts.next().unwrap_or_default().to_string();
        let _old_oid = parts.next();
        let _new_oid = parts.next();
        let status = parts.next().unwrap_or("M");
        if old_mode.is_empty() || new_mode.is_empty() {
            return Err(WorkspaceError::Git(
                "salida de diff --raw inesperada".to_string(),
            ));
        }
        let code = status.as_bytes().first().copied().unwrap_or(b'M');
        let Some(first_path) = fields.get(index) else {
            return Err(WorkspaceError::Git(
                "salida de diff --raw inesperada".to_string(),
            ));
        };
        index += 1;
        let path = if code == b'R' || code == b'C' {
            let Some(second_path) = fields.get(index) else {
                return Err(WorkspaceError::Git(
                    "salida de diff --raw inesperada".to_string(),
                ));
            };
            index += 1;
            (*second_path).to_vec()
        } else {
            (*first_path).to_vec()
        };
        entries.push(RawEntry {
            path,
            old_mode,
            new_mode,
        });
    }
    Ok(entries)
}

pub(crate) fn parse_nul_paths(bytes: &[u8]) -> Vec<Vec<u8>> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|field| !field.is_empty())
        .map(|field| field.to_vec())
        .collect()
}

pub(crate) fn bytes_to_path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes.to_vec()))
}

pub(crate) fn bytes_to_string_trim_slash(bytes: &[u8]) -> String {
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == b'/' {
        end -= 1;
    }
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

pub(crate) fn path_to_string(path: &Path) -> String {
    path.as_os_str().to_string_lossy().into_owned()
}

pub(crate) fn components_of(path: &Path) -> VecDeque<OsString> {
    let mut queue = VecDeque::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => queue.push_back(part.to_os_string()),
            Component::ParentDir => queue.push_back(OsString::from("..")),
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    queue
}
