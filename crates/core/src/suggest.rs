//! Propuesta de comandos de preparación y comprobación a partir de los manifiestos.

use std::collections::BTreeSet;

use harness_workspace::SourceTree;
use serde::Serialize;

use crate::model::Check;

/// Comandos propuestos para un proyecto. No se ejecutan ni se guardan aquí.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub setup: Vec<String>,
    pub checks: Vec<Check>,
}

/// Manifiestos y flujos que interesan para proponer comandos.
pub fn suggest_wants(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        [name] => is_manifest(name),
        [folder, name] if !folder.is_empty() => is_manifest(name),
        [first, second, file] if *first == ".github" && *second == "workflows" => {
            is_workflow_file(file)
        }
        _ => false,
    }
}

fn is_manifest(name: &str) -> bool {
    matches!(name, "package.json" | "Cargo.toml" | "go.mod")
}

fn is_workflow_file(name: &str) -> bool {
    name.strip_suffix(".yml")
        .is_some_and(|stem| !stem.is_empty())
        || name
            .strip_suffix(".yaml")
            .is_some_and(|stem| !stem.is_empty())
}

/// Calcula la propuesta sin ejecutar nada; el resultado solo depende del árbol recibido.
pub fn suggest(tree: &SourceTree) -> Suggestion {
    let mut all_paths: BTreeSet<&str> = tree.paths.iter().map(String::as_str).collect();
    all_paths.extend(tree.files.keys().map(String::as_str));

    let mut folders = BTreeSet::new();
    for path in &all_paths {
        if let Some((folder, _)) = path.split_once('/') {
            if is_folder_candidate(folder) {
                folders.insert(folder.to_string());
            }
        }
    }

    let root_package = tree
        .files
        .get("package.json")
        .and_then(|bytes| parse_json(bytes));
    let root_has_workspaces = root_package
        .as_ref()
        .is_some_and(|value| value.get("workspaces").is_some());
    let has_pnpm_workspace = all_paths.contains("pnpm-workspace.yaml");
    let node_root_only = root_has_workspaces || has_pnpm_workspace;

    let root_cargo = tree
        .files
        .get("Cargo.toml")
        .and_then(|bytes| parse_cargo(bytes));
    let root_has_workspace = root_cargo
        .as_ref()
        .is_some_and(|table| table.contains_key("workspace"));
    let excluded = root_cargo
        .as_ref()
        .and_then(|table| table.get("workspace"))
        .and_then(|value| value.as_table())
        .and_then(|workspace| workspace.get("exclude"))
        .and_then(|value| value.as_array())
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry.as_str())
                .map(|entry| {
                    entry
                        .strip_prefix("./")
                        .unwrap_or(entry)
                        .trim_end_matches('/')
                        .to_string()
                })
                .collect::<BTreeSet<_>>()
        })
        .unwrap_or_default();

    let (format_command, clippy_command) = cargo_workflow_commands(tree, &all_paths);

    let mut builder = Builder {
        tree,
        all_paths,
        setup: Vec::new(),
        checks: Vec::new(),
        used_names: BTreeSet::new(),
    };

    builder.node("", node_root_only);
    builder.rust_root(
        root_cargo.as_ref(),
        root_has_workspace,
        format_command,
        clippy_command,
    );
    builder.go("");

    for folder in folders {
        builder.node(&folder, node_root_only);
        let folder_rust_counts =
            root_cargo.is_none() || !root_has_workspace || excluded.contains(&folder);
        if folder_rust_counts {
            builder.rust_folder(&folder);
        }
        builder.go(&folder);
    }

    Suggestion {
        setup: builder.setup,
        checks: builder.checks,
    }
}

fn is_folder_candidate(folder: &str) -> bool {
    if folder.is_empty() || folder.starts_with('.') || folder.starts_with('-') {
        return false;
    }
    if matches!(
        folder,
        "e2e" | "example" | "examples" | "fixtures" | "docs" | "demo"
    ) {
        return false;
    }
    folder
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn parse_json(bytes: &[u8]) -> Option<serde_json::Value> {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .filter(|value| value.is_object())
}

fn parse_cargo(bytes: &[u8]) -> Option<toml::Table> {
    let text = std::str::from_utf8(bytes).ok()?;
    text.parse::<toml::Table>().ok()
}

struct Builder<'a> {
    tree: &'a SourceTree,
    all_paths: BTreeSet<&'a str>,
    setup: Vec<String>,
    checks: Vec<Check>,
    used_names: BTreeSet<String>,
}

impl Builder<'_> {
    fn has(&self, path: &str) -> bool {
        self.all_paths.contains(path)
    }

    fn dir_path(folder: &str, name: &str) -> String {
        if folder.is_empty() {
            name.to_string()
        } else {
            format!("{folder}/{name}")
        }
    }

    fn prefix(folder: &str, command: &str) -> String {
        if folder.is_empty() {
            command.to_string()
        } else {
            format!("cd {folder} && {command}")
        }
    }

    fn add_check(&mut self, folder: &str, name: &str, command: String) {
        let base = if folder.is_empty() {
            name.to_string()
        } else {
            format!("{folder}: {name}")
        };
        let mut chosen = base.clone();
        let mut number = 2u32;
        while self.used_names.contains(&chosen) {
            chosen = format!("{base} {number}");
            number += 1;
        }
        self.used_names.insert(chosen.clone());
        self.checks.push(Check {
            name: chosen,
            command,
            fix: None,
        });
    }

    fn node(&mut self, folder: &str, node_root_only: bool) {
        if !folder.is_empty() && node_root_only {
            return;
        }
        let package_path = Self::dir_path(folder, "package.json");
        let Some(package) = self
            .tree
            .files
            .get(&package_path)
            .and_then(|bytes| parse_json(bytes))
        else {
            return;
        };
        let Some(object) = package.as_object() else {
            return;
        };

        let has_pnpm = self.has(&Self::dir_path(folder, "pnpm-lock.yaml"));
        let has_bun = self.has(&Self::dir_path(folder, "bun.lock"))
            || self.has(&Self::dir_path(folder, "bun.lockb"));
        let has_yarn = self.has(&Self::dir_path(folder, "yarn.lock"));
        let has_yarn_rc = self.has(&Self::dir_path(folder, ".yarnrc.yml"));
        let has_npm = self.has(&Self::dir_path(folder, "package-lock.json"));
        let has_dependencies = ["dependencies", "devDependencies"].iter().any(|key| {
            object
                .get(*key)
                .and_then(|value| value.as_object())
                .is_some_and(|deps| !deps.is_empty())
        });

        let (setup_command, run_command) = if has_pnpm {
            (Some("pnpm install --frozen-lockfile"), "pnpm run")
        } else if has_bun {
            (Some("bun install --frozen-lockfile"), "bun run")
        } else if has_yarn && has_yarn_rc {
            (Some("yarn install --immutable"), "yarn run")
        } else if has_yarn {
            (Some("yarn install --frozen-lockfile"), "yarn run")
        } else if has_npm {
            (Some("npm ci"), "npm run")
        } else if has_dependencies {
            (Some("npm install"), "npm run")
        } else {
            (None, "npm run")
        };
        if let Some(command) = setup_command {
            self.setup.push(Self::prefix(folder, command));
        }

        let Some(scripts) = object.get("scripts").and_then(|value| value.as_object()) else {
            return;
        };
        for script in ["check", "typecheck", "lint", "test"] {
            let Some(body) = scripts.get(script).and_then(|value| value.as_str()) else {
                continue;
            };
            if script_is_omitted(body) {
                continue;
            }
            let command = Self::prefix(folder, &format!("{run_command} {script}"));
            self.add_check(folder, script, command);
        }
    }

    fn rust_root(
        &mut self,
        root_cargo: Option<&toml::Table>,
        root_has_workspace: bool,
        format_command: Option<String>,
        clippy_command: Option<String>,
    ) {
        if root_cargo.is_none() {
            return;
        }
        if let Some(command) = format_command {
            self.add_check("", "formato", command);
        }
        if let Some(command) = clippy_command {
            self.add_check("", "clippy", command);
        }
        let test_command = if root_has_workspace {
            "cargo test --workspace"
        } else {
            "cargo test"
        };
        self.add_check("", "tests", test_command.to_string());
    }

    fn rust_folder(&mut self, folder: &str) {
        let path = Self::dir_path(folder, "Cargo.toml");
        let Some(table) = self
            .tree
            .files
            .get(&path)
            .and_then(|bytes| parse_cargo(bytes))
        else {
            return;
        };
        let test_command = if table.contains_key("workspace") {
            Self::prefix(folder, "cargo test --workspace")
        } else {
            Self::prefix(folder, "cargo test")
        };
        self.add_check(folder, "tests", test_command);
    }

    fn go(&mut self, folder: &str) {
        let path = Self::dir_path(folder, "go.mod");
        let Some(bytes) = self.tree.files.get(&path) else {
            return;
        };
        if std::str::from_utf8(bytes).is_err() {
            return;
        }
        let vet = Self::prefix(folder, "go vet ./...");
        let tests = Self::prefix(folder, "go test ./...");
        self.add_check(folder, "vet", vet);
        self.add_check(folder, "tests", tests);
    }
}

fn script_is_omitted(script: &str) -> bool {
    if script.contains("no test specified") {
        return true;
    }
    script.split_whitespace().any(|word| {
        matches!(word, "-w" | "--fix" | "--write")
            || (word.starts_with("--watch") && !word.ends_with("=false"))
    })
}

fn cargo_workflow_commands(
    tree: &SourceTree,
    all_paths: &BTreeSet<&str>,
) -> (Option<String>, Option<String>) {
    let mut workflows: Vec<&str> = all_paths
        .iter()
        .copied()
        .filter(|path| {
            path.strip_prefix(".github/workflows/")
                .is_some_and(|file| !file.contains('/') && is_workflow_file(file))
        })
        .collect();
    workflows.sort();

    let mut format = None;
    let mut clippy = None;
    for path in workflows {
        if format.is_some() && clippy.is_some() {
            break;
        }
        let Some(bytes) = tree.files.get(path) else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(bytes) else {
            continue;
        };
        for line in text.lines() {
            let Some(command) = workflow_command(line) else {
                continue;
            };
            // Sin `--check`, o con `--fix`, corregirían en vez de comprobar.
            let has = |word: &str| command.split_whitespace().any(|part| part == word);
            if format.is_none() && starts_with_command(&command, "cargo fmt") && has("--check") {
                format = Some(command);
            } else if clippy.is_none()
                && starts_with_command(&command, "cargo clippy")
                && !has("--fix")
            {
                clippy = Some(command);
            }
        }
    }
    (format, clippy)
}

fn workflow_command(line: &str) -> Option<String> {
    let mut command = line.trim();
    loop {
        if let Some(rest) = command.strip_prefix("- ") {
            command = rest.trim();
            continue;
        }
        if let Some(rest) = command.strip_prefix("run: ") {
            command = rest.trim();
            continue;
        }
        break;
    }
    if !starts_with_command(command, "cargo fmt") && !starts_with_command(command, "cargo clippy") {
        return None;
    }
    let allowed = command.chars().all(|ch| {
        ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '-' | '_' | '.' | '/' | '=' | ':' | ',')
    });
    if !allowed {
        return None;
    }
    Some(command.to_string())
}

fn starts_with_command(command: &str, prefix: &str) -> bool {
    command
        .strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}
