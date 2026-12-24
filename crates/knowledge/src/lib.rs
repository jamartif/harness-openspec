//! Lectura, fragmentos y búsqueda de los documentos de un proyecto.

mod cache;
mod extract;
mod fragments;
mod search;
mod text;

use std::collections::HashSet;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tokio::task;
use tokio_util::sync::CancellationToken;

pub use fragments::fragments;
pub use search::search;

use cache::{CacheEntry, CachedResult};
use extract::{BinaryKind, ExtractOutcome};

const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_FILES: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Corpus {
    pub files: Vec<SourceFile>,
    pub unreadable: Vec<Unreadable>,
    pub unmatched_exclusions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFile {
    pub path: String,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub title: Option<String>,
    pub page: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unreadable {
    pub path: String,
    pub reason: UnreadableReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnreadableReason {
    MissingFolder,
    Denied,
    Scanned,
    Locked,
    Damaged,
    TooBig,
    Timeout,
    Limit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fragment {
    pub path: String,
    pub section: Option<String>,
    pub page: Option<u32>,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FileId {
    dev: u64,
    ino: u64,
}

impl From<&fs::Metadata> for FileId {
    fn from(meta: &fs::Metadata) -> Self {
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
        }
    }
}

struct Scan {
    items: Vec<ScanItem>,
    unmatched: Vec<String>,
}

enum ScanItem {
    File(SourceFile),
    Unreadable(Unreadable),
    Binary(BinaryJob),
}

struct BinaryJob {
    path: PathBuf,
    cache_key: String,
    display: String,
    kind: BinaryKind,
    size: u64,
    modified: Option<u64>,
}

pub async fn load(
    folders: &[PathBuf],
    exclusions: &[String],
    cache_dir: &Path,
    proc_dir: Option<&Path>,
    cancel: &CancellationToken,
) -> io::Result<Corpus> {
    if cancel.is_cancelled() {
        return Err(interrupted());
    }
    let scan_folders = folders.to_vec();
    let scan_exclusions = exclusions.to_vec();
    let scan_cancel = cancel.clone();
    let scan =
        task::spawn_blocking(move || scan_all(&scan_folders, &scan_exclusions, &scan_cancel))
            .await
            .map_err(io::Error::other)??;
    if cancel.is_cancelled() {
        return Err(interrupted());
    }

    let mut cache = cache::load(cache_dir);
    let mut files = Vec::new();
    let mut unreadable = Vec::new();

    for item in scan.items {
        if cancel.is_cancelled() {
            return Err(interrupted());
        }
        match item {
            ScanItem::File(file) => files.push(file),
            ScanItem::Unreadable(entry) => unreadable.push(entry),
            ScanItem::Binary(job) => {
                let display = job.display.clone();
                let outcome = process_binary(&job, &mut cache, proc_dir, cancel).await?;
                match outcome {
                    Ok(sections) => files.push(SourceFile {
                        path: display,
                        sections,
                    }),
                    Err(reason) => unreadable.push(Unreadable {
                        path: display,
                        reason,
                    }),
                }
            }
        }
    }

    if cancel.is_cancelled() {
        return Err(interrupted());
    }
    cache::save(cache_dir, &mut cache);
    Ok(Corpus {
        files,
        unreadable,
        unmatched_exclusions: scan.unmatched,
    })
}

async fn process_binary(
    job: &BinaryJob,
    cache_store: &mut cache::CacheMap,
    proc_dir: Option<&Path>,
    cancel: &CancellationToken,
) -> io::Result<ExtractOutcome> {
    let hit = if let Some(modified) = job.modified {
        cache_store.get(&job.cache_key).and_then(|entry| {
            if entry.size == job.size
                && entry.modified == modified
                && entry.version == cache::VERSION
                && entry.result.is_cacheable()
            {
                entry.result.clone().into_outcome()
            } else {
                None
            }
        })
    } else {
        None
    };
    if let Some(outcome) = hit {
        return Ok(outcome);
    }

    match fs::File::open(&job.path) {
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            cache_store.remove(&job.cache_key);
            return Ok(Err(UnreadableReason::Denied));
        }
        Err(_) => {
            cache_store.remove(&job.cache_key);
            return Ok(Err(UnreadableReason::Damaged));
        }
    }

    let outcome = extract::extract(job.kind, &job.path, proc_dir, cancel).await?;
    let cacheable = match &outcome {
        Ok(_) => true,
        Err(reason) => !matches!(reason, UnreadableReason::Timeout | UnreadableReason::Denied),
    };
    if let Some(modified) = job.modified {
        if cacheable {
            cache_store.insert(
                job.cache_key.clone(),
                CacheEntry {
                    size: job.size,
                    modified,
                    version: cache::VERSION,
                    result: CachedResult::from_outcome(&outcome),
                },
            );
        } else {
            cache_store.remove(&job.cache_key);
        }
    } else {
        cache_store.remove(&job.cache_key);
    }
    Ok(outcome)
}

fn scan_all(
    folders: &[PathBuf],
    exclusions: &[String],
    cancel: &CancellationToken,
) -> io::Result<Scan> {
    let mut excluded: HashSet<FileId> = HashSet::new();
    let mut matched = vec![false; exclusions.len()];
    for (index, exclusion) in exclusions.iter().enumerate() {
        if exclusion.is_empty() {
            continue;
        }
        for folder in folders {
            let candidate = folder.join(exclusion);
            if let Ok(meta) = fs::symlink_metadata(&candidate) {
                excluded.insert(FileId::from(&meta));
                matched[index] = true;
                // Si es un enlace, tampoco se lee su destino por su ruta real.
                if let Ok(target) = fs::metadata(&candidate) {
                    excluded.insert(FileId::from(&target));
                }
            }
        }
    }
    let mut unmatched = Vec::new();
    for (index, exclusion) in exclusions.iter().enumerate() {
        if !matched[index] {
            unmatched.push(exclusion.clone());
        }
    }

    let mut scan = Scan {
        items: Vec::new(),
        unmatched,
    };
    let mut seen_canonical: HashSet<PathBuf> = HashSet::new();
    let mut used_names: HashSet<String> = HashSet::new();
    let mut total_files = 0usize;

    for folder in folders {
        if cancel.is_cancelled() {
            return Err(interrupted());
        }
        let display_root = unique_folder_name(folder, &mut used_names);
        let folder_meta = match fs::metadata(folder) {
            Ok(meta) => meta,
            Err(err) => {
                let reason = if err.kind() == io::ErrorKind::PermissionDenied {
                    UnreadableReason::Denied
                } else {
                    UnreadableReason::MissingFolder
                };
                scan.items.push(ScanItem::Unreadable(Unreadable {
                    path: folder.to_string_lossy().into_owned(),
                    reason,
                }));
                continue;
            }
        };
        if !folder_meta.is_dir() {
            scan.items.push(ScanItem::Unreadable(Unreadable {
                path: folder.to_string_lossy().into_owned(),
                reason: UnreadableReason::MissingFolder,
            }));
            continue;
        }
        if is_inside_excluded(folder, &excluded) {
            continue;
        }

        let mut scanner = Scanner {
            excluded: &excluded,
            items: &mut scan.items,
            seen_canonical: &mut seen_canonical,
            cancel,
            folder_root: folder,
            display_root: &display_root,
            total_files: &mut total_files,
            stopped: false,
        };
        scanner.walk(folder, Path::new(""))?;
        if scanner.stopped {
            break;
        }
    }

    Ok(scan)
}

fn is_inside_excluded(folder: &Path, excluded: &HashSet<FileId>) -> bool {
    let canonical = fs::canonicalize(folder).ok();
    let path = canonical.as_deref().unwrap_or(folder);
    for ancestor in path.ancestors() {
        if let Ok(meta) = fs::symlink_metadata(ancestor) {
            if excluded.contains(&FileId::from(&meta)) {
                return true;
            }
        }
    }
    false
}

fn unique_folder_name(folder: &Path, used: &mut HashSet<String>) -> String {
    let base = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| folder.to_string_lossy().into_owned());
    if used.insert(base.clone()) {
        return base;
    }
    let mut suffix = 2usize;
    loop {
        let candidate = format!("{base} ({suffix})");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        suffix += 1;
    }
}

fn display_path(root: &str, relative: &Path) -> String {
    let mut parts = Vec::new();
    for component in relative.components() {
        if let Component::Normal(part) = component {
            parts.push(part.to_string_lossy().into_owned());
        }
    }
    if parts.is_empty() {
        root.to_owned()
    } else {
        format!("{root}/{}", parts.join("/"))
    }
}

struct Scanner<'a> {
    excluded: &'a HashSet<FileId>,
    items: &'a mut Vec<ScanItem>,
    seen_canonical: &'a mut HashSet<PathBuf>,
    cancel: &'a CancellationToken,
    folder_root: &'a Path,
    display_root: &'a str,
    total_files: &'a mut usize,
    stopped: bool,
}

impl Scanner<'_> {
    fn walk(&mut self, dir: &Path, relative: &Path) -> io::Result<()> {
        if self.stopped {
            return Ok(());
        }
        if self.cancel.is_cancelled() {
            return Err(interrupted());
        }
        let read_dir = match fs::read_dir(dir) {
            Ok(read_dir) => read_dir,
            Err(err) => {
                let path = if dir == self.folder_root {
                    self.folder_root.to_string_lossy().into_owned()
                } else {
                    display_path(self.display_root, relative)
                };
                let reason = if err.kind() == io::ErrorKind::PermissionDenied {
                    UnreadableReason::Denied
                } else {
                    UnreadableReason::Damaged
                };
                self.items
                    .push(ScanItem::Unreadable(Unreadable { path, reason }));
                return Ok(());
            }
        };
        let mut entries = Vec::new();
        for entry in read_dir {
            match entry {
                Ok(entry) => entries.push(entry),
                Err(err) => {
                    if err.kind() == io::ErrorKind::PermissionDenied {
                        let path = if dir == self.folder_root {
                            self.folder_root.to_string_lossy().into_owned()
                        } else {
                            display_path(self.display_root, relative)
                        };
                        self.items.push(ScanItem::Unreadable(Unreadable {
                            path,
                            reason: UnreadableReason::Denied,
                        }));
                        return Ok(());
                    }
                }
            }
        }
        entries.sort_by_key(|entry| entry.file_name());

        for entry in entries {
            if self.stopped {
                return Ok(());
            }
            if self.cancel.is_cancelled() {
                return Err(interrupted());
            }
            let name = entry.file_name();
            let name_text = name.to_string_lossy();
            if name_text.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let meta = match fs::symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(err) => {
                    if err.kind() == io::ErrorKind::PermissionDenied {
                        let display = display_path(self.display_root, &relative.join(&name));
                        self.items.push(ScanItem::Unreadable(Unreadable {
                            path: display,
                            reason: UnreadableReason::Denied,
                        }));
                    }
                    continue;
                }
            };
            let file_type = meta.file_type();
            if file_type.is_symlink() {
                continue;
            }
            if self.excluded.contains(&FileId::from(&meta)) {
                continue;
            }
            let child_relative = relative.join(&name);
            if file_type.is_dir() {
                if name_text == "node_modules" || name_text == "target" {
                    continue;
                }
                self.walk(&path, &child_relative)?;
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let kind = match document_kind(&path) {
                Some(kind) => kind,
                None => continue,
            };
            let display = display_path(self.display_root, &child_relative);
            let canonical = match fs::canonicalize(&path) {
                Ok(canonical) => canonical,
                Err(err) => {
                    let reason = if err.kind() == io::ErrorKind::PermissionDenied {
                        UnreadableReason::Denied
                    } else {
                        UnreadableReason::Damaged
                    };
                    self.items.push(ScanItem::Unreadable(Unreadable {
                        path: display,
                        reason,
                    }));
                    continue;
                }
            };
            if !self.seen_canonical.insert(canonical.clone()) {
                continue;
            }
            if *self.total_files >= MAX_FILES {
                self.items.push(ScanItem::Unreadable(Unreadable {
                    path: self.folder_root.to_string_lossy().into_owned(),
                    reason: UnreadableReason::Limit,
                }));
                self.stopped = true;
                return Ok(());
            }
            *self.total_files += 1;
            if meta.len() > MAX_FILE_BYTES {
                self.items.push(ScanItem::Unreadable(Unreadable {
                    path: display,
                    reason: UnreadableReason::TooBig,
                }));
                continue;
            }
            match kind {
                DocumentKind::Markdown | DocumentKind::Text => {
                    let bytes = match fs::read(&path) {
                        Ok(bytes) => bytes,
                        Err(err) => {
                            let reason = if err.kind() == io::ErrorKind::PermissionDenied {
                                UnreadableReason::Denied
                            } else {
                                UnreadableReason::Damaged
                            };
                            self.items.push(ScanItem::Unreadable(Unreadable {
                                path: display,
                                reason,
                            }));
                            continue;
                        }
                    };
                    let decoded = text::decode_bytes(&bytes);
                    let sections = match kind {
                        DocumentKind::Markdown => text::parse_markdown(&decoded),
                        DocumentKind::Text => text::parse_text(&decoded),
                        _ => unreachable!(),
                    };
                    self.items.push(ScanItem::File(SourceFile {
                        path: display,
                        sections,
                    }));
                }
                DocumentKind::Pdf | DocumentKind::Docx => {
                    let binary_kind = if kind == DocumentKind::Pdf {
                        BinaryKind::Pdf
                    } else {
                        BinaryKind::Docx
                    };
                    self.items.push(ScanItem::Binary(BinaryJob {
                        path,
                        cache_key: canonical.to_string_lossy().into_owned(),
                        display,
                        kind: binary_kind,
                        size: meta.len(),
                        modified: modified_nanos(&meta),
                    }));
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DocumentKind {
    Markdown,
    Text,
    Pdf,
    Docx,
}

fn document_kind(path: &Path) -> Option<DocumentKind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "md" | "markdown" => Some(DocumentKind::Markdown),
        "txt" => Some(DocumentKind::Text),
        "pdf" => Some(DocumentKind::Pdf),
        "docx" => Some(DocumentKind::Docx),
        _ => None,
    }
}

fn modified_nanos(meta: &fs::Metadata) -> Option<u64> {
    let duration = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(duration.as_nanos()).ok()
}

fn interrupted() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelado")
}
