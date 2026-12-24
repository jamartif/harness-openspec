use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Component, Path, PathBuf};

use crate::git::{
    bytes_to_path, bytes_to_string_trim_slash, parse_nul_paths, GitContext, TreeEntry,
};
use crate::shield::{ensure_parent_dirs, is_sanitize_protected_path, remove_path_no_follow};
use crate::workspace::WorkspaceError;

fn add_warning(warnings: &mut BTreeMap<String, String>, path: &[u8], kind: &str) {
    let name = bytes_to_string_trim_slash(path);
    warnings
        .entry(name.clone())
        .or_insert_with(|| format!("{kind}: {name}"));
}

fn trim_trailing_slashes(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == b'/' {
        end -= 1;
    }
    &bytes[..end]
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

fn path_has_symlink_ancestor(work: &Path, rel: &Path) -> bool {
    let mut current = work.to_path_buf();
    let Some(parent) = rel.parent() else {
        return false;
    };
    for component in parent.components() {
        let Component::Normal(name) = component else {
            continue;
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    false
}

fn prune_empty_parents(work: &Path, rel: &Path) {
    let mut current = rel.parent();
    while let Some(parent) = current {
        if parent.as_os_str().is_empty() {
            break;
        }
        if fs::remove_dir(work.join(parent)).is_err() {
            break;
        }
        current = parent.parent();
    }
}

fn symlink_metadata_or_none(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(err) if err.kind() == ErrorKind::NotFound || err.kind() == ErrorKind::NotADirectory => {
            Ok(None)
        }
        Err(err) => Err(err),
    }
}

pub(crate) async fn sanitize(work: &Path, git: &GitContext) -> Result<Vec<String>, WorkspaceError> {
    let mut head = BTreeMap::new();
    for entry in git.head_entries().await? {
        head.insert(entry.path.clone(), entry);
    }
    let mut warnings = BTreeMap::new();
    let mut blobs = HashMap::new();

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
    let untracked = git
        .copy(&[
            OsString::from("ls-files"),
            OsString::from("--others"),
            OsString::from("--exclude-standard"),
            OsString::from("-z"),
        ])
        .await?;

    let mut changed = BTreeSet::new();
    for raw in parse_nul_paths(&diff)
        .into_iter()
        .chain(parse_nul_paths(&untracked))
    {
        let clean = trim_trailing_slashes(&raw);
        if !clean.is_empty() {
            changed.insert(clean.to_vec());
        }
    }

    let mut handled = BTreeSet::new();
    let mut removed_prefixes = Vec::new();

    for rel_bytes in &changed {
        let rel = bytes_to_path(rel_bytes);
        if path_has_symlink_ancestor(work, &rel) {
            continue;
        }
        let destination = work.join(&rel);
        let Some(meta) = symlink_metadata_or_none(&destination)? else {
            continue;
        };
        if !meta.file_type().is_symlink() {
            continue;
        }
        match head.get(rel_bytes) {
            Some(entry) if entry.mode == "120000" => {
                let expected = blob(git, &entry.oid, &mut blobs).await?;
                let current = fs::read_link(&destination)?;
                if current.as_os_str().as_bytes() != expected.as_slice() {
                    restore_entry(work, &rel, entry, git, &mut blobs).await?;
                    add_warning(&mut warnings, rel_bytes, "Enlace simbólico descartado");
                }
                handled.insert(rel_bytes.clone());
            }
            Some(entry) => {
                restore_entry(work, &rel, entry, git, &mut blobs).await?;
                add_warning(&mut warnings, rel_bytes, "Enlace simbólico descartado");
                handled.insert(rel_bytes.clone());
            }
            None => {
                remove_path_no_follow(&destination)?;
                add_warning(&mut warnings, rel_bytes, "Enlace simbólico descartado");
                let mut prefix = rel_bytes.clone();
                prefix.push(b'/');
                removed_prefixes.push(prefix);
                handled.insert(rel_bytes.clone());
                prune_empty_parents(work, &rel);
            }
        }
    }

    for rel_bytes in &changed {
        if handled.contains(rel_bytes) {
            continue;
        }
        let rel = bytes_to_path(rel_bytes);
        if path_has_symlink_ancestor(work, &rel) {
            continue;
        }
        let destination = work.join(&rel);
        let current = symlink_metadata_or_none(&destination)?;
        let is_symlink = current
            .as_ref()
            .is_some_and(|meta| meta.file_type().is_symlink());
        let protected = is_sanitize_protected_path(rel_bytes, is_symlink);
        let under_removed_symlink = removed_prefixes
            .iter()
            .any(|prefix| rel_bytes.starts_with(prefix));

        match head.get(rel_bytes) {
            Some(entry) => {
                let current_is_symlink = current
                    .as_ref()
                    .is_some_and(|meta| meta.file_type().is_symlink());
                let current_is_dir = current
                    .as_ref()
                    .is_some_and(|meta| meta.file_type().is_dir());
                let entry_is_symlink = entry.mode == "120000";
                let symlink_differs = if entry_is_symlink && current_is_symlink {
                    let expected = blob(git, &entry.oid, &mut blobs).await?;
                    fs::read_link(&destination)
                        .map(|target| target.as_os_str().as_bytes() != expected.as_slice())
                        .unwrap_or(true)
                } else {
                    false
                };
                let needs_symlink_restore = entry_is_symlink
                    && match &current {
                        Some(meta) if meta.file_type().is_symlink() => symlink_differs,
                        Some(_) => true,
                        None => false,
                    };
                let replace_regular_with_symlink = !entry_is_symlink && current_is_symlink;
                if protected
                    || under_removed_symlink
                    || needs_symlink_restore
                    || replace_regular_with_symlink
                    || (current.is_some() && current_is_dir && entry_is_symlink)
                {
                    restore_entry(work, &rel, entry, git, &mut blobs).await?;
                    let kind = if needs_symlink_restore
                        || replace_regular_with_symlink
                        || current_is_symlink
                    {
                        "Enlace simbólico descartado"
                    } else if protected {
                        "Ruta protegida restaurada"
                    } else {
                        "Enlace simbólico descartado"
                    };
                    add_warning(&mut warnings, rel_bytes, kind);
                }
            }
            None => {
                if protected {
                    if current.is_some() {
                        remove_path_no_follow(&destination)?;
                        prune_empty_parents(work, &rel);
                    }
                    add_warning(&mut warnings, rel_bytes, "Ruta protegida eliminada");
                }
            }
        }
    }

    Ok(warnings.into_values().collect())
}
