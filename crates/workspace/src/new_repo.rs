//! Creación de la carpeta de un proyecto nuevo y de su repositorio git inicial.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::git::run_source;
use crate::workspace::{read_source_config, WorkspaceError};

const GITIGNORE: &str = ".DS_Store\n.env\n.env.*\n!.env.example\nnode_modules/\ndist/\nbuild/\ntarget/\n.venv/\n__pycache__/\n*.pyc\ncoverage/\n";

/// Motivo por el que no se pudo crear la carpeta del proyecto.
#[derive(Debug, Error)]
pub enum NewRepoError {
    #[error("el nombre del proyecto no es válido")]
    InvalidName,
    #[error("la carpeta donde crear el proyecto no existe")]
    ParentMissing,
    #[error("la carpeta está dentro del repositorio {}", .0.display())]
    InsideRepository(PathBuf),
    #[error("la carpeta de destino {} no está vacía", .0.display())]
    NotEmpty(PathBuf),
    #[error("error de archivos: {0}")]
    Io(#[from] io::Error),
    #[error("error de git: {0}")]
    Git(String),
}

/// Crea `<parent>/<name>` con `README.md`, `.gitignore`, un repositorio git en
/// la rama `main` y un primer commit.
pub async fn create_repo_folder(parent: &Path, name: &str) -> Result<PathBuf, NewRepoError> {
    let name = name.trim();
    if !valid_name(name) {
        return Err(NewRepoError::InvalidName);
    }

    let parent = match fs::metadata(parent) {
        Ok(meta) if meta.is_dir() => fs::canonicalize(parent)?,
        Ok(_) => return Err(NewRepoError::ParentMissing),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(NewRepoError::ParentMissing);
        }
        Err(err) => return Err(NewRepoError::Io(err)),
    };

    match run_source(
        &parent,
        &[
            OsString::from("rev-parse"),
            OsString::from("--show-toplevel"),
        ],
    )
    .await
    {
        Ok(output) => {
            let root = String::from_utf8_lossy(&output).trim().to_string();
            if !root.is_empty() {
                let root = fs::canonicalize(&root).unwrap_or_else(|_| PathBuf::from(root));
                return Err(NewRepoError::InsideRepository(root));
            }
        }
        Err(WorkspaceError::Git(_)) => {}
        Err(err) => return Err(from_workspace_error(err)),
    }

    let target = parent.join(name);
    let existed = match fs::symlink_metadata(&target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err(NewRepoError::NotEmpty(target));
            }
            for entry in fs::read_dir(&target)? {
                let entry = entry?;
                if entry.file_name() != ".DS_Store" {
                    return Err(NewRepoError::NotEmpty(target));
                }
            }
            true
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => false,
        Err(err) => return Err(NewRepoError::Io(err)),
    };

    if !existed {
        fs::create_dir(&target)?;
    }
    let result = prepare_repo(&target, name).await;
    match result {
        Ok(()) => match fs::canonicalize(&target) {
            Ok(path) => Ok(path),
            Err(err) => {
                cleanup(&target, !existed);
                Err(NewRepoError::Io(err))
            }
        },
        Err(err) => {
            cleanup(&target, !existed);
            Err(err)
        }
    }
}

fn valid_name(name: &str) -> bool {
    let chars = name.chars().count();
    if chars == 0 || chars > 100 {
        return false;
    }
    if name.starts_with('.') || name.starts_with('-') {
        return false;
    }
    !name
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '/' | '\\' | ':'))
}

async fn prepare_repo(target: &Path, name: &str) -> Result<(), NewRepoError> {
    fs::write(target.join("README.md"), format!("# {name}\n"))?;
    fs::write(target.join(".gitignore"), GITIGNORE)?;

    git(target, &[OsString::from("init")]).await?;
    git(
        target,
        &[
            OsString::from("symbolic-ref"),
            OsString::from("HEAD"),
            OsString::from("refs/heads/main"),
        ],
    )
    .await?;

    let author_name = read_source_config(target, "user.name")
        .await
        .unwrap_or_else(|| "Harness OpenSpec".to_string());
    let author_email = read_source_config(target, "user.email")
        .await
        .unwrap_or_else(|| "harness@localhost".to_string());

    git(target, &[OsString::from("add"), OsString::from("-A")]).await?;
    git(
        target,
        &[
            OsString::from("-c"),
            OsString::from("core.hooksPath=/dev/null"),
            OsString::from("-c"),
            OsString::from("core.fsmonitor=false"),
            OsString::from("-c"),
            OsString::from("commit.gpgsign=false"),
            OsString::from("-c"),
            OsString::from(format!("user.name={author_name}")),
            OsString::from("-c"),
            OsString::from(format!("user.email={author_email}")),
            OsString::from("commit"),
            OsString::from("-m"),
            OsString::from("Crear el proyecto"),
        ],
    )
    .await?;
    Ok(())
}

async fn git(target: &Path, args: &[OsString]) -> Result<(), NewRepoError> {
    run_source(target, args)
        .await
        .map(|_| ())
        .map_err(from_workspace_error)
}

fn from_workspace_error(err: WorkspaceError) -> NewRepoError {
    match err {
        WorkspaceError::Io(err) => NewRepoError::Io(err),
        WorkspaceError::Git(message) => NewRepoError::Git(message),
        err => NewRepoError::Git(err.to_string()),
    }
}

fn cleanup(target: &Path, remove_all: bool) {
    if remove_all {
        let _ = fs::remove_dir_all(target);
        return;
    }
    for name in ["README.md", ".gitignore", ".git"] {
        let path = target.join(name);
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
                let _ = fs::remove_dir_all(&path);
            } else {
                let _ = fs::remove_file(&path);
            }
        }
    }
}
