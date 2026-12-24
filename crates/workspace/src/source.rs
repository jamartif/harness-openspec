use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;

use crate::git::run_source;
use crate::workspace::WorkspaceError;

/// Tamaño máximo de los archivos que se cargan desde el commit.
const MAX_SOURCE_FILE_BYTES: u64 = 1024 * 1024;

/// Rutas y contenido de los manifiestos de un commit, leídos del origen sin modificarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTree {
    pub paths: Vec<String>,
    pub files: BTreeMap<String, Vec<u8>>,
}

/// Lista los archivos regulares del commit de `branch` y carga los que acepta `wanted`.
pub async fn source_files(
    repo: &Path,
    branch: &str,
    wanted: &(dyn Fn(&str) -> bool + Sync),
) -> Result<SourceTree, WorkspaceError> {
    let source_path = repo.to_path_buf();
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

    if branch.is_empty() || branch.starts_with('-') {
        return Err(WorkspaceError::BranchNotFound(branch.to_string()));
    }
    let branch_ref = format!("refs/heads/{branch}");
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
            return Err(WorkspaceError::BranchNotFound(branch.to_string()));
        }
        Err(err) => return Err(err),
    }

    let commit_output = run_source(
        &source,
        &[
            OsString::from("rev-parse"),
            OsString::from("--verify"),
            OsString::from(format!("{branch_ref}^{{commit}}")),
        ],
    )
    .await?;
    let commit = String::from_utf8_lossy(&commit_output).trim().to_string();

    let tree_output = run_source(
        &source,
        &[
            OsString::from("ls-tree"),
            OsString::from("-r"),
            OsString::from("-l"),
            OsString::from("-z"),
            OsString::from(&commit),
        ],
    )
    .await?;

    let mut paths = Vec::new();
    let mut files = BTreeMap::new();
    for record in tree_output.split(|byte| *byte == 0) {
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
        let mode = parts.next().unwrap_or_default();
        let _kind = parts.next();
        let oid = parts.next().unwrap_or_default();
        let size = parts.next().unwrap_or_default();
        if oid.is_empty() || size.is_empty() {
            return Err(WorkspaceError::Git(
                "salida de ls-tree inesperada".to_string(),
            ));
        }
        // Solo archivos normales: ni enlaces simbólicos ni submódulos.
        if mode != "100644" && mode != "100755" {
            continue;
        }
        let size: u64 = size
            .parse()
            .map_err(|_| WorkspaceError::Git("salida de ls-tree inesperada".to_string()))?;
        let path = String::from_utf8_lossy(&record[tab + 1..]).into_owned();
        paths.push(path.clone());
        if size > MAX_SOURCE_FILE_BYTES || !wanted(&path) {
            continue;
        }
        let content = run_source(
            &source,
            &[
                OsString::from("cat-file"),
                OsString::from("blob"),
                OsString::from(oid),
            ],
        )
        .await?;
        if content.len() as u64 > MAX_SOURCE_FILE_BYTES {
            continue;
        }
        files.insert(path, content);
    }
    paths.sort();
    paths.dedup();

    Ok(SourceTree { paths, files })
}
