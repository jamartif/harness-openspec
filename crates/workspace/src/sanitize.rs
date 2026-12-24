use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::git::{
    bytes_to_path, bytes_to_string_trim_slash, parse_nul_paths, GitContext, TreeEntry,
};
use crate::shield::{
    ensure_parent_dirs, is_config_entry_name, is_sanitize_protected_path, remove_path_no_follow,
};
use crate::workspace::WorkspaceError;

fn add_warning(warnings: &mut BTreeMap<String, String>, path: &[u8], kind: &str) {
    let name = bytes_to_string_trim_slash(path);
    warnings
        .entry(name.clone())
        .or_insert_with(|| format!("{kind}: {name}"));
}

fn collect_symlinks(dir: &Path, rel: &Path, out: &mut Vec<Vec<u8>>) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by(|left, right| {
        left.file_name()
            .as_bytes()
            .cmp(right.file_name().as_bytes())
    });
    for entry in entries {
        let name = entry.file_name();
        let rel_path = if rel.as_os_str().is_empty() {
            PathBuf::from(&name)
        } else {
            rel.join(&name)
        };
        if rel.as_os_str().is_empty() && name.as_bytes() == b".git" {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            out.push(rel_path.as_os_str().as_bytes().to_vec());
            continue;
        }
        if file_type.is_dir() {
            collect_symlinks(&entry.path(), &rel_path, out)?;
        }
    }
    Ok(())
}

async fn blob(
    git: &GitContext,
    oid: &str,
    cache: &mut HashMap<String, Vec<u8>>,
) -> Result<Vec<u8>, WorkspaceError> {
    if let Some(value) = cache.get(oid) {
        return Ok(value.clone());
    }
    let value = git.cat_file_blob(oid).await?;
    cache.insert(oid.to_string(), value.clone());
    Ok(value)
}

async fn restore_entry(
    work: &Path,
    rel: &Path,
    entry: &TreeEntry,
    git: &GitContext,
    cache: &mut HashMap<String, Vec<u8>>,
) -> Result<(), WorkspaceError> {
    let destination = work.join(rel);
    match entry.mode.as_str() {
        "120000" => {
            let target = blob(git, &entry.oid, cache).await?;
            ensure_parent_dirs(work, rel)?;
            remove_path_no_follow(&destination)?;
            symlink(PathBuf::from(OsString::from_vec(target)), &destination)?;
        }
        "100644" | "100755" => {
            let content = blob(git, &entry.oid, cache).await?;
            ensure_parent_dirs(work, rel)?;
            remove_path_no_follow(&destination)?;
            fs::write(&destination, content)?;
            let mode = if entry.mode == "100755" { 0o755 } else { 0o644 };
            fs::set_permissions(&destination, fs::Permissions::from_mode(mode))?;
        }
        _ => {}
    }
    Ok(())
}

fn head_has_prefix(head: &BTreeMap<Vec<u8>, TreeEntry>, rel_bytes: &[u8]) -> bool {
    let mut prefix = rel_bytes.to_vec();
    prefix.push(b'/');
    head.keys().any(|key| key.starts_with(&prefix))
}

fn clean_untracked_tree(
    dir: &Path,
    rel: &Path,
    head: &BTreeMap<Vec<u8>, TreeEntry>,
    warnings: &mut BTreeMap<String, String>,
) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by(|left, right| {
        left.file_name()
            .as_bytes()
            .cmp(right.file_name().as_bytes())
    });
    for entry in entries {
        let name = entry.file_name();
        let rel_path = rel.join(&name);
        let rel_bytes = rel_path.as_os_str().as_bytes().to_vec();
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            if !head.contains_key(&rel_bytes) {
                remove_path_no_follow(&entry.path())?;
                add_warning(warnings, &rel_bytes, "Ruta protegida eliminada");
            }
            continue;
        }
        if file_type.is_dir() {
            clean_untracked_tree(&entry.path(), &rel_path, head, warnings)?;
            if !head_has_prefix(head, &rel_bytes) {
                let _ = fs::remove_dir(entry.path());
            }
            continue;
        }
        if !head.contains_key(&rel_bytes) {
            remove_path_no_follow(&entry.path())?;
            add_warning(warnings, &rel_bytes, "Ruta protegida eliminada");
        }
    }
    Ok(())
}

fn clean_config_dir(
    dir: &Path,
    rel: &Path,
    head: &BTreeMap<Vec<u8>, TreeEntry>,
    warnings: &mut BTreeMap<String, String>,
) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by(|left, right| {
        left.file_name()
            .as_bytes()
            .cmp(right.file_name().as_bytes())
    });
    for entry in entries {
        let name = entry.file_name();
        let rel_path = rel.join(&name);
        let rel_bytes = rel_path.as_os_str().as_bytes().to_vec();
        if rel.as_os_str().is_empty() && name.as_bytes() == b".git" {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if name.as_bytes() == b"node_modules" {
                continue;
            }
            if name.as_bytes() == b".opencode" {
                clean_untracked_tree(&entry.path(), &rel_path, head, warnings)?;
                if !head_has_prefix(head, &rel_bytes) {
                    let _ = fs::remove_dir(entry.path());
                }
                continue;
            }
            clean_config_dir(&entry.path(), &rel_path, head, warnings)?;
            continue;
        }
        if is_config_entry_name(&name) && !head.contains_key(&rel_bytes) {
            remove_path_no_follow(&entry.path())?;
            add_warning(warnings, &rel_bytes, "Ruta protegida eliminada");
        }
    }
    Ok(())
}

pub(crate) async fn sanitize(work: &Path, git: &GitContext) -> Result<Vec<String>, WorkspaceError> {
    let mut head = BTreeMap::new();
    for entry in git.head_entries().await? {
        head.insert(entry.path.clone(), entry);
    }
    let mut warnings = BTreeMap::new();
    let mut blobs = HashMap::new();

    let mut current_symlinks = Vec::new();
    collect_symlinks(work, Path::new(""), &mut current_symlinks)?;
    let current_set: BTreeSet<Vec<u8>> = current_symlinks.iter().cloned().collect();

    for rel_bytes in &current_symlinks {
        let rel = bytes_to_path(rel_bytes);
        let destination = work.join(&rel);
        match head.get(rel_bytes) {
            Some(entry) if entry.mode == "120000" => {
                let expected = blob(git, &entry.oid, &mut blobs).await?;
                let current = fs::read_link(&destination)?;
                if current.as_os_str().as_bytes() != expected.as_slice() {
                    restore_entry(work, &rel, entry, git, &mut blobs).await?;
                    add_warning(&mut warnings, rel_bytes, "Enlace simbólico descartado");
                }
            }
            Some(entry) => {
                restore_entry(work, &rel, entry, git, &mut blobs).await?;
                add_warning(&mut warnings, rel_bytes, "Enlace simbólico descartado");
            }
            None => {
                remove_path_no_follow(&destination)?;
                add_warning(&mut warnings, rel_bytes, "Enlace simbólico descartado");
            }
        }
    }

    for (rel_bytes, entry) in &head {
        if entry.mode != "120000" || current_set.contains(rel_bytes) {
            continue;
        }
        let rel = bytes_to_path(rel_bytes);
        let destination = work.join(&rel);
        match fs::symlink_metadata(&destination) {
            Ok(meta) if meta.file_type().is_symlink() => {}
            Ok(_) => {
                restore_entry(work, &rel, entry, git, &mut blobs).await?;
                add_warning(&mut warnings, rel_bytes, "Enlace simbólico descartado");
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
    }

    let diff = git
        .copy(&[
            OsString::from("diff"),
            OsString::from("--name-only"),
            OsString::from("-z"),
            OsString::from("--no-renames"),
            OsString::from("HEAD"),
            OsString::from("--"),
        ])
        .await?;
    for rel_bytes in parse_nul_paths(&diff) {
        if !is_sanitize_protected_path(&rel_bytes) {
            continue;
        }
        let rel = bytes_to_path(&rel_bytes);
        match head.get(&rel_bytes) {
            Some(entry) => {
                restore_entry(work, &rel, entry, git, &mut blobs).await?;
                add_warning(&mut warnings, &rel_bytes, "Ruta protegida restaurada");
            }
            None => {
                remove_path_no_follow(&work.join(&rel))?;
                add_warning(&mut warnings, &rel_bytes, "Ruta protegida eliminada");
            }
        }
    }

    let openspec = work.join("openspec");
    if let Ok(meta) = fs::symlink_metadata(&openspec) {
        if meta.file_type().is_dir() {
            clean_untracked_tree(&openspec, Path::new("openspec"), &head, &mut warnings)?;
            if !head_has_prefix(&head, b"openspec") {
                let _ = fs::remove_dir(&openspec);
            }
        }
    }
    clean_config_dir(work, Path::new(""), &head, &mut warnings)?;

    Ok(warnings.into_values().collect())
}
