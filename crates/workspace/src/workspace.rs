use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::git::{
    bytes_to_string_trim_slash, opt_path, parse_name_status_z, parse_nul_paths, run_plain_copy,
    run_source, GitContext,
};
use crate::shield;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub base_commit: String,
    pub dirty: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ChangeStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub path: String,
    pub status: ChangeStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffSummary {
    pub patch: String,
    pub files: Vec<ChangedFile>,
}

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("no es un repositorio git: {}", .0.display())]
    NotARepository(PathBuf),
    #[error("el repositorio no tiene commits")]
    NoCommits,
    #[error("no existe la rama {0}")]
    BranchNotFound(String),
    #[error("la rama {0} ya existe con otro contenido")]
    BranchExists(String),
    #[error("error de git: {0}")]
    Git(String),
    #[error("error de archivos: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
}

impl Workspace {
    pub async fn create(
        root: impl AsRef<Path>,
        source_repo: impl AsRef<Path>,
        base_branch: &str,
        run_branch: &str,
    ) -> Result<(Self, SourceInfo), WorkspaceError> {
        if base_branch.is_empty() || base_branch.starts_with('-') {
            return Err(WorkspaceError::BranchNotFound(base_branch.to_string()));
        }
        if run_branch.is_empty() || run_branch.starts_with('-') {
            return Err(WorkspaceError::Git(format!(
                "nombre de rama no válido: {run_branch}"
            )));
        }

        let source_path = source_repo.as_ref().to_path_buf();
        let source = fs::canonicalize(&source_path)
            .map_err(|_| WorkspaceError::NotARepository(source_path.clone()))?;

        match run_source(
            &source,
            &[OsString::from("rev-parse"), OsString::from("--git-dir")],
        )
        .await
        {
            Ok(_) => {}
            Err(WorkspaceError::Git(_)) => {
                return Err(WorkspaceError::NotARepository(source));
            }
            Err(err) => return Err(err),
        }

        match run_source(
            &source,
            &[
                OsString::from("rev-parse"),
                OsString::from("--verify"),
                OsString::from("--quiet"),
                OsString::from("HEAD^{commit}"),
            ],
        )
        .await
        {
            Ok(_) => {}
            Err(WorkspaceError::Git(_)) => return Err(WorkspaceError::NoCommits),
            Err(err) => return Err(err),
        }

        let branch_ref = format!("refs/heads/{base_branch}");
        match run_source(
            &source,
            &[
                OsString::from("show-ref"),
                OsString::from("--verify"),
                OsString::from("--quiet"),
                OsString::from(&branch_ref),
            ],
        )
        .await
        {
            Ok(_) => {}
            Err(WorkspaceError::Git(_)) => {
                return Err(WorkspaceError::BranchNotFound(base_branch.to_string()));
            }
            Err(err) => return Err(err),
        }

        let base_commit_output = run_source(
            &source,
            &[
                OsString::from("rev-parse"),
                OsString::from(format!("{branch_ref}^{{commit}}")),
            ],
        )
        .await?;
        let base_commit = String::from_utf8_lossy(&base_commit_output)
            .trim()
            .to_string();

        let name = read_source_config(&source, "user.name")
            .await
            .unwrap_or_else(|| "Harness OpenSpec".to_string());
        let email = read_source_config(&source, "user.email")
            .await
            .unwrap_or_else(|| "harness@localhost".to_string());

        let dirty_output = run_source(
            &source,
            &[
                OsString::from("status"),
                OsString::from("--porcelain"),
                OsString::from("--untracked-files=all"),
            ],
        )
        .await?;
        let dirty = !dirty_output.is_empty();

        let root_path = root.as_ref().to_path_buf();
        if let Ok(meta) = fs::symlink_metadata(&root_path) {
            if !meta.file_type().is_dir() {
                return Err(WorkspaceError::Io(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "{} ya existe y no es una carpeta de copia",
                        root_path.display()
                    ),
                )));
            }
            for entry in fs::read_dir(&root_path)? {
                let name = entry?.file_name();
                let allowed = matches!(
                    name.as_bytes(),
                    b"git" | b"work" | b"hidden" | b"shield.json" | b"shield.json.tmp"
                );
                if !allowed {
                    return Err(WorkspaceError::Io(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!(
                            "{} contiene algo ajeno a una copia: {}",
                            root_path.display(),
                            name.to_string_lossy()
                        ),
                    )));
                }
            }
            fs::remove_dir_all(&root_path)?;
        }
        fs::create_dir_all(&root_path)?;
        let root = fs::canonicalize(&root_path)?;
        let git = GitContext { root: root.clone() };

        let clone_args = vec![
            OsString::from("-c"),
            OsString::from("core.hooksPath=/dev/null"),
            OsString::from("-c"),
            OsString::from("core.fsmonitor=false"),
            OsString::from("clone"),
            OsString::from("--no-hardlinks"),
            OsString::from("--single-branch"),
            OsString::from("--branch"),
            OsString::from(base_branch),
            opt_path("--separate-git-dir=", &git.git_dir()),
            source.as_os_str().to_os_string(),
            git.work().into_os_string(),
        ];
        run_plain_copy(&root, &clone_args).await?;

        git.copy(&[
            OsString::from("config"),
            OsString::from("user.name"),
            OsString::from(name),
        ])
        .await?;
        git.copy(&[
            OsString::from("config"),
            OsString::from("user.email"),
            OsString::from(email),
        ])
        .await?;
        let push_url = root.join("push-disabled");
        git.copy(&[
            OsString::from("config"),
            OsString::from("remote.origin.pushurl"),
            push_url.into_os_string(),
        ])
        .await?;
        git.copy(&[
            OsString::from("switch"),
            OsString::from("-c"),
            OsString::from(run_branch),
        ])
        .await?;

        Ok((Self { root }, SourceInfo { base_commit, dirty }))
    }

    pub fn open(root: impl AsRef<Path>) -> Self {
        let path = root.as_ref();
        let root = fs::canonicalize(path).unwrap_or_else(|_| {
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::env::current_dir()
                    .map(|dir| dir.join(path))
                    .unwrap_or_else(|_| path.to_path_buf())
            }
        });
        Self { root }
    }

    pub fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn git(&self) -> GitContext {
        GitContext {
            root: self.root.clone(),
        }
    }

    pub fn shield(&self) -> Result<(), WorkspaceError> {
        let git = self.git();
        shield::shield(&self.root, &self.work(), &git.git_dir())
    }

    pub fn unshield(&self) -> Result<(), WorkspaceError> {
        let git = self.git();
        shield::unshield(&self.root, &self.work(), &git.git_dir())
    }

    pub async fn reset(&self, commit: &str) -> Result<Vec<String>, WorkspaceError> {
        let git = self.git();
        let resolved = git.resolve_commit(commit).await?;
        let mut paths = Vec::new();
        let diff = git
            .copy(&[
                OsString::from("diff"),
                OsString::from("--name-only"),
                OsString::from("-z"),
                OsString::from("--no-renames"),
                OsString::from(&resolved),
                OsString::from("--"),
            ])
            .await?;
        for path in parse_nul_paths(&diff) {
            paths.push(bytes_to_string_trim_slash(&path));
        }
        let untracked = git
            .copy(&[
                OsString::from("ls-files"),
                OsString::from("--others"),
                OsString::from("--exclude-standard"),
                OsString::from("-z"),
            ])
            .await?;
        let cached = git
            .copy(&[
                OsString::from("diff"),
                OsString::from("--cached"),
                OsString::from("--name-only"),
                OsString::from("-z"),
                OsString::from("--no-renames"),
                OsString::from(&resolved),
                OsString::from("--"),
            ])
            .await?;
        for path in parse_nul_paths(&cached) {
            paths.push(bytes_to_string_trim_slash(&path));
        }
        for path in parse_nul_paths(&untracked) {
            paths.push(bytes_to_string_trim_slash(&path));
        }
        paths.sort();
        paths.dedup();

        git.copy(&[
            OsString::from("reset"),
            OsString::from("--hard"),
            OsString::from(resolved),
        ])
        .await?;
        git.copy(&[OsString::from("clean"), OsString::from("-ffd")])
            .await?;
        Ok(paths)
    }

    pub async fn stage_all(&self) -> Result<(), WorkspaceError> {
        self.git()
            .copy(&[OsString::from("add"), OsString::from("-A")])
            .await?;
        Ok(())
    }

    pub async fn discard_unstaged(&self) -> Result<(), WorkspaceError> {
        let git = self.git();
        git.copy(&[
            OsString::from("restore"),
            OsString::from("--worktree"),
            OsString::from("--"),
            OsString::from("."),
        ])
        .await?;
        git.copy(&[OsString::from("clean"), OsString::from("-ffd")])
            .await?;
        Ok(())
    }

    pub async fn sanitize_edits(&self) -> Result<Vec<String>, WorkspaceError> {
        let git = self.git();
        crate::sanitize::sanitize(&self.work(), &git).await
    }

    pub async fn changed_files(&self) -> Result<Vec<ChangedFile>, WorkspaceError> {
        let git = self.git();
        let index_path = temp_index_path(&git);
        let _guard = RemoveOnDrop(index_path.clone());
        snapshot_index(&git, &index_path).await?;
        let tracked = git
            .copy_with_index(
                &index_path,
                &[
                    OsString::from("diff"),
                    OsString::from("--cached"),
                    OsString::from("--name-status"),
                    OsString::from("-z"),
                    OsString::from("--no-ext-diff"),
                    OsString::from("--no-textconv"),
                    OsString::from("--no-color"),
                    OsString::from("-M"),
                    OsString::from("HEAD"),
                    OsString::from("--"),
                ],
            )
            .await?;
        let mut files = BTreeMap::new();
        for entry in parse_name_status_z(&tracked)? {
            files.insert(
                String::from_utf8_lossy(&entry.path).into_owned(),
                entry.status,
            );
        }
        Ok(files
            .into_iter()
            .map(|(path, status)| ChangedFile { path, status })
            .collect())
    }

    pub async fn commit(&self, message: &str) -> Result<String, WorkspaceError> {
        let git = self.git();
        git.copy(&[OsString::from("add"), OsString::from("-A")])
            .await?;
        let status = git
            .copy(&[
                OsString::from("status"),
                OsString::from("--porcelain"),
                OsString::from("--untracked-files=all"),
            ])
            .await?;
        let head = git.rev_parse_head().await?;
        if status.is_empty() {
            return Ok(head);
        }
        git.copy_with(
            &[OsString::from("-c"), OsString::from("commit.gpgsign=false")],
            &[
                OsString::from("commit"),
                OsString::from("-m"),
                OsString::from(message),
            ],
        )
        .await?;
        git.rev_parse_head().await
    }

    pub async fn read_tracked(&self, path: &str) -> Result<Option<Vec<u8>>, WorkspaceError> {
        let git = self.git();
        let entries = git.head_entries().await?;
        for entry in entries {
            if entry.path == path.as_bytes() {
                if entry.mode == "100644" || entry.mode == "100755" {
                    return Ok(Some(git.cat_file_blob(&entry.oid).await?));
                }
                return Ok(None);
            }
        }
        Ok(None)
    }

    pub async fn head_tree(&self) -> Result<String, WorkspaceError> {
        let git = self.git();
        let out = git
            .copy(&[
                OsString::from("rev-parse"),
                OsString::from("--verify"),
                OsString::from("HEAD^{tree}"),
            ])
            .await?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    pub async fn diff(&self, base: &str) -> Result<DiffSummary, WorkspaceError> {
        let git = self.git();
        let base_commit = git.resolve_commit(base).await?;
        let index_path = temp_index_path(&git);
        let _guard = RemoveOnDrop(index_path.clone());
        snapshot_index(&git, &index_path).await?;
        let patch = git
            .copy_with_index(
                &index_path,
                &[
                    OsString::from("diff"),
                    OsString::from("--cached"),
                    OsString::from("--no-ext-diff"),
                    OsString::from("--no-textconv"),
                    OsString::from("--no-color"),
                    OsString::from("-M"),
                    OsString::from(&base_commit),
                    OsString::from("--"),
                ],
            )
            .await?;
        let status = git
            .copy_with_index(
                &index_path,
                &[
                    OsString::from("diff"),
                    OsString::from("--cached"),
                    OsString::from("--name-status"),
                    OsString::from("-z"),
                    OsString::from("--no-ext-diff"),
                    OsString::from("--no-textconv"),
                    OsString::from("--no-color"),
                    OsString::from("-M"),
                    OsString::from(&base_commit),
                    OsString::from("--"),
                ],
            )
            .await?;
        let mut files = BTreeMap::new();
        for entry in parse_name_status_z(&status)? {
            files.insert(
                String::from_utf8_lossy(&entry.path).into_owned(),
                entry.status,
            );
        }
        Ok(DiffSummary {
            patch: String::from_utf8_lossy(&patch).into_owned(),
            files: files
                .into_iter()
                .map(|(path, status)| ChangedFile { path, status })
                .collect(),
        })
    }

    pub async fn deliver(
        &self,
        source_repo: impl AsRef<Path>,
        run_branch: &str,
    ) -> Result<(), WorkspaceError> {
        if run_branch.is_empty() || run_branch.starts_with('-') {
            return Err(WorkspaceError::Git(format!(
                "nombre de rama no válido: {run_branch}"
            )));
        }
        let source_path = source_repo.as_ref().to_path_buf();
        let source = fs::canonicalize(&source_path)
            .map_err(|_| WorkspaceError::NotARepository(source_path.clone()))?;
        let git = self.git();
        let expected = git.rev_parse_head().await?;
        let branch_ref = format!("refs/heads/{run_branch}");

        match run_source(
            &source,
            &[
                OsString::from("rev-parse"),
                OsString::from("--verify"),
                OsString::from("--quiet"),
                OsString::from(&branch_ref),
            ],
        )
        .await
        {
            Ok(out) => {
                let current = String::from_utf8_lossy(&out).trim().to_string();
                if current == expected {
                    return Ok(());
                }
                return Err(WorkspaceError::BranchExists(run_branch.to_string()));
            }
            Err(WorkspaceError::Git(_)) => {}
            Err(err) => return Err(err),
        }

        run_source(
            &source,
            &[
                OsString::from("-c"),
                OsString::from("core.hooksPath=/dev/null"),
                OsString::from("-c"),
                OsString::from("gc.auto=0"),
                OsString::from("-c"),
                OsString::from("maintenance.auto=false"),
                OsString::from("fetch"),
                OsString::from("--no-tags"),
                OsString::from("--no-write-fetch-head"),
                OsString::from("--no-prune"),
                OsString::from("--no-recurse-submodules"),
                OsString::from("--no-auto-maintenance"),
                git.git_dir().into_os_string(),
                OsString::from(format!("{branch_ref}:{branch_ref}")),
            ],
        )
        .await?;

        let after = run_source(
            &source,
            &[
                OsString::from("rev-parse"),
                OsString::from("--verify"),
                OsString::from(&branch_ref),
            ],
        )
        .await?;
        let current = String::from_utf8_lossy(&after).trim().to_string();
        if current != expected {
            return Err(WorkspaceError::Git(format!(
                "la rama {run_branch} no apunta al commit esperado"
            )));
        }
        Ok(())
    }
}

/// Índice temporal con el estado actual de la copia. Parte de HEAD porque `add`
/// omite lo ignorado: sin él, un archivo seguido e ignorado parecería borrado.
async fn snapshot_index(git: &GitContext, index_path: &Path) -> Result<(), WorkspaceError> {
    git.copy_with_index(
        index_path,
        &[OsString::from("read-tree"), OsString::from("HEAD")],
    )
    .await?;
    git.copy_with_index(index_path, &[OsString::from("add"), OsString::from("-A")])
        .await?;
    Ok(())
}

fn temp_index_path(git: &GitContext) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    git.git_dir().join(format!(
        "index-changed-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        let mut lock = self.0.as_os_str().to_os_string();
        lock.push(".lock");
        let _ = fs::remove_file(PathBuf::from(lock));
    }
}

async fn read_source_config(source: &Path, key: &str) -> Option<String> {
    let output = run_source(
        source,
        &[
            OsString::from("config"),
            OsString::from("--get"),
            OsString::from(key),
        ],
    )
    .await
    .ok()?;
    let value = String::from_utf8_lossy(&output).trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}
