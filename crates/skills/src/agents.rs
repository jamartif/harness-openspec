//! Descubrimiento de definiciones de agentes instaladas y del repositorio.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{
    decode_text, has_command_block, header, installed_plugins, truncate_chars, Origin, OriginKind,
    SkillProblem, SkillRoots, SkillWarning,
};

const MAX_AGENT_BYTES: u64 = 64 * 1024;
const MAX_AGENT_INSTRUCTIONS_CHARS: usize = 20_000;
const MAX_AGENT_DEPTH: usize = 4;
const MAX_ENTRIES_PER_FOLDER: usize = 2000;
const MAX_AGENTS: usize = 200;
const MAX_NAME_CHARS: usize = 60;
const MAX_DESCRIPTION_CHARS: usize = 2000;

/// Definición de agente encontrada en una carpeta instalada o del repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub origin: Origin,
    pub location: String,
    pub instructions: String,
    pub warnings: Vec<SkillWarning>,
    pub problem: Option<SkillProblem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Markdown,
    Toml,
}

#[derive(Debug, Clone)]
struct Candidate {
    id: String,
    path: PathBuf,
    origin: Origin,
    format: Format,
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

    fn scan(&mut self, dir: &Path, origin: Origin, id_prefix: &str, format: Format, in_repo: bool) {
        if self.out.len() >= MAX_AGENTS {
            return;
        }
        if in_repo {
            let Some(repo) = &self.repo_real else {
                return;
            };
            let Ok(real) = fs::canonicalize(dir) else {
                return;
            };
            if !real.starts_with(repo) {
                return;
            }
        }
        let mut found = Vec::new();
        let mut entries = 0usize;
        scan_dir(dir, "", 0, format, &mut entries, &mut found);
        found.sort_by(|left, right| left.0.cmp(&right.0));
        for (rel, path) in found {
            if self.out.len() >= MAX_AGENTS {
                return;
            }
            let Ok(real) = fs::canonicalize(&path) else {
                continue;
            };
            if in_repo {
                let Some(repo) = &self.repo_real else {
                    continue;
                };
                if !real.starts_with(repo) {
                    continue;
                }
            }
            let id = format!("{id_prefix}{rel}");
            if self.seen_ids.contains(&id) || self.seen_real.contains(&real) {
                continue;
            }
            self.seen_ids.insert(id.clone());
            self.seen_real.insert(real);
            self.out.push(Candidate {
                id,
                path,
                origin: origin.clone(),
                format,
            });
        }
    }
}

fn matches_format(name: &str, format: Format) -> bool {
    let Some(extension) = Path::new(name).extension().and_then(|value| value.to_str()) else {
        return false;
    };
    match format {
        Format::Markdown => extension.eq_ignore_ascii_case("md"),
        Format::Toml => extension.eq_ignore_ascii_case("toml"),
    }
}

fn scan_dir(
    dir: &Path,
    rel: &str,
    depth: usize,
    format: Format,
    entries: &mut usize,
    out: &mut Vec<(String, PathBuf)>,
) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<_> = read.flatten().collect();
    items.sort_by_key(|entry| entry.file_name());
    for entry in items {
        if *entries >= MAX_ENTRIES_PER_FOLDER {
            return;
        }
        *entries += 1;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if name.eq_ignore_ascii_case("README.md") {
            continue;
        }
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let file_type = meta.file_type();
        if file_type.is_symlink() {
            let Ok(target) = fs::metadata(&path) else {
                continue;
            };
            if target.is_file() && matches_format(&name, format) {
                out.push((child_rel, path));
            }
            continue;
        }
        if file_type.is_dir() {
            if depth + 1 >= MAX_AGENT_DEPTH {
                continue;
            }
            scan_dir(&path, &child_rel, depth + 1, format, entries, out);
        } else if file_type.is_file() && matches_format(&name, format) {
            out.push((child_rel, path));
        }
    }
}

fn candidates(roots: &SkillRoots) -> Vec<Candidate> {
    let mut collector = Collector::new(roots);
    let repo_origin = Origin {
        kind: OriginKind::Repository,
        label: "Repositorio".to_owned(),
    };
    for (base, format) in [
        (".claude/agents", Format::Markdown),
        (".github/agents", Format::Markdown),
        (".opencode/agents", Format::Markdown),
        (".opencode/agent", Format::Markdown),
        (".codex/agents", Format::Toml),
    ] {
        let dir = roots.repo.join(base);
        let prefix = format!("repo:{base}/");
        collector.scan(&dir, repo_origin.clone(), &prefix, format, true);
    }

    let claude = Origin {
        kind: OriginKind::Claude,
        label: "Claude".to_owned(),
    };
    collector.scan(
        &roots.home.join(".claude/agents"),
        claude,
        "claude:",
        Format::Markdown,
        false,
    );

    let installed = roots.home.join(".claude/plugins/installed_plugins.json");
    for (key, install_path) in installed_plugins(&installed, &roots.repo) {
        let name = key.split('@').next().unwrap_or(&key);
        let name = if name.is_empty() { key.as_str() } else { name };
        let origin = Origin {
            kind: OriginKind::Plugin,
            label: format!("Plugin {name}"),
        };
        let prefix = format!("plugin:{key}:");
        collector.scan(
            &install_path.join("agents"),
            origin,
            &prefix,
            Format::Markdown,
            false,
        );
    }

    let synced_plugins = roots.home.join(".claude/plugins/synced");
    let Ok(entries) = fs::read_dir(&synced_plugins) else {
        return finish_collector(roots, collector);
    };
    let mut accounts: Vec<_> = entries.flatten().collect();
    accounts.sort_by_key(|entry| entry.file_name());
    for account in accounts {
        let account_dir = account.path();
        if !account_dir.is_dir() {
            continue;
        }
        let Ok(plugins) = fs::read_dir(&account_dir) else {
            continue;
        };
        let mut plugins: Vec<_> = plugins.flatten().collect();
        plugins.sort_by_key(|entry| entry.file_name());
        for plugin in plugins {
            let plugin_name = plugin.file_name().to_string_lossy().into_owned();
            if plugin_name.contains('~') {
                continue;
            }
            let plugin_dir = plugin.path();
            if !plugin_dir.is_dir() {
                continue;
            }
            let origin = Origin {
                kind: OriginKind::Plugin,
                label: format!("Plugin {plugin_name}"),
            };
            let prefix = format!("plugin:{plugin_name}:");
            collector.scan(
                &plugin_dir.join("agents"),
                origin,
                &prefix,
                Format::Markdown,
                false,
            );
        }
    }

    finish_collector(roots, collector)
}

fn finish_collector(roots: &SkillRoots, mut collector: Collector) -> Vec<Candidate> {
    let codex = Origin {
        kind: OriginKind::Codex,
        label: "Codex".to_owned(),
    };
    collector.scan(
        &roots.home.join(".codex/agents"),
        codex,
        "codex:",
        Format::Toml,
        false,
    );

    let copilot = Origin {
        kind: OriginKind::Copilot,
        label: "GitHub Copilot".to_owned(),
    };
    collector.scan(
        &roots.home.join(".copilot/agents"),
        copilot,
        "copilot:",
        Format::Markdown,
        false,
    );

    let opencode = Origin {
        kind: OriginKind::OpenCode,
        label: "OpenCode".to_owned(),
    };
    for base in [".config/opencode/agents", ".config/opencode/agent"] {
        collector.scan(
            &roots.home.join(base),
            opencode.clone(),
            "opencode:",
            Format::Markdown,
            false,
        );
    }

    collector.out
}

/// Busca definiciones de agentes en todas las carpetas, en el orden del diseño.
pub fn discover_agents(roots: &SkillRoots) -> Vec<AgentTemplate> {
    candidates(roots).iter().map(inspect).collect()
}

fn one_line(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .collect();
    line.trim().to_owned()
}

fn inspect(candidate: &Candidate) -> AgentTemplate {
    let stem = candidate
        .path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut name = truncate_chars(&one_line(&stem), MAX_NAME_CHARS);
    let mut description = String::new();
    let mut instructions = String::new();
    let mut tools = false;
    let mut problem = None;

    match fs::metadata(&candidate.path) {
        Ok(meta) if meta.len() > MAX_AGENT_BYTES => problem = Some(SkillProblem::TooLarge),
        Ok(_) => match fs::read(&candidate.path) {
            Ok(bytes) if bytes.len() as u64 > MAX_AGENT_BYTES => {
                problem = Some(SkillProblem::TooLarge);
            }
            Ok(bytes) => match decode_text(bytes) {
                Err(()) => problem = Some(SkillProblem::Unreadable),
                Ok(text) => match candidate.format {
                    Format::Markdown => {
                        let (header, body) = match header::split(&text) {
                            Some((raw, body)) => (header::parse(raw), body),
                            None => (header::Header::default(), text.as_str()),
                        };
                        tools = header.tools;
                        if let Some(value) = header.name {
                            let value = one_line(&value);
                            if !value.is_empty() {
                                name = truncate_chars(&value, MAX_NAME_CHARS);
                            }
                        }
                        if let Some(value) = header.description {
                            description = truncate_chars(value.trim(), MAX_DESCRIPTION_CHARS);
                        }
                        let body = body.trim();
                        if body.chars().count() > MAX_AGENT_INSTRUCTIONS_CHARS {
                            problem = Some(SkillProblem::TooLarge);
                        } else if body.is_empty() {
                            problem = Some(SkillProblem::Empty);
                        } else {
                            instructions = body.to_owned();
                        }
                    }
                    Format::Toml => match toml::from_str::<toml::Value>(&text) {
                        Ok(toml::Value::Table(table)) => {
                            tools = table.contains_key("mcp_servers");
                            if let Some(value) = table.get("name").and_then(toml::Value::as_str) {
                                let value = one_line(value);
                                if !value.is_empty() {
                                    name = truncate_chars(&value, MAX_NAME_CHARS);
                                }
                            }
                            if let Some(value) =
                                table.get("description").and_then(toml::Value::as_str)
                            {
                                description = truncate_chars(value.trim(), MAX_DESCRIPTION_CHARS);
                            }
                            let body = table
                                .get("developer_instructions")
                                .and_then(toml::Value::as_str)
                                .map(str::trim)
                                .unwrap_or("");
                            if body.chars().count() > MAX_AGENT_INSTRUCTIONS_CHARS {
                                problem = Some(SkillProblem::TooLarge);
                            } else if body.is_empty() {
                                problem = Some(SkillProblem::Empty);
                            } else {
                                instructions = body.to_owned();
                            }
                        }
                        Ok(_) | Err(_) => problem = Some(SkillProblem::Unreadable),
                    },
                },
            },
            Err(_) => problem = Some(SkillProblem::Unreadable),
        },
        Err(_) => problem = Some(SkillProblem::Unreadable),
    }

    if problem.is_some() {
        instructions.clear();
    }
    let mut warnings = Vec::new();
    if tools {
        warnings.push(SkillWarning::Tools);
    }
    if has_command_block(&instructions) {
        warnings.push(SkillWarning::Commands);
    }
    AgentTemplate {
        id: candidate.id.clone(),
        name,
        description,
        origin: candidate.origin.clone(),
        location: candidate.path.to_string_lossy().into_owned(),
        instructions,
        warnings,
        problem,
    }
}
