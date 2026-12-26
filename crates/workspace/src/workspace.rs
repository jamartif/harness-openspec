use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio_util::sync::CancellationToken;

use crate::git::{
    bytes_to_string_trim_slash, opt_path, parse_name_status_z, parse_nul_paths, parse_numstat_z,
    parse_raw_z, run_plain_copy, run_source, GitContext,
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
    #[serde(default)]
    pub old_path: Option<String>,
    #[serde(default)]
    pub only_additions: bool,
    #[serde(default)]
    pub binary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffSummary {
    pub commit: String,
    pub patch: String,
    pub files: Vec<ChangedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRepo {
    pub root: PathBuf,
    pub branches: Vec<String>,
    pub current: Option<String>,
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
    #[error("la operación se canceló")]
    Cancelled,
}

/// Inspecciona el origen sin modificarlo: raíz canónica, ramas locales y rama activa.
pub async fn inspect_source(path: &Path) -> Result<SourceRepo, WorkspaceError> {
    let source_path = path.to_path_buf();
    let source = fs::canonicalize(&source_path)
        .map_err(|_| WorkspaceError::NotARepository(source_path.clone()))?;
    let top_output = match run_source(
        &source,
        &[
            OsString::from("rev-parse"),
            OsString::from("--show-toplevel"),
        ],
    )
    .await
    {
        Ok(output) => output,
        Err(WorkspaceError::Git(_)) => return Err(WorkspaceError::NotARepository(source)),
        Err(err) => return Err(err),
    };
    let top = String::from_utf8_lossy(&top_output).trim().to_string();
    if top.is_empty() {
        return Err(WorkspaceError::NotARepository(source));
    }
    let root =
        fs::canonicalize(&top).map_err(|_| WorkspaceError::NotARepository(source_path.clone()))?;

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

    let branches_output = run_source(
        &root,
        &[
            OsString::from("for-each-ref"),
            OsString::from("--format=%(refname:short)"),
            OsString::from("refs/heads"),
        ],
    )
    .await?;
    let mut branches: Vec<String> = String::from_utf8_lossy(&branches_output)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    branches.sort();

    let current = match run_source(
        &root,
        &[
            OsString::from("symbolic-ref"),
            OsString::from("--quiet"),
            OsString::from("--short"),
            OsString::from("HEAD"),
        ],
    )
    .await
    {
        Ok(output) => {
            let name = String::from_utf8_lossy(&output).trim().to_string();
            if name.is_empty() {
                None
            } else {
                Some(name)
            }
        }
        Err(WorkspaceError::Git(_)) => None,
        Err(err) => return Err(err),
    };

    Ok(SourceRepo {
        root,
        branches,
        current,
    })
}

/// Commit al que apunta una rama local del origen, sin modificarlo.
pub async fn branch_commit(repo: &Path, branch: &str) -> Result<String, WorkspaceError> {
    let branch_ref = format!("refs/heads/{branch}");
    match run_source(
        repo,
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
            return Err(WorkspaceError::BranchNotFound(branch.to_string()));
        }
        Err(err) => return Err(err),
    }
    let output = run_source(
        repo,
        &[
            OsString::from("rev-parse"),
            OsString::from(format!("{branch_ref}^{{commit}}")),
        ],
    )
    .await?;
    Ok(String::from_utf8_lossy(&output).trim().to_string())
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
        cancel: &CancellationToken,
        proc_dir: Option<&Path>,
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

        let base_commit = branch_commit(&source, base_branch).await?;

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
        run_plain_copy(&root, &clone_args, cancel, proc_dir).await?;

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
        let extra = diff_extra(&git.empty_tree().await?);
        let status = git
            .copy_with_index(
                &index_path,
                &extra,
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
        let numstat = git
            .copy_with_index(
                &index_path,
                &extra,
                &[
                    OsString::from("diff"),
                    OsString::from("--cached"),
                    OsString::from("--numstat"),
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
        let raw = git
            .copy_with_index(
                &index_path,
                &extra,
                &[
                    OsString::from("diff"),
                    OsString::from("--cached"),
                    OsString::from("--raw"),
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
        build_changed_files(&status, &numstat, &raw)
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

    /// Árbol de git con el contenido actual de la copia, también lo no seguido.
    pub async fn work_tree(&self) -> Result<String, WorkspaceError> {
        let git = self.git();
        let index_path = temp_index_path(&git);
        let _guard = RemoveOnDrop(index_path.clone());
        snapshot_index(&git, &index_path).await?;
        let out = git
            .copy_with_index(&index_path, &[], &[OsString::from("write-tree")])
            .await?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    pub async fn head_commit(&self) -> Result<String, WorkspaceError> {
        self.git().rev_parse_head().await
    }

    pub async fn tree_at(&self, commit: &str) -> Result<String, WorkspaceError> {
        let git = self.git();
        let resolved = git.resolve_commit(commit).await?;
        let out = git
            .copy(&[
                OsString::from("rev-parse"),
                OsString::from("--verify"),
                OsString::from(format!("{resolved}^{{tree}}")),
            ])
            .await?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    pub async fn diff(&self, base: &str) -> Result<DiffSummary, WorkspaceError> {
        let git = self.git();
        let head = git.rev_parse_head().await?;
        let base_commit = if base == "HEAD" {
            head.clone()
        } else {
            git.resolve_commit(base).await?
        };
        diff_between(&git, &base_commit, &head, false, &head).await
    }

    /// Diff del índice contra `HEAD`; `commit` es `HEAD`.
    pub async fn staged_diff(&self) -> Result<DiffSummary, WorkspaceError> {
        let git = self.git();
        let head = git.rev_parse_head().await?;
        diff_between(&git, &head, &head, true, &head).await
    }

    /// Diff de un commit contra su primer padre, o contra el árbol vacío si no tiene.
    pub async fn commit_diff(&self, commit: &str) -> Result<DiffSummary, WorkspaceError> {
        let git = self.git();
        let resolved = git.resolve_commit(commit).await?;
        let extra = diff_extra(&git.empty_tree().await?);
        let out = git
            .copy_with(
                &extra,
                &[
                    OsString::from("rev-list"),
                    OsString::from("--parents"),
                    OsString::from("-n"),
                    OsString::from("1"),
                    OsString::from(&resolved),
                ],
            )
            .await?;
        let text = String::from_utf8_lossy(&out);
        let mut parts = text.split_whitespace();
        let _child = parts.next();
        let parent = parts.next().map(str::to_owned);
        let base = match parent {
            Some(parent) => parent,
            None => git.empty_tree().await?,
        };
        diff_between(&git, &base, &resolved, false, &resolved).await
    }

    /// Contenido de una ruta en el índice.
    pub async fn read_staged(&self, path: &str) -> Result<Option<Vec<u8>>, WorkspaceError> {
        let git = self.git();
        let out = git
            .copy(&[
                OsString::from("ls-files"),
                OsString::from("--stage"),
                OsString::from("-z"),
                OsString::from("--"),
            ])
            .await?;
        for entry in parse_index_entries(&out)? {
            if entry.path == path.as_bytes() {
                if (entry.mode == "100644" || entry.mode == "100755") && entry.stage == "0" {
                    return Ok(Some(git.cat_file_blob(&entry.oid).await?));
                }
                return Ok(None);
            }
        }
        Ok(None)
    }

    /// Deja las rutas como en `HEAD`, en el índice y en la copia, sin seguir enlaces.
    pub async fn restore_paths(&self, paths: &[String]) -> Result<(), WorkspaceError> {
        let git = self.git();
        let head_entries = git.head_entries().await?;
        let mut entries = BTreeMap::new();
        for entry in head_entries {
            entries.insert(entry.path.clone(), entry);
        }
        let work = self.work();
        let work_canonical = fs::canonicalize(&work).map_err(WorkspaceError::Io)?;
        for raw in paths {
            let rel = validate_work_path(raw)?;
            let key = rel.as_os_str().as_bytes().to_vec();
            let entry = entries.get(&key);
            let index_bytes = git
                .copy(&[
                    OsString::from("ls-files"),
                    OsString::from("--stage"),
                    OsString::from("-z"),
                    OsString::from("--"),
                ])
                .await?;
            let mut prefix = key.clone();
            prefix.push(b'/');
            for item in parse_index_entries(&index_bytes)? {
                let is_same = item.path == key;
                let is_parent_file = item.path.len() < key.len()
                    && key.starts_with(&item.path)
                    && key.get(item.path.len()) == Some(&b'/');
                let is_child = item.path.starts_with(&prefix);
                if is_same || is_parent_file || is_child {
                    git.copy(&[
                        OsString::from("update-index"),
                        OsString::from("--force-remove"),
                        OsString::from("--"),
                        OsString::from_vec(item.path),
                    ])
                    .await?;
                }
            }
            if let Some(entry) = entry {
                git.copy(&[
                    OsString::from("update-index"),
                    OsString::from("--add"),
                    OsString::from("--cacheinfo"),
                    OsString::from(&entry.mode),
                    OsString::from(&entry.oid),
                    rel.as_os_str().to_os_string(),
                ])
                .await?;
            }
            restore_work_path(&work_canonical, &rel, entry, &git).await?;
        }
        Ok(())
    }

    /// Identificador del contenido y modo de una ruta en un commit.
    pub async fn blob_at(
        &self,
        commit: &str,
        path: &str,
    ) -> Result<Option<String>, WorkspaceError> {
        let git = self.git();
        let resolved = git.resolve_commit(commit).await?;
        for entry in git.entries_at(&resolved).await? {
            if entry.path == path.as_bytes() {
                return Ok(Some(format!("{} {}", entry.mode, entry.oid)));
            }
        }
        Ok(None)
    }

    pub async fn read_at(
        &self,
        commit: &str,
        path: &str,
    ) -> Result<Option<Vec<u8>>, WorkspaceError> {
        let git = self.git();
        let resolved = git.resolve_commit(commit).await?;
        for entry in git.entries_at(&resolved).await? {
            if entry.path == path.as_bytes() {
                if entry.mode == "100644" || entry.mode == "100755" {
                    return Ok(Some(git.cat_file_blob(&entry.oid).await?));
                }
                return Ok(None);
            }
        }
        Ok(None)
    }

    pub async fn list_at(&self, commit: &str, folder: &str) -> Result<Vec<String>, WorkspaceError> {
        let git = self.git();
        let resolved = git.resolve_commit(commit).await?;
        let mut prefix = folder.trim_end_matches('/').as_bytes().to_vec();
        if !prefix.is_empty() {
            prefix.push(b'/');
        }
        let mut paths = Vec::new();
        for entry in git.entries_at(&resolved).await? {
            if entry.mode != "100644" && entry.mode != "100755" {
                continue;
            }
            if prefix.is_empty() || entry.path.starts_with(&prefix) {
                paths.push(String::from_utf8_lossy(&entry.path).into_owned());
            }
        }
        paths.sort();
        Ok(paths)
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

async fn diff_between(
    git: &GitContext,
    base: &str,
    head: &str,
    cached: bool,
    commit: &str,
) -> Result<DiffSummary, WorkspaceError> {
    let extra = diff_extra(&git.empty_tree().await?);
    let mode = |flags: &[&str]| -> Vec<OsString> {
        let mut args = vec![OsString::from("diff")];
        if cached {
            args.push(OsString::from("--cached"));
        }
        for flag in flags {
            args.push(OsString::from(flag));
        }
        args.push(OsString::from("--no-ext-diff"));
        args.push(OsString::from("--no-textconv"));
        args.push(OsString::from("--no-color"));
        args.push(OsString::from("-M"));
        args.push(OsString::from(base));
        if !cached {
            args.push(OsString::from(head));
        }
        args.push(OsString::from("--"));
        args
    };
    let patch = git.copy_with(&extra, &mode(&[])).await?;
    let status = git
        .copy_with(&extra, &mode(&["--name-status", "-z"]))
        .await?;
    let numstat = git.copy_with(&extra, &mode(&["--numstat", "-z"])).await?;
    let raw = git.copy_with(&extra, &mode(&["--raw", "-z"])).await?;
    let files = build_changed_files(&status, &numstat, &raw)?;
    Ok(DiffSummary {
        commit: commit.to_owned(),
        patch: String::from_utf8_lossy(&patch).into_owned(),
        files,
    })
}

struct IndexEntry {
    mode: String,
    oid: String,
    stage: String,
    path: Vec<u8>,
}

fn parse_index_entries(bytes: &[u8]) -> Result<Vec<IndexEntry>, WorkspaceError> {
    let mut entries = Vec::new();
    for record in bytes.split(|byte| *byte == 0) {
        if record.is_empty() {
            continue;
        }
        let Some(tab) = record.iter().position(|byte| *byte == b'\t') else {
            return Err(WorkspaceError::Git(
                "salida de ls-files inesperada".to_string(),
            ));
        };
        let header = String::from_utf8_lossy(&record[..tab]);
        let mut parts = header.split_whitespace();
        let mode = parts.next().unwrap_or_default().to_string();
        let oid = parts.next().unwrap_or_default().to_string();
        let stage = parts.next().unwrap_or_default().to_string();
        if mode.is_empty() || oid.is_empty() || stage.is_empty() {
            return Err(WorkspaceError::Git(
                "salida de ls-files inesperada".to_string(),
            ));
        }
        entries.push(IndexEntry {
            mode,
            oid,
            stage,
            path: record[tab + 1..].to_vec(),
        });
    }
    Ok(entries)
}

fn validate_work_path(raw: &str) -> Result<PathBuf, WorkspaceError> {
    if raw.is_empty() {
        return Err(WorkspaceError::Git("ruta vacía no válida".to_string()));
    }
    let path = Path::new(raw);
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                if part.as_bytes() == b".git" {
                    return Err(WorkspaceError::Git(format!(
                        "ruta no válida en la copia: {raw}"
                    )));
                }
                out.push(part);
            }
            _ => {
                return Err(WorkspaceError::Git(format!(
                    "ruta no válida en la copia: {raw}"
                )))
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(WorkspaceError::Git("ruta vacía no válida".to_string()));
    }
    Ok(out)
}

fn remove_entry(path: &Path) -> Result<(), WorkspaceError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn prepare_work_parents(work: &Path, rel: &Path) -> Result<(), WorkspaceError> {
    let mut current = work.to_path_buf();
    let components: Vec<_> = rel.components().collect();
    for (index, component) in components.iter().enumerate() {
        if index + 1 == components.len() {
            break;
        }
        let Component::Normal(part) = component else {
            return Err(WorkspaceError::Git(
                "ruta no válida en la copia".to_string(),
            ));
        };
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_dir() && !meta.file_type().is_symlink() => {}
            Ok(_) => {
                fs::remove_file(&current)?;
                fs::create_dir(&current)?;
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => fs::create_dir(&current)?,
            Err(err) => return Err(err.into()),
        }
    }
    Ok(())
}

async fn restore_work_path(
    work: &Path,
    rel: &Path,
    entry: Option<&crate::git::TreeEntry>,
    git: &GitContext,
) -> Result<(), WorkspaceError> {
    prepare_work_parents(work, rel)?;
    let target = work.join(rel);
    remove_entry(&target)?;
    let Some(entry) = entry else {
        return Ok(());
    };
    match entry.mode.as_str() {
        "100644" | "100755" => {
            let bytes = git.cat_file_blob(&entry.oid).await?;
            fs::write(&target, bytes)?;
            let mode = if entry.mode == "100755" { 0o755 } else { 0o644 };
            fs::set_permissions(&target, fs::Permissions::from_mode(mode))?;
        }
        "120000" => {
            let bytes = git.cat_file_blob(&entry.oid).await?;
            let link = OsString::from_vec(bytes);
            symlink(link, &target)?;
        }
        "160000" => {
            fs::create_dir(&target)?;
        }
        _ => {}
    }
    Ok(())
}

fn diff_extra(empty_tree: &str) -> Vec<OsString> {
    vec![
        OsString::from("-c"),
        OsString::from("core.quotePath=false"),
        OsString::from(format!("--attr-source={empty_tree}")),
    ]
}

fn build_changed_files(
    status_bytes: &[u8],
    numstat_bytes: &[u8],
    raw_bytes: &[u8],
) -> Result<Vec<ChangedFile>, WorkspaceError> {
    let mut raw = BTreeMap::new();
    for entry in parse_raw_z(raw_bytes)? {
        raw.insert(
            String::from_utf8_lossy(&entry.path).into_owned(),
            (entry.old_mode, entry.new_mode),
        );
    }
    let mut stats = BTreeMap::new();
    for entry in parse_numstat_z(numstat_bytes)? {
        stats.insert(String::from_utf8_lossy(&entry.path).into_owned(), entry);
    }
    let mut files = BTreeMap::new();
    for entry in parse_name_status_z(status_bytes)? {
        let path = String::from_utf8_lossy(&entry.path).into_owned();
        let stat = stats.get(&path);
        let binary = stat.is_some_and(|stat| stat.added.is_none() || stat.deleted.is_none());
        let same_mode = raw
            .get(&path)
            .is_some_and(|(old_mode, new_mode)| old_mode == new_mode);
        let only_additions = entry.status == ChangeStatus::Modified
            && !binary
            && same_mode
            && stat.is_some_and(|stat| {
                stat.added.is_some_and(|added| added > 0) && stat.deleted == Some(0)
            });
        let old_path = entry
            .old_path
            .map(|old_path| String::from_utf8_lossy(&old_path).into_owned());
        files.insert(
            path.clone(),
            ChangedFile {
                path,
                status: entry.status,
                old_path,
                only_additions,
                binary,
            },
        );
    }
    Ok(files.into_values().collect())
}

/// Índice temporal con el estado actual de la copia. Parte de HEAD porque `add`
/// omite lo ignorado: sin él, un archivo seguido e ignorado parecería borrado.
async fn snapshot_index(git: &GitContext, index_path: &Path) -> Result<(), WorkspaceError> {
    git.copy_with_index(
        index_path,
        &[],
        &[OsString::from("read-tree"), OsString::from("HEAD")],
    )
    .await?;
    git.copy_with_index(
        index_path,
        &[],
        &[OsString::from("add"), OsString::from("-A")],
    )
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

pub(crate) async fn read_source_config(source: &Path, key: &str) -> Option<String> {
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
