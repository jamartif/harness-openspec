//! Descubrimiento y lectura de las skills instaladas y propias.

mod agents;
mod header;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

pub use agents::{discover_agents, AgentTemplate};

const MAX_SKILL_BYTES: u64 = 64 * 1024;
const MAX_DOCS_BYTES: u64 = 200 * 1024;
const MAX_DOC_DEPTH: usize = 4;
const MAX_ENTRIES: usize = 2000;
const MAX_OMITTED_PATHS: usize = 50;
const MAX_NAME_CHARS: usize = 100;
const MAX_DESCRIPTION_CHARS: usize = 2000;

/// Carpetas desde las que se buscan skills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRoots {
    pub home: PathBuf,
    pub repo: PathBuf,
    pub own: PathBuf,
}

/// Tipo de origen de una skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OriginKind {
    Claude,
    Codex,
    Copilot,
    OpenCode,
    Shared,
    Plugin,
    Repository,
    Own,
}

/// Origen con su etiqueta para la interfaz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub kind: OriginKind,
    pub label: String,
}

/// Aviso sobre algo que la skill pide o trae y no se le dará al agente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillWarning {
    Commands,
    Tools,
    Files,
}

/// Motivo por el que una skill no se puede activar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkillProblem {
    Unreadable,
    TooLarge,
    Empty,
}

/// Datos visibles de una skill encontrada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub origin: Origin,
    pub location: String,
    pub hash: String,
    pub instructions_chars: usize,
    pub documents_chars: usize,
    pub documents: Vec<String>,
    pub documents_too_large: bool,
    pub omitted: Vec<String>,
    pub omitted_count: usize,
    pub warnings: Vec<SkillWarning>,
    pub problem: Option<SkillProblem>,
}

/// Documento de apoyo entregable de una skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillDocument {
    pub path: String,
    pub text: String,
}

/// Contenido completo de una skill, tal como se copia y se guarda.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub documents: Vec<SkillDocument>,
}

/// Error al buscar una skill concreta.
#[derive(Debug, Error)]
pub enum SkillError {
    #[error("no se encontró la skill: {0}")]
    NotFound(String),
}

impl Snapshot {
    /// SHA-256 en hexadecimal de nombre, descripción, instrucciones y
    /// documentos (ruta y texto), cada campo precedido de su longitud.
    pub fn hash(&self) -> String {
        let mut hasher = Sha256::new();
        feed(&mut hasher, &self.name);
        feed(&mut hasher, &self.description);
        feed(&mut hasher, &self.instructions);
        for document in &self.documents {
            feed(&mut hasher, &document.path);
            feed(&mut hasher, &document.text);
        }
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

fn feed(hasher: &mut Sha256, value: &str) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value.as_bytes());
}

struct Candidate {
    id: String,
    origin: Origin,
    folder: PathBuf,
}

struct Collector {
    repo_real: Option<PathBuf>,
    seen_ids: HashSet<String>,
    seen_real: HashSet<PathBuf>,
    out: Vec<Candidate>,
}

impl Collector {
    fn new(roots: &SkillRoots) -> Self {
        Self {
            repo_real: fs::canonicalize(&roots.repo).ok(),
            seen_ids: HashSet::new(),
            seen_real: HashSet::new(),
            out: Vec::new(),
        }
    }

    fn add(&mut self, folder: PathBuf, id: String, origin: Origin, in_repo: bool) {
        let Ok(real) = fs::canonicalize(&folder) else {
            return;
        };
        if in_repo {
            let Some(repo) = &self.repo_real else {
                return;
            };
            if !real.starts_with(repo) {
                return;
            }
        }
        let skill_md = folder.join("SKILL.md");
        match fs::symlink_metadata(&skill_md) {
            Ok(meta) if meta.file_type().is_file() => {}
            _ => return,
        }
        if self.seen_ids.contains(&id) || self.seen_real.contains(&real) {
            return;
        }
        self.seen_ids.insert(id.clone());
        self.seen_real.insert(real);
        self.out.push(Candidate { id, origin, folder });
    }
}

fn sorted_dirs(path: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let folder = entry.path();
        match fs::metadata(&folder) {
            Ok(meta) if meta.is_dir() => {}
            _ => continue,
        }
        dirs.push((name, folder));
    }
    dirs.sort_by(|left, right| left.0.cmp(&right.0));
    dirs
}

fn scan_table_dir(
    collector: &mut Collector,
    dir: &Path,
    in_repo: bool,
    skip: Option<&str>,
    make: impl Fn(&str) -> (String, Origin),
) {
    for (name, folder) in sorted_dirs(dir) {
        if skip.is_some_and(|skip| skip == name) {
            continue;
        }
        let (id, origin) = make(&name);
        collector.add(folder, id, origin, in_repo);
    }
}

fn candidates(roots: &SkillRoots) -> Vec<Candidate> {
    let mut collector = Collector::new(roots);

    scan_table_dir(&mut collector, &roots.own, false, None, |folder| {
        (
            format!("own:{folder}"),
            Origin {
                kind: OriginKind::Own,
                label: "Tuya".to_owned(),
            },
        )
    });

    for base in [
        ".claude/skills",
        ".agents/skills",
        ".codex/skills",
        ".github/skills",
        ".opencode/skills",
        ".opencode/skill",
    ] {
        let dir = roots.repo.join(base);
        scan_table_dir(&mut collector, &dir, true, None, |folder| {
            (
                format!("repo:{base}/{folder}"),
                Origin {
                    kind: OriginKind::Repository,
                    label: "Repositorio".to_owned(),
                },
            )
        });
    }

    let shared = roots.home.join(".agents/skills");
    scan_table_dir(&mut collector, &shared, false, None, |folder| {
        (
            format!("agents:{folder}"),
            Origin {
                kind: OriginKind::Shared,
                label: "Compartida".to_owned(),
            },
        )
    });

    let claude = roots.home.join(".claude/skills");
    scan_table_dir(&mut collector, &claude, false, Some("synced"), |folder| {
        (
            format!("claude:{folder}"),
            Origin {
                kind: OriginKind::Claude,
                label: "Claude".to_owned(),
            },
        )
    });
    let synced = claude.join("synced");
    for (_account, account_dir) in sorted_dirs(&synced) {
        scan_table_dir(&mut collector, &account_dir, false, None, |folder| {
            (
                format!("claude-synced:{folder}"),
                Origin {
                    kind: OriginKind::Claude,
                    label: "Claude, sincronizada".to_owned(),
                },
            )
        });
    }

    let installed = roots.home.join(".claude/plugins/installed_plugins.json");
    for (key, install_path) in installed_plugins(&installed, &roots.repo) {
        let name = key.split('@').next().unwrap_or(&key);
        let name = if name.is_empty() { key.as_str() } else { name };
        let origin = Origin {
            kind: OriginKind::Plugin,
            label: format!("Plugin {name}"),
        };
        let dir = install_path.join("skills");
        scan_table_dir(&mut collector, &dir, false, None, |folder| {
            (format!("plugin:{key}:{folder}"), origin.clone())
        });
    }

    let synced_plugins = roots.home.join(".claude/plugins/synced");
    for (_account, account_dir) in sorted_dirs(&synced_plugins) {
        for (plugin, plugin_dir) in sorted_dirs(&account_dir) {
            if plugin.contains('~') {
                continue;
            }
            let origin = Origin {
                kind: OriginKind::Plugin,
                label: format!("Plugin {plugin}"),
            };
            let dir = plugin_dir.join("skills");
            scan_table_dir(&mut collector, &dir, false, None, |folder| {
                (format!("plugin:{plugin}:{folder}"), origin.clone())
            });
        }
    }

    let codex = roots.home.join(".codex/skills");
    scan_table_dir(&mut collector, &codex, false, None, |folder| {
        (
            format!("codex:{folder}"),
            Origin {
                kind: OriginKind::Codex,
                label: "Codex".to_owned(),
            },
        )
    });

    let copilot = roots.home.join(".copilot/skills");
    scan_table_dir(&mut collector, &copilot, false, None, |folder| {
        (
            format!("copilot:{folder}"),
            Origin {
                kind: OriginKind::Copilot,
                label: "GitHub Copilot".to_owned(),
            },
        )
    });

    for base in [".config/opencode/skills", ".config/opencode/skill"] {
        let dir = roots.home.join(base);
        scan_table_dir(&mut collector, &dir, false, None, |folder| {
            (
                format!("opencode:{folder}"),
                Origin {
                    kind: OriginKind::OpenCode,
                    label: "OpenCode".to_owned(),
                },
            )
        });
    }

    collector.out
}

fn installed_plugins(path: &Path, repo: &Path) -> Vec<(String, PathBuf)> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return Vec::new();
    };
    let Some(plugins) = value.get("plugins").and_then(|item| item.as_object()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (key, entries) in plugins {
        let Some(entries) = entries.as_array() else {
            continue;
        };
        for entry in entries {
            let Some(entry) = entry.as_object() else {
                continue;
            };
            let Some(install) = entry.get("installPath").and_then(|item| item.as_str()) else {
                continue;
            };
            match entry.get("projectPath") {
                None | Some(serde_json::Value::Null) => {}
                Some(serde_json::Value::String(project)) => {
                    if !same_repo(Path::new(project), repo) {
                        continue;
                    }
                }
                Some(_) => continue,
            }
            if install.is_empty() {
                continue;
            }
            found.push((key.clone(), PathBuf::from(install)));
        }
    }
    found
}

fn same_repo(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

/// Busca las skills en todas las carpetas, en el orden del diseño.
pub fn discover(roots: &SkillRoots) -> Vec<SkillInfo> {
    candidates(roots)
        .iter()
        .map(|candidate| inspect(candidate).0)
        .collect()
}

/// Lee la skill con ese identificador sin convertirlo nunca en una ruta.
pub fn read(roots: &SkillRoots, id: &str) -> Result<(SkillInfo, Snapshot), SkillError> {
    let Some(candidate) = candidates(roots)
        .into_iter()
        .find(|candidate| candidate.id == id)
    else {
        return Err(SkillError::NotFound(id.to_owned()));
    };
    Ok(inspect(&candidate))
}

fn inspect(candidate: &Candidate) -> (SkillInfo, Snapshot) {
    let folder_name = candidate
        .folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut name = folder_name.clone();
    let mut description = String::new();
    let mut instructions = String::new();
    let mut documents = Vec::new();
    let mut documents_chars = 0usize;
    let mut document_names = Vec::new();
    let mut documents_too_large = false;
    let mut omitted = Vec::new();
    let skill_md = candidate.folder.join("SKILL.md");
    let mut tools = false;
    let problem = match fs::symlink_metadata(&skill_md) {
        Ok(meta) if meta.file_type().is_file() => {
            if meta.len() > MAX_SKILL_BYTES {
                Some(SkillProblem::TooLarge)
            } else {
                match fs::read(&skill_md) {
                    Ok(bytes) if bytes.len() as u64 > MAX_SKILL_BYTES => {
                        Some(SkillProblem::TooLarge)
                    }
                    Ok(bytes) => match decode_text(bytes) {
                        Ok(text) => {
                            let (header, body) = skill_parts(&text);
                            tools = header.tools;
                            if let Some(value) = header.name {
                                let value = value.trim();
                                if !value.is_empty() {
                                    name = truncate_chars(value, MAX_NAME_CHARS);
                                }
                            }
                            if let Some(value) = header.description {
                                description = truncate_chars(value.trim(), MAX_DESCRIPTION_CHARS);
                            }
                            instructions = body.trim().to_owned();
                            if instructions.is_empty() {
                                Some(SkillProblem::Empty)
                            } else {
                                None
                            }
                        }
                        Err(()) => Some(SkillProblem::Unreadable),
                    },
                    Err(_) => Some(SkillProblem::Unreadable),
                }
            }
        }
        _ => Some(SkillProblem::Unreadable),
    };

    if !matches!(
        problem,
        Some(SkillProblem::Unreadable | SkillProblem::TooLarge)
    ) {
        let mut scan = DocScan::default();
        walk_docs(&candidate.folder, "", 0, &mut scan);
        let mut docs = scan.docs;
        docs.sort_by(|left, right| left.rel.cmp(&right.rel));
        omitted.extend(scan.omitted);
        let mut total_bytes = 0u64;
        let mut too_large = false;
        let mut valid_docs = Vec::new();
        for doc in docs {
            if too_large {
                document_names.push(doc.rel);
                continue;
            }
            if doc.size > MAX_DOCS_BYTES {
                too_large = true;
                document_names.push(doc.rel);
                continue;
            }
            match fs::read(&doc.path) {
                Ok(bytes) => {
                    let size = bytes.len() as u64;
                    match decode_text(bytes) {
                        Ok(text) => {
                            total_bytes += size;
                            if total_bytes > MAX_DOCS_BYTES {
                                too_large = true;
                                document_names.push(doc.rel);
                                continue;
                            }
                            documents_chars += text.chars().count();
                            document_names.push(doc.rel.clone());
                            valid_docs.push(SkillDocument {
                                path: doc.rel,
                                text,
                            });
                        }
                        Err(()) => omitted.push(doc.rel),
                    }
                }
                Err(_) => omitted.push(doc.rel),
            }
        }
        if too_large {
            documents_too_large = true;
            valid_docs.clear();
            documents_chars = 0;
        } else {
            documents = valid_docs;
        }
    }

    omitted.sort();
    let omitted_count = omitted.len();
    let omitted: Vec<String> = omitted.into_iter().take(MAX_OMITTED_PATHS).collect();

    let snapshot = Snapshot {
        name: name.clone(),
        description: description.clone(),
        instructions: instructions.clone(),
        documents,
    };
    let hash = snapshot.hash();
    let mut warnings = Vec::new();
    if has_command_block(&instructions) {
        warnings.push(SkillWarning::Commands);
    }
    if tools {
        warnings.push(SkillWarning::Tools);
    }
    if omitted_count > 0 {
        warnings.push(SkillWarning::Files);
    }
    let info = SkillInfo {
        id: candidate.id.clone(),
        name,
        description,
        origin: candidate.origin.clone(),
        location: candidate.folder.to_string_lossy().into_owned(),
        hash,
        instructions_chars: instructions.chars().count(),
        documents_chars,
        documents: document_names,
        documents_too_large,
        omitted,
        omitted_count,
        warnings,
        problem,
    };
    (info, snapshot)
}

fn skill_parts(text: &str) -> (header::Header, &str) {
    match header::split(text) {
        Some((raw, body)) => (header::parse(raw), body),
        None => (header::Header::default(), text),
    }
}

fn decode_text(bytes: Vec<u8>) -> Result<String, ()> {
    let text = String::from_utf8(bytes).map_err(|_| ())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    if text.contains('\r') {
        Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Ok(text.to_owned())
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

struct DocCandidate {
    rel: String,
    path: PathBuf,
    size: u64,
}

#[derive(Default)]
struct DocScan {
    docs: Vec<DocCandidate>,
    omitted: Vec<String>,
    entries: usize,
}

fn is_doc_name(name: &str) -> bool {
    let Some(extension) = Path::new(name).extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "md" | "markdown" | "txt"
    )
}

fn walk_docs(folder: &Path, rel: &str, depth: usize, scan: &mut DocScan) {
    let dir = if rel.is_empty() {
        folder.to_path_buf()
    } else {
        folder.join(rel)
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mut items: Vec<_> = entries.flatten().collect();
    items.sort_by_key(|entry| entry.file_name());
    for entry in items {
        if scan.entries >= MAX_ENTRIES {
            return;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if rel.is_empty() && name == "SKILL.md" {
            continue;
        }
        scan.entries += 1;
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            scan.omitted.push(child_rel);
            continue;
        };
        let file_type = meta.file_type();
        if file_type.is_symlink() {
            scan.omitted.push(child_rel);
            continue;
        }
        if name.starts_with('.') || name == "node_modules" {
            scan.omitted.push(child_rel);
            continue;
        }
        if name.to_ascii_uppercase().starts_with("LICENSE") {
            continue;
        }
        if file_type.is_dir() {
            if depth + 1 >= MAX_DOC_DEPTH {
                scan.omitted.push(child_rel);
            } else {
                walk_docs(folder, &child_rel, depth + 1, scan);
            }
        } else if file_type.is_file() {
            if is_doc_name(&name) {
                scan.docs.push(DocCandidate {
                    rel: child_rel,
                    path,
                    size: meta.len(),
                });
            } else {
                scan.omitted.push(child_rel);
            }
        } else {
            scan.omitted.push(child_rel);
        }
    }
}

fn has_command_block(text: &str) -> bool {
    let mut fence: Option<(char, usize)> = None;
    for line in text.lines() {
        let trimmed = line.trim_start_matches(' ');
        let Some(first) = trimmed.chars().next() else {
            continue;
        };
        if first != '`' && first != '~' {
            continue;
        }
        let marker_len = trimmed.chars().take_while(|&ch| ch == first).count();
        if marker_len < 3 {
            continue;
        }
        if let Some((marker, open_len)) = fence {
            let rest: String = trimmed.chars().skip(marker_len).collect();
            if first == marker && marker_len >= open_len && rest.trim().is_empty() {
                fence = None;
            }
            continue;
        }
        let info: String = trimmed.chars().skip(marker_len).collect();
        let language = info
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            language.as_str(),
            "bash" | "sh" | "zsh" | "shell" | "console"
        ) {
            return true;
        }
        fence = Some((first, marker_len));
    }
    false
}
