use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::git::{components_of, path_to_string};
use crate::workspace::WorkspaceError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ShieldEntry {
    pub path: String,
    #[serde(flatten)]
    pub kind: ShieldKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(crate) enum ShieldKind {
    Link { target: String },
    Moved { stored: String },
}

enum Pending {
    Link { path: PathBuf, target: OsString },
    Moved { path: PathBuf },
}

fn starts_with_ignore_ascii_case(bytes: &[u8], prefix: &[u8]) -> bool {
    bytes.len() >= prefix.len() && bytes[..prefix.len()].eq_ignore_ascii_case(prefix)
}

fn split_components(bytes: &[u8]) -> Vec<&[u8]> {
    bytes
        .split(|byte| *byte == b'/')
        .filter(|part| !part.is_empty())
        .collect()
}

fn is_env_path_bytes(bytes: &[u8]) -> bool {
    let parts = split_components(bytes);
    match parts.last() {
        Some(last) => {
            last.eq_ignore_ascii_case(b".env") || starts_with_ignore_ascii_case(last, b".env.")
        }
        None => false,
    }
}

fn matches_any(part: &[u8], names: &[&[u8]]) -> bool {
    names.iter().any(|name| part.eq_ignore_ascii_case(name))
}

/// Única función que decide qué rutas de configuración se protegen, a partir
/// de la ruta relativa completa. La comparten la retirada, los destinos de
/// enlaces y el saneado.
pub(crate) fn is_protected_config_path(bytes: &[u8], is_symlink: bool) -> bool {
    let parts = split_components(bytes);
    if parts.is_empty() {
        return false;
    }
    if parts
        .iter()
        .any(|part| matches_any(part, &[b"node_modules"]))
    {
        return false;
    }
    let last = *parts.last().expect("la lista no está vacía");
    if is_symlink && matches_any(last, &[b".github", b".claude"]) {
        return true;
    }
    if parts
        .iter()
        .any(|part| matches_any(part, &[b".opencode", b".codex", b".copilot", b".agents"]))
    {
        return true;
    }
    if matches_any(last, &[b"opencode.json", b"opencode.jsonc", b".mcp.json"]) {
        return true;
    }
    for (index, part) in parts.iter().enumerate() {
        if part.eq_ignore_ascii_case(b".github") {
            if let Some(child) = parts.get(index + 1) {
                if matches_any(
                    child,
                    &[
                        b"hooks",
                        b"copilot",
                        b"extensions",
                        b"agents",
                        b"skills",
                        b"mcp.json",
                    ],
                ) {
                    return true;
                }
            }
        }
        if part.eq_ignore_ascii_case(b".claude") {
            if let Some(child) = parts.get(index + 1) {
                if matches_any(
                    child,
                    &[
                        b"settings.json",
                        b"settings.local.json",
                        b"agents",
                        b"skills",
                        b"hooks",
                    ],
                ) {
                    return true;
                }
            }
        }
    }
    false
}

pub(crate) fn is_sanitize_protected_path(bytes: &[u8], is_symlink: bool) -> bool {
    let parts = split_components(bytes);
    if parts
        .first()
        .is_some_and(|first| first.eq_ignore_ascii_case(b"openspec"))
    {
        return true;
    }
    is_protected_config_path(bytes, is_symlink)
}

fn is_shield_protected_path(bytes: &[u8]) -> bool {
    is_env_path_bytes(bytes) || is_protected_config_path(bytes, false)
}

pub(crate) fn remove_path_no_follow(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_dir() {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

pub(crate) fn ensure_parent_dirs(work: &Path, rel: &Path) -> io::Result<()> {
    let Some(parent) = rel.parent() else {
        return Ok(());
    };
    let mut current = work.to_path_buf();
    for component in parent.components() {
        let Component::Normal(name) = component else {
            continue;
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                fs::remove_file(&current)?;
                fs::create_dir(&current)?;
            }
            Ok(meta) if meta.file_type().is_dir() => {}
            Ok(_) => {
                fs::remove_file(&current)?;
                fs::create_dir(&current)?;
            }
            Err(err) if err.kind() == ErrorKind::NotFound => fs::create_dir(&current)?,
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

fn resolve_symlink_path(start_dir: &Path, target: &Path) -> Option<PathBuf> {
    let mut current = if target.is_absolute() {
        PathBuf::from("/")
    } else {
        start_dir.to_path_buf()
    };
    let mut queue: VecDeque<OsString> = components_of(target);
    let mut links = 0usize;
    while let Some(part) = queue.pop_front() {
        if part == OsStr::new("..") {
            current = current
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| current.clone());
            continue;
        }
        let candidate = current.join(&part);
        match fs::symlink_metadata(&candidate) {
            Ok(meta) if meta.file_type().is_symlink() => {
                links += 1;
                if links > 40 {
                    return None;
                }
                let target = fs::read_link(&candidate).ok()?;
                let parent = candidate
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from("/"));
                if target.is_absolute() {
                    current = PathBuf::from("/");
                } else {
                    current = parent;
                }
                let target_parts = components_of(&target);
                for target_part in target_parts.into_iter().rev() {
                    queue.push_front(target_part);
                }
            }
            _ => current = candidate,
        }
    }
    Some(current)
}

fn target_is_unsafe(work: &Path, link_path: &Path, target: &Path) -> bool {
    let Some(parent) = link_path.parent() else {
        return true;
    };
    let Some(resolved) = resolve_symlink_path(parent, target) else {
        return true;
    };
    let Ok(relative) = resolved.strip_prefix(work) else {
        return true;
    };
    match fs::symlink_metadata(&resolved) {
        Ok(_) => is_shield_protected_path(relative.as_os_str().as_bytes()),
        Err(_) => true,
    }
}

fn walk_collect(work: &Path, dir: &Path, rel: &Path, out: &mut Vec<Pending>) -> io::Result<()> {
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
        if rel.as_os_str().is_empty() && name.as_bytes().eq_ignore_ascii_case(b".git") {
            continue;
        }
        let rel_bytes = rel_path.as_os_str().as_bytes();
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            let abs = work.join(&rel_path);
            let target = fs::read_link(&abs)?;
            let protected_name =
                is_env_path_bytes(rel_bytes) || is_protected_config_path(rel_bytes, true);
            if protected_name || target_is_unsafe(work, &abs, &target) {
                out.push(Pending::Link {
                    path: rel_path,
                    target: target.into_os_string(),
                });
            }
            continue;
        }
        if file_type.is_dir() {
            if is_protected_config_path(rel_bytes, false) {
                out.push(Pending::Moved { path: rel_path });
                continue;
            }
            walk_collect(work, &entry.path(), &rel_path, out)?;
            continue;
        }
        if is_env_path_bytes(rel_bytes) || is_protected_config_path(rel_bytes, false) {
            out.push(Pending::Moved { path: rel_path });
        }
    }
    Ok(())
}

fn write_shield_json(root: &Path, entries: &[ShieldEntry]) -> io::Result<()> {
    let json = serde_json::to_vec(entries).map_err(|err| io::Error::other(err.to_string()))?;
    let temp = root.join("shield.json.tmp");
    {
        let mut file = fs::File::create(&temp)?;
        file.write_all(&json)?;
        file.sync_all()?;
    }
    fs::rename(&temp, root.join("shield.json"))
}

pub(crate) fn shield(root: &Path, work: &Path, git_dir: &Path) -> Result<(), WorkspaceError> {
    let shield_json = root.join("shield.json");
    if fs::symlink_metadata(&shield_json).is_ok() {
        unshield(root, work, git_dir)?;
    }

    let mut pending = Vec::new();
    if work.is_dir() {
        walk_collect(work, work, Path::new(""), &mut pending)?;
    }

    let hidden = root.join("hidden");
    let mut next = 0usize;
    let mut entries = Vec::new();
    let mut has_moved = false;
    for item in pending {
        match item {
            Pending::Link { path, target } => entries.push(ShieldEntry {
                path: path_to_string(&path),
                kind: ShieldKind::Link {
                    target: target.to_string_lossy().into_owned(),
                },
            }),
            Pending::Moved { path } => {
                let stored = loop {
                    let candidate = format!("hidden/{next}");
                    next += 1;
                    if fs::symlink_metadata(root.join(&candidate)).is_err() {
                        break candidate;
                    }
                };
                has_moved = true;
                entries.push(ShieldEntry {
                    path: path_to_string(&path),
                    kind: ShieldKind::Moved { stored },
                });
            }
        }
    }

    write_shield_json(root, &entries)?;
    remove_path_no_follow(&work.join(".git"))?;

    if has_moved {
        fs::create_dir_all(&hidden)?;
    }
    for entry in &entries {
        match &entry.kind {
            ShieldKind::Link { .. } => {
                remove_path_no_follow(&work.join(&entry.path))?;
            }
            ShieldKind::Moved { stored } => {
                let source = work.join(&entry.path);
                let destination = root.join(stored);
                if let Some(parent) = destination.parent() {
                    fs::create_dir_all(parent)?;
                }
                match fs::rename(&source, &destination) {
                    Ok(()) => {}
                    Err(err) if err.kind() == ErrorKind::NotFound => {}
                    Err(err) => return Err(err.into()),
                }
            }
        }
    }
    Ok(())
}

fn validate_relative_path(value: &str) -> Result<PathBuf, WorkspaceError> {
    let path = Path::new(value);
    if path.is_absolute() {
        return Err(invalid_shield_data());
    }
    let mut cleaned = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => cleaned.push(part),
            _ => return Err(invalid_shield_data()),
        }
    }
    if cleaned.as_os_str().is_empty() {
        return Err(invalid_shield_data());
    }
    Ok(cleaned)
}

fn invalid_shield_data() -> WorkspaceError {
    WorkspaceError::Io(io::Error::new(
        ErrorKind::InvalidData,
        "shield.json contiene una ruta no válida",
    ))
}

fn restore_git_file(work: &Path, git_dir: &Path) -> io::Result<()> {
    remove_path_no_follow(&work.join(".git"))?;
    let mut content = Vec::from(b"gitdir: ".as_slice());
    content.extend_from_slice(git_dir.as_os_str().as_bytes());
    content.push(b'\n');
    fs::write(work.join(".git"), content)
}

pub(crate) fn unshield(root: &Path, work: &Path, git_dir: &Path) -> Result<(), WorkspaceError> {
    fs::create_dir_all(work)?;
    restore_git_file(work, git_dir)?;

    let shield_json = root.join("shield.json");
    let data = match fs::read(&shield_json) {
        Ok(data) => data,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    let entries: Vec<ShieldEntry> = serde_json::from_slice(&data).map_err(|err| {
        WorkspaceError::Io(io::Error::new(ErrorKind::InvalidData, err.to_string()))
    })?;

    for entry in entries {
        let relative = validate_relative_path(&entry.path)?;
        let destination = work.join(&relative);
        match entry.kind {
            ShieldKind::Link { target } => {
                ensure_parent_dirs(work, &relative)?;
                remove_path_no_follow(&destination)?;
                symlink(Path::new(&target), &destination)?;
            }
            ShieldKind::Moved { stored } => {
                let stored_relative = validate_relative_path(&stored)?;
                let stored_absolute = root.join(&stored_relative);
                match fs::symlink_metadata(&stored_absolute) {
                    Ok(_) => {
                        ensure_parent_dirs(work, &relative)?;
                        remove_path_no_follow(&destination)?;
                        fs::rename(&stored_absolute, &destination)?;
                    }
                    Err(err) if err.kind() == ErrorKind::NotFound => {}
                    Err(err) => return Err(err.into()),
                }
            }
        }
    }

    remove_path_no_follow(&shield_json)?;
    let _ = fs::remove_file(root.join("shield.json.tmp"));
    let _ = fs::remove_dir(root.join("hidden"));
    Ok(())
}
