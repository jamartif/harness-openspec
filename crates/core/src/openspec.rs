//! Invocaciones a la CLI de OpenSpec y manejo de los borradores en disco.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use harness_agents::SearchDirs;
use harness_runner::{filtered_env, run, Ending, ProcessOutput, ProcessSpec};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::model::CoreError;

/// Tiempo límite de cada llamada a OpenSpec.
const OPENSPEC_TIMEOUT: Duration = Duration::from_secs(60);
/// Tope de salida por flujo al invocar OpenSpec.
const OPENSPEC_MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
/// Caracteres de salida que se conservan en los mensajes de error.
const ERROR_OUTPUT_CHARS: usize = 2000;

/// Ejecutable de OpenSpec localizado y `PATH` con sus carpetas de búsqueda.
pub struct OpenSpec {
    program: PathBuf,
    search_path: OsString,
}

/// Borrador de cambio que devuelve el redactor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftOutput {
    pub change_id: String,
    pub title: String,
    pub proposal: String,
    pub design: Option<String>,
    pub skip_specs: bool,
    pub specs: Vec<DraftSpec>,
    pub tasks: Vec<DraftTask>,
    pub open_questions: Vec<String>,
}

/// Capacidad y contenido de su archivo de requisitos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftSpec {
    pub capability: String,
    pub content: String,
}

/// Tarea propuesta por el redactor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftTask {
    pub title: String,
    pub instructions: String,
    pub files: Vec<String>,
}

/// Esquema JSON estricto de la respuesta del redactor.
pub fn draft_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "additionalProperties": false,
        "required": [
            "changeId",
            "title",
            "proposal",
            "design",
            "skipSpecs",
            "specs",
            "tasks",
            "openQuestions"
        ],
        "properties": {
            "changeId": { "type": "string" },
            "title": { "type": "string" },
            "proposal": { "type": "string" },
            "design": { "type": ["string", "null"] },
            "skipSpecs": { "type": "boolean" },
            "specs": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["capability", "content"],
                    "properties": {
                        "capability": { "type": "string" },
                        "content": { "type": "string" }
                    }
                }
            },
            "tasks": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["title", "instructions", "files"],
                    "properties": {
                        "title": { "type": "string" },
                        "instructions": { "type": "string" },
                        "files": {
                            "type": "array",
                            "items": { "type": "string" }
                        }
                    }
                }
            },
            "openQuestions": {
                "type": "array",
                "items": { "type": "string" }
            }
        }
    })
}

/// Reglas del borrador: identificadores, tareas, textos y capacidades.
pub fn check_draft(draft: &DraftOutput) -> Vec<String> {
    let mut errors = Vec::new();

    if !is_identifier(&draft.change_id) {
        errors.push(format!(
            "changeId no es un identificador kebab-case válido: «{}»",
            draft.change_id
        ));
    }
    if draft.change_id == "archive" {
        errors.push("changeId no puede ser «archive»: OpenSpec reserva esa carpeta".to_owned());
    }
    if draft.title.trim().is_empty() {
        errors.push("el título del cambio está vacío".to_owned());
    }

    if draft.skip_specs && !draft.specs.is_empty() {
        errors.push("skipSpecs es true pero specs no está vacío".to_owned());
    }
    if !draft.skip_specs && draft.specs.is_empty() {
        errors.push("skipSpecs es false pero specs está vacío".to_owned());
    }

    let mut seen = HashSet::new();
    for spec in &draft.specs {
        if !is_identifier(&spec.capability) {
            errors.push(format!(
                "la capacidad «{}» no es un identificador kebab-case válido",
                spec.capability
            ));
        }
        if !seen.insert(spec.capability.as_str()) {
            errors.push(format!("la capacidad «{}» está repetida", spec.capability));
        }
    }

    if draft.tasks.is_empty() {
        errors.push("el borrador debe incluir al menos una tarea".to_owned());
    }
    for (index, task) in draft.tasks.iter().enumerate() {
        let number = index + 1;
        if task.title.trim().is_empty() {
            errors.push(format!("la tarea {number} no tiene título"));
        }
        if task.instructions.trim().is_empty() {
            errors.push(format!("la tarea {number} no tiene instrucciones"));
        }
    }

    errors
}

/// Normaliza las rutas de una tarea y avisa de las descartadas.
pub fn normalize_files(files: &[String]) -> (Vec<String>, Vec<String>) {
    let mut normalized = Vec::new();
    let mut warnings = Vec::new();
    for raw in files {
        match normalize_file(raw) {
            Ok(path) => normalized.push(path),
            Err(reason) => warnings.push(format!("ruta descartada «{raw}»: {reason}")),
        }
    }
    (normalized, warnings)
}

fn normalize_file(raw: &str) -> Result<String, &'static str> {
    if raw.is_empty() {
        return Err("está vacía");
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Err("es una ruta absoluta");
    }
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => {
                let Some(text) = part.to_str() else {
                    return Err("no es UTF-8 válido");
                };
                parts.push(text);
            }
            Component::ParentDir => return Err("contiene «..»"),
            Component::RootDir | Component::Prefix(_) => return Err("es una ruta absoluta"),
        }
    }
    if parts.is_empty() {
        return Err("no indica ningún archivo");
    }
    Ok(parts.join("/"))
}

fn is_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

/// Primer identificador de cambio libre, añadiendo `-2`, `-3`… si hace falta.
pub fn available_change_id(work: &Path, wanted: &str) -> String {
    let changes = work.join("openspec/changes");
    let mut candidate = wanted.to_owned();
    let mut suffix = 2u32;
    loop {
        if !path_exists(&changes.join(&candidate)) && !archived_change_exists(work, &candidate) {
            return candidate;
        }
        candidate = format!("{wanted}-{suffix}");
        suffix += 1;
    }
}

fn archived_change_exists(work: &Path, id: &str) -> bool {
    let archive = work.join("openspec/changes/archive");
    let Ok(entries) = fs::read_dir(archive) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return false;
        };
        archive_name_matches(name, id)
    })
}

fn archive_name_matches(name: &str, id: &str) -> bool {
    if name == id {
        return true;
    }
    if name.len() < 11 || !name.is_char_boundary(11) {
        return false;
    }
    let bytes = name.as_bytes();
    let date_prefix = &bytes[..11];
    if date_prefix[4] != b'-' || date_prefix[7] != b'-' || date_prefix[10] != b'-' {
        return false;
    }
    if !date_prefix
        .iter()
        .enumerate()
        .all(|(index, byte)| matches!(index, 4 | 7 | 10) || byte.is_ascii_digit())
    {
        return false;
    }
    &name[11..] == id
}

fn path_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn reject_symlink(path: &Path) -> Result<(), CoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(CoreError::OpenSpec(format!(
            "no se escribe a través de un enlace simbólico: {}",
            path.display()
        ))),
        _ => Ok(()),
    }
}

/// Crea las carpetas de `rel` bajo `base` sin seguir ningún enlace simbólico.
fn ensure_dir_no_symlink(base: &Path, rel: &str) -> Result<PathBuf, CoreError> {
    let mut path = base.to_path_buf();
    for part in rel.split('/').filter(|part| !part.is_empty()) {
        path.push(part);
        reject_symlink(&path)?;
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                if !meta.is_dir() {
                    return Err(CoreError::OpenSpec(format!(
                        "no es una carpeta: {}",
                        path.display()
                    )));
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => match fs::create_dir(&path) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    reject_symlink(&path)?;
                    let meta = fs::symlink_metadata(&path)?;
                    if !meta.is_dir() {
                        return Err(CoreError::OpenSpec(format!(
                            "no es una carpeta: {}",
                            path.display()
                        )));
                    }
                }
                Err(err) => return Err(CoreError::Io(err)),
            },
            Err(err) => return Err(CoreError::Io(err)),
        }
    }
    Ok(path)
}

fn write_file_no_symlink(dir: &Path, name: &str, content: &str) -> Result<(), CoreError> {
    let path = dir.join(name);
    reject_symlink(&path)?;
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() => {
            return Err(CoreError::OpenSpec(format!(
                "no es un archivo normal: {}",
                path.display()
            )));
        }
        _ => {}
    }
    fs::write(&path, content.as_bytes()).map_err(CoreError::Io)
}

/// Escribe el borrador en `openspec/changes/<change_id>/` y borra el anterior.
pub fn write_draft(
    work: &Path,
    change_id: &str,
    previous_id: Option<&str>,
    draft: &DraftOutput,
) -> Result<(), CoreError> {
    if !is_identifier(change_id) {
        return Err(CoreError::OpenSpec(format!(
            "identificador de cambio no válido: «{change_id}»"
        )));
    }
    if let Some(previous) = previous_id {
        if !is_identifier(previous) {
            return Err(CoreError::OpenSpec(format!(
                "identificador del borrador anterior no válido: «{previous}»"
            )));
        }
    }
    for spec in &draft.specs {
        if !is_identifier(&spec.capability) {
            return Err(CoreError::OpenSpec(format!(
                "capacidad no válida: «{}»",
                spec.capability
            )));
        }
    }
    let errors = check_draft(draft);
    if !errors.is_empty() {
        return Err(CoreError::OpenSpec(format!(
            "el borrador no es válido: {}",
            errors.join("; ")
        )));
    }

    reject_symlink(&work.join("openspec"))?;
    ensure_dir_no_symlink(work, "openspec/changes")?;

    let target_path = work.join("openspec/changes").join(change_id);
    let previous_is_target = previous_id == Some(change_id);

    if let Some(previous) = previous_id {
        let previous_path = work.join("openspec/changes").join(previous);
        reject_symlink(&previous_path)?;
        match fs::symlink_metadata(&previous_path) {
            Ok(meta) if meta.is_dir() => {
                fs::remove_dir_all(&previous_path).map_err(CoreError::Io)?;
            }
            Ok(_) => {
                return Err(CoreError::OpenSpec(format!(
                    "el borrador anterior no es una carpeta: {}",
                    previous_path.display()
                )));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(CoreError::Io(err)),
        }
    }

    reject_symlink(&target_path)?;
    if path_exists(&target_path) && !previous_is_target {
        return Err(CoreError::OpenSpec(format!(
            "ya existe la carpeta del cambio {change_id}"
        )));
    }

    let change_rel = format!("openspec/changes/{change_id}");
    let change_dir = ensure_dir_no_symlink(work, &change_rel)?;

    let metadata = if draft.skip_specs {
        "schema: spec-driven\nskip_specs: true\n"
    } else {
        "schema: spec-driven\n"
    };
    write_file_no_symlink(&change_dir, ".openspec.yaml", metadata)?;
    write_file_no_symlink(&change_dir, "proposal.md", &draft.proposal)?;
    if let Some(design) = &draft.design {
        write_file_no_symlink(&change_dir, "design.md", design)?;
    }
    for spec in &draft.specs {
        let spec_rel = format!("{change_rel}/specs/{}", spec.capability);
        let spec_dir = ensure_dir_no_symlink(work, &spec_rel)?;
        write_file_no_symlink(&spec_dir, "spec.md", &spec.content)?;
    }
    let tasks = render_tasks(&draft.tasks);
    write_file_no_symlink(&change_dir, "tasks.md", &tasks)?;
    Ok(())
}

fn render_tasks(tasks: &[DraftTask]) -> String {
    let mut out = String::from("## 1. Implementación\n");
    for (index, task) in tasks.iter().enumerate() {
        let title = task.title.replace(['\r', '\n'], " ");
        out.push('\n');
        out.push_str(&format!("- [ ] 1.{} {}\n", index + 1, title));
        let instructions = task.instructions.replace("\r\n", "\n").replace('\r', "\n");
        for line in instructions.lines() {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

impl OpenSpec {
    /// Busca `openspec` en las carpetas de búsqueda dadas.
    pub fn locate(dirs: &SearchDirs) -> Result<Self, CoreError> {
        let program = harness_agents::locate("openspec", dirs).ok_or_else(|| {
            CoreError::OpenSpec(
                "no se encontró el ejecutable openspec en las carpetas de búsqueda".to_owned(),
            )
        })?;
        let search_path = std::env::join_paths(dirs.as_slice().iter().map(|dir| dir.as_os_str()))
            .map_err(|_| {
            CoreError::OpenSpec("no se pudo construir el PATH de búsqueda".to_owned())
        })?;
        Ok(Self {
            program,
            search_path,
        })
    }

    /// Comprueba que la CLI instalada es de la serie 2.4.x.
    pub async fn check_version(
        &self,
        work: &Path,
        cancel: &CancellationToken,
        proc_dir: Option<&Path>,
    ) -> Result<(), CoreError> {
        let output = self
            .run_checked(work, &["--version"], "--version", cancel, proc_dir)
            .await?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let parsed = harness_agents::parse_version(Some(0), &stdout);
        let Some(version) = parsed.version else {
            return Err(CoreError::OpenSpec(format!(
                "no se pudo leer la versión de OpenSpec: {}",
                output_summary(&output)
            )));
        };
        if !is_supported_version(&version) {
            return Err(CoreError::OpenSpec(format!(
                "versión de OpenSpec no admitida: se encontró {version}; se necesita 2.4.x"
            )));
        }
        Ok(())
    }

    /// Inicializa OpenSpec en `work` si aún no existe `openspec/config.yaml`.
    pub async fn init(
        &self,
        work: &Path,
        cancel: &CancellationToken,
        proc_dir: Option<&Path>,
    ) -> Result<(), CoreError> {
        reject_symlink(&work.join("openspec"))?;
        reject_symlink(&work.join("openspec/changes"))?;
        let config = work.join("openspec/config.yaml");
        reject_symlink(&config)?;
        if path_exists(&config) {
            return Ok(());
        }
        self.run_checked(
            work,
            &["init", "--tools", "none", "."],
            "init",
            cancel,
            proc_dir,
        )
        .await?;
        Ok(())
    }

    /// Valida el cambio y devuelve un texto por problema ERROR o WARNING.
    pub async fn validate(
        &self,
        work: &Path,
        id: &str,
        cancel: &CancellationToken,
        proc_dir: Option<&Path>,
    ) -> Result<Vec<String>, CoreError> {
        if !is_identifier(id) {
            return Err(CoreError::OpenSpec(format!(
                "identificador de cambio no válido: «{id}»"
            )));
        }
        let output = self
            .run_raw(
                work,
                &["validate", id, "--strict", "--json"],
                cancel,
                proc_dir,
            )
            .await?;
        if matches!(output.ending, Ending::TimedOut) {
            return Err(CoreError::OpenSpec(format!(
                "openspec validate agotó el tiempo límite: {}",
                output_summary(&output)
            )));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let report: ValidateReport = serde_json::from_str(stdout.trim()).map_err(|err| {
            CoreError::OpenSpec(format!(
                "openspec validate no devolvió JSON válido ({err}): {}",
                output_summary(&output)
            ))
        })?;
        let Some(item) = report.items.first() else {
            return Err(CoreError::OpenSpec(format!(
                "openspec validate devolvió una respuesta sin elementos: {}",
                output_summary(&output)
            )));
        };
        if item.valid {
            return Ok(Vec::new());
        }
        let mut errors: Vec<String> = item
            .issues
            .iter()
            .filter(|issue| {
                issue.level.eq_ignore_ascii_case("ERROR")
                    || issue.level.eq_ignore_ascii_case("WARNING")
            })
            .map(|issue| {
                if issue.path.is_empty() {
                    issue.message.clone()
                } else {
                    format!("{}: {}", issue.path, issue.message)
                }
            })
            .collect();
        if errors.is_empty() {
            errors.push(format!("OpenSpec rechazó el cambio {id}"));
        }
        Ok(errors)
    }

    /// Marca una tarea en `tasks.md`; si aún no existe la línea, la añade marcada.
    pub fn mark_task(work: &Path, id: &str, number: usize, title: &str) -> Result<(), CoreError> {
        if !is_identifier(id) {
            return Err(CoreError::OpenSpec(format!(
                "identificador de cambio no válido: «{id}»"
            )));
        }
        reject_symlink(&work.join("openspec"))?;
        reject_symlink(&work.join("openspec/changes"))?;
        let change_path = work.join("openspec/changes").join(id);
        reject_symlink(&change_path)?;
        let tasks_path = change_path.join("tasks.md");
        reject_symlink(&tasks_path)?;
        let content = fs::read_to_string(&tasks_path).map_err(CoreError::Io)?;

        let marked_prefix = format!("- [x] 1.{number} ");
        let unmarked_prefix = format!("- [ ] 1.{number} ");
        if content
            .split_inclusive('\n')
            .any(|line| line.starts_with(&marked_prefix))
        {
            return Ok(());
        }

        let mut output = String::with_capacity(content.len() + 32);
        let mut replaced = false;
        for segment in content.split_inclusive('\n') {
            if !replaced && segment.starts_with(&unmarked_prefix) {
                output.push_str(&marked_prefix);
                output.push_str(&segment[unmarked_prefix.len()..]);
                replaced = true;
            } else {
                output.push_str(segment);
            }
        }
        if !replaced {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            if !output.is_empty() && !output.ends_with("\n\n") {
                output.push('\n');
            }
            output.push_str(&marked_prefix);
            output.push_str(&title.replace(['\r', '\n'], " "));
            output.push('\n');
        }
        fs::write(&tasks_path, output.as_bytes()).map_err(CoreError::Io)
    }

    /// Archiva el cambio y comprueba que se movió de la carpeta activa a la de archivo.
    pub async fn archive(
        &self,
        work: &Path,
        id: &str,
        cancel: &CancellationToken,
        proc_dir: Option<&Path>,
    ) -> Result<(), CoreError> {
        if !is_identifier(id) {
            return Err(CoreError::OpenSpec(format!(
                "identificador de cambio no válido: «{id}»"
            )));
        }
        reject_symlink(&work.join("openspec"))?;
        reject_symlink(&work.join("openspec/changes"))?;
        reject_symlink(&work.join("openspec/changes").join(id))?;

        let output = self
            .run_checked(work, &["archive", id, "--yes"], "archive", cancel, proc_dir)
            .await?;

        let active = work.join("openspec/changes").join(id);
        if path_exists(&active) {
            return Err(CoreError::OpenSpec(format!(
                "openspec archive no eliminó la carpeta activa del cambio {id}: {}",
                output_summary(&output)
            )));
        }
        if !archived_change_exists(work, id) {
            return Err(CoreError::OpenSpec(format!(
                "openspec archive no creó la carpeta archivada del cambio {id}: {}",
                output_summary(&output)
            )));
        }
        Ok(())
    }

    async fn run_raw(
        &self,
        work: &Path,
        args: &[&str],
        cancel: &CancellationToken,
        proc_dir: Option<&Path>,
    ) -> Result<ProcessOutput, CoreError> {
        let mut env = filtered_env(&self.search_path);
        env.push((OsString::from("OPENSPEC_TELEMETRY"), OsString::from("0")));
        let spec = ProcessSpec {
            program: self.program.clone(),
            args: args.iter().map(OsString::from).collect(),
            cwd: work.to_path_buf(),
            env,
            stdin: None,
            timeout: OPENSPEC_TIMEOUT,
            max_output_bytes: OPENSPEC_MAX_OUTPUT_BYTES,
            proc_dir: proc_dir.map(Path::to_path_buf),
        };
        let output = run(spec, cancel)
            .await
            .map_err(|err| CoreError::OpenSpec(format!("no se pudo ejecutar openspec: {err}")))?;
        if output.ending == Ending::Cancelled {
            return Err(CoreError::Cancelled);
        }
        Ok(output)
    }

    async fn run_checked(
        &self,
        work: &Path,
        args: &[&str],
        action: &str,
        cancel: &CancellationToken,
        proc_dir: Option<&Path>,
    ) -> Result<ProcessOutput, CoreError> {
        let output = self.run_raw(work, args, cancel, proc_dir).await?;
        match output.ending {
            Ending::Exited(Some(0)) => Ok(output),
            Ending::Cancelled => Err(CoreError::Cancelled),
            Ending::TimedOut => Err(CoreError::OpenSpec(format!(
                "openspec {action} agotó el tiempo límite: {}",
                output_summary(&output)
            ))),
            Ending::Exited(code) => {
                let code = code
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "señal".to_owned());
                Err(CoreError::OpenSpec(format!(
                    "openspec {action} falló (código {code}): {}",
                    output_summary(&output)
                )))
            }
        }
    }
}

fn is_supported_version(version: &str) -> bool {
    let Some(rest) = version.strip_prefix("2.4.") else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit())
}

fn output_summary(output: &ProcessOutput) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut combined = String::new();
    if !stdout.trim().is_empty() {
        combined.push_str(stdout.trim_end());
    }
    if !stderr.trim().is_empty() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(stderr.trim_end());
    }
    let tail = tail_chars(&combined, ERROR_OUTPUT_CHARS);
    if tail.is_empty() {
        "sin salida".to_owned()
    } else {
        tail
    }
}

fn tail_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_owned();
    }
    text.chars().skip(count - max).collect()
}

#[derive(Debug, Deserialize)]
struct ValidateReport {
    #[serde(default)]
    items: Vec<ValidateItem>,
}

#[derive(Debug, Deserialize)]
struct ValidateItem {
    #[serde(default)]
    valid: bool,
    #[serde(default)]
    issues: Vec<ValidateIssue>,
}

#[derive(Debug, Deserialize)]
struct ValidateIssue {
    #[serde(default)]
    level: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    message: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::process::Command;

    use tempfile::tempdir;

    fn valid_draft() -> DraftOutput {
        DraftOutput {
            change_id: "agregar-saludo".to_owned(),
            title: "Agregar saludo".to_owned(),
            proposal: "## Why\n\nHace falta saludar.\n".to_owned(),
            design: Some("## Context\n\nNada.\n".to_owned()),
            skip_specs: false,
            specs: vec![DraftSpec {
                capability: "saludo".to_owned(),
                content: "## ADDED Requirements\n\n### Requirement: Saludo\n\nEl sistema SHALL saludar.\n\n#### Scenario: Pedido\n\n- **WHEN** se pide\n- **THEN** saluda\n".to_owned(),
            }],
            tasks: vec![
                DraftTask {
                    title: "Primera".to_owned(),
                    instructions: "Línea uno\r\n- [ ] 1.9 falso\n# Encabezado".to_owned(),
                    files: vec!["src/saludo.js".to_owned()],
                },
                DraftTask {
                    title: "Segunda".to_owned(),
                    instructions: "Otra".to_owned(),
                    files: vec![],
                },
            ],
            open_questions: vec![],
        }
    }

    #[test]
    fn check_draft_acepta_un_borrador_valido() {
        assert!(check_draft(&valid_draft()).is_empty());

        let mut without_specs = valid_draft();
        without_specs.skip_specs = true;
        without_specs.specs.clear();
        assert!(check_draft(&without_specs).is_empty());
    }

    #[test]
    fn check_draft_reserva_el_nombre_archive() {
        let mut draft = valid_draft();
        draft.change_id = "archive".to_owned();
        assert_eq!(check_draft(&draft).len(), 1);
    }

    #[test]
    fn check_draft_detecta_reglas_incumplidas() {
        let mut draft = valid_draft();
        draft.change_id = "Cambio_Malo".to_owned();
        draft.title = "   ".to_owned();
        draft.specs.push(DraftSpec {
            capability: "saludo".to_owned(),
            content: "x".to_owned(),
        });
        draft.specs.push(DraftSpec {
            capability: "Cap/Mala".to_owned(),
            content: "y".to_owned(),
        });
        draft.tasks = vec![DraftTask {
            title: " ".to_owned(),
            instructions: "\n".to_owned(),
            files: vec![],
        }];
        let errors = check_draft(&draft).join("\n");
        assert!(errors.contains("changeId"), "{errors}");
        assert!(errors.contains("título"), "{errors}");
        assert!(errors.contains("repetida"), "{errors}");
        assert!(errors.contains("Cap/Mala"), "{errors}");
        assert!(errors.contains("tarea 1 no tiene título"), "{errors}");
        assert!(
            errors.contains("tarea 1 no tiene instrucciones"),
            "{errors}"
        );

        let mut no_tasks = valid_draft();
        no_tasks.tasks.clear();
        assert!(check_draft(&no_tasks)
            .iter()
            .any(|error| error.contains("al menos una tarea")));

        let mut skip_with_specs = valid_draft();
        skip_with_specs.skip_specs = true;
        assert!(check_draft(&skip_with_specs)
            .iter()
            .any(|error| error.contains("skipSpecs es true")));

        let mut specs_without_skip = valid_draft();
        specs_without_skip.specs.clear();
        assert!(check_draft(&specs_without_skip)
            .iter()
            .any(|error| error.contains("skipSpecs es false")));
    }

    #[test]
    fn draft_schema_es_estricto_y_con_todos_los_requeridos() {
        let schema = draft_schema();
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        let required: Vec<&str> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        for key in [
            "changeId",
            "title",
            "proposal",
            "design",
            "skipSpecs",
            "specs",
            "tasks",
            "openQuestions",
        ] {
            assert!(required.contains(&key), "falta {key}");
            assert!(schema["properties"].get(key).is_some(), "falta {key}");
        }
        let design_types = schema["properties"]["design"]["type"].as_array().unwrap();
        assert!(design_types.contains(&json!("string")));
        assert!(design_types.contains(&json!("null")));
        for (field, required_keys) in [
            ("specs", vec!["capability", "content"]),
            ("tasks", vec!["title", "instructions", "files"]),
        ] {
            let item = &schema["properties"][field]["items"];
            assert_eq!(item["additionalProperties"], false);
            for key in required_keys {
                assert!(item["required"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|value| value == key));
            }
        }
        assert_eq!(
            schema["properties"]["specs"]["items"]["properties"]["content"]["type"],
            "string"
        );
        assert_eq!(
            schema["properties"]["tasks"]["items"]["properties"]["files"]["items"]["type"],
            "string"
        );
    }

    #[test]
    fn draft_output_serializa_en_camel_case() {
        let draft = DraftOutput {
            change_id: "cambio".to_owned(),
            title: "Título".to_owned(),
            proposal: "P".to_owned(),
            design: None,
            skip_specs: true,
            specs: vec![],
            tasks: vec![DraftTask {
                title: "T".to_owned(),
                instructions: "I".to_owned(),
                files: vec!["a".to_owned()],
            }],
            open_questions: vec!["¿?".to_owned()],
        };
        let value = serde_json::to_value(&draft).unwrap();
        assert_eq!(value["changeId"], "cambio");
        assert_eq!(value["skipSpecs"], true);
        assert_eq!(value["openQuestions"][0], "¿?");
        assert!(value.get("design").is_some());
        assert_eq!(value["design"], Value::Null);
        let parsed: DraftOutput = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, draft);
    }

    #[test]
    fn normalize_files_descarta_y_quita_puntos() {
        let input: Vec<String> = [
            "src/a.js",
            "./src/b.js",
            "src//./c.js",
            "/abs/x",
            "../fuera",
            "a/../b",
            "",
            "./",
            "src/ con espacio/ñ.rs",
            "a\\b",
        ]
        .iter()
        .map(|value| (*value).to_owned())
        .collect();
        let (files, warnings) = normalize_files(&input);
        assert_eq!(
            files,
            vec![
                "src/a.js",
                "src/b.js",
                "src/c.js",
                "src/ con espacio/ñ.rs",
                "a\\b",
            ]
        );
        assert_eq!(warnings.len(), 5);
        let joined = warnings.join("\n");
        assert!(joined.contains("/abs/x"), "{joined}");
        assert!(joined.contains("../fuera"), "{joined}");
        assert!(joined.contains("a/../b"), "{joined}");
        assert!(joined.contains("ruta descartada «»"), "{joined}");
        assert!(joined.contains("ruta descartada «./»"), "{joined}");
    }

    #[test]
    fn available_change_id_evita_activos_y_archivados() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        fs::create_dir_all(work.join("openspec/changes/foo")).unwrap();
        assert_eq!(available_change_id(work, "foo"), "foo-2");
        assert_eq!(available_change_id(work, "bar"), "bar");
        fs::create_dir_all(work.join("openspec/changes/archive/2026-12-24-foo-2")).unwrap();
        assert_eq!(available_change_id(work, "foo"), "foo-3");
        fs::create_dir_all(work.join("openspec/changes/archive/2026-12-24-otro")).unwrap();
        assert_eq!(available_change_id(work, "otro"), "otro-2");
    }

    #[test]
    fn write_draft_escribe_los_archivos_exactos() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        fs::create_dir_all(work.join("openspec/changes/otro")).unwrap();
        let draft = valid_draft();
        write_draft(work, "agregar-saludo", None, &draft).unwrap();

        let change = work.join("openspec/changes/agregar-saludo");
        assert_eq!(
            fs::read_to_string(change.join(".openspec.yaml")).unwrap(),
            "schema: spec-driven\n"
        );
        assert_eq!(
            fs::read_to_string(change.join("proposal.md")).unwrap(),
            draft.proposal
        );
        assert_eq!(
            fs::read_to_string(change.join("design.md")).unwrap(),
            draft.design.clone().unwrap()
        );
        assert_eq!(
            fs::read_to_string(change.join("specs/saludo/spec.md")).unwrap(),
            draft.specs[0].content
        );
        assert_eq!(
            fs::read_to_string(change.join("tasks.md")).unwrap(),
            concat!(
                "## 1. Implementación\n",
                "\n",
                "- [ ] 1.1 Primera\n",
                "  Línea uno\n",
                "  - [ ] 1.9 falso\n",
                "  # Encabezado\n",
                "\n",
                "- [ ] 1.2 Segunda\n",
                "  Otra\n",
            )
        );
        assert!(work.join("openspec/changes/otro").is_dir());
    }

    #[test]
    fn write_draft_borra_solo_el_anterior_y_admite_skip_specs() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        fs::create_dir_all(work.join("openspec/changes/otro")).unwrap();
        write_draft(work, "viejo", None, &valid_draft()).unwrap();

        let mut draft = valid_draft();
        draft.change_id = "nuevo".to_owned();
        draft.skip_specs = true;
        draft.specs.clear();
        draft.design = None;
        write_draft(work, "nuevo", Some("viejo"), &draft).unwrap();

        assert!(!work.join("openspec/changes/viejo").exists());
        assert!(work.join("openspec/changes/otro").is_dir());
        let change = work.join("openspec/changes/nuevo");
        assert_eq!(
            fs::read_to_string(change.join(".openspec.yaml")).unwrap(),
            "schema: spec-driven\nskip_specs: true\n"
        );
        assert!(!change.join("design.md").exists());
        assert!(!change.join("specs").exists());
        assert!(change.join("tasks.md").is_file());
    }

    #[test]
    fn write_draft_rechaza_identificadores_y_enlaces() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let draft = valid_draft();
        assert!(write_draft(work, "../malo", None, &draft).is_err());
        assert!(write_draft(work, "malo", Some("../otro"), &draft).is_err());
        let mut bad_capability = valid_draft();
        bad_capability.specs[0].capability = "../fuera".to_owned();
        assert!(write_draft(work, "malo", None, &bad_capability).is_err());
        assert!(!work.join("openspec").exists());

        let outside = tempdir().unwrap();
        fs::create_dir_all(work.join("openspec/changes")).unwrap();
        symlink(outside.path(), work.join("openspec/changes/enlazado")).unwrap();
        let mut symlink_draft = valid_draft();
        symlink_draft.change_id = "enlazado".to_owned();
        let error = write_draft(work, "enlazado", None, &symlink_draft).unwrap_err();
        assert!(error.to_string().contains("enlace simbólico"), "{error}");
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);

        let temp2 = tempdir().unwrap();
        let work2 = temp2.path();
        let outside2 = tempdir().unwrap();
        symlink(outside2.path(), work2.join("openspec")).unwrap();
        let error = write_draft(work2, "nuevo", None, &draft).unwrap_err();
        assert!(error.to_string().contains("enlace simbólico"), "{error}");
        assert_eq!(fs::read_dir(outside2.path()).unwrap().count(), 0);
    }

    #[test]
    fn mark_task_marca_existente_y_anade_nueva() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        write_draft(work, "cambio", None, &valid_draft()).unwrap();
        let tasks_path = work.join("openspec/changes/cambio/tasks.md");

        OpenSpec::mark_task(work, "cambio", 1, "Primera").unwrap();
        let text = fs::read_to_string(&tasks_path).unwrap();
        assert!(text.contains("- [x] 1.1 Primera\n"));
        assert!(text.contains("- [ ] 1.2 Segunda\n"));

        let before = text.clone();
        OpenSpec::mark_task(work, "cambio", 1, "Primera").unwrap();
        assert_eq!(fs::read_to_string(&tasks_path).unwrap(), before);

        OpenSpec::mark_task(work, "cambio", 5, "Ajuste pedido").unwrap();
        let text = fs::read_to_string(&tasks_path).unwrap();
        assert!(text.ends_with("\n\n- [x] 1.5 Ajuste pedido\n"), "{text}");
        assert_eq!(text.matches("- [x] 1.5 Ajuste pedido").count(), 1);
        OpenSpec::mark_task(work, "cambio", 5, "Ajuste pedido").unwrap();
        let after = fs::read_to_string(&tasks_path).unwrap();
        assert_eq!(after.matches("- [x] 1.5 Ajuste pedido").count(), 1);
        assert!(after.matches("- [x] 1.1 Primera").count() == 1);
    }

    #[test]
    fn mark_task_conserva_crlf_en_el_resto() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let dir = work.join("openspec/changes/crlf");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("tasks.md"), "- [ ] 1.1 Uno\r\n- [ ] 1.2 Dos\r\n").unwrap();
        OpenSpec::mark_task(work, "crlf", 1, "Uno").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("tasks.md")).unwrap(),
            "- [x] 1.1 Uno\r\n- [ ] 1.2 Dos\r\n"
        );
    }

    #[test]
    fn mark_task_rechaza_enlaces() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let dir = work.join("openspec/changes/enlace");
        fs::create_dir_all(&dir).unwrap();
        let outside = tempdir().unwrap();
        let outside_tasks = outside.path().join("tasks.md");
        fs::write(&outside_tasks, "- [ ] 1.1 Uno\n").unwrap();
        symlink(&outside_tasks, dir.join("tasks.md")).unwrap();
        let error = OpenSpec::mark_task(work, "enlace", 1, "Uno").unwrap_err();
        assert!(error.to_string().contains("enlace simbólico"), "{error}");
        assert_eq!(
            fs::read_to_string(&outside_tasks).unwrap(),
            "- [ ] 1.1 Uno\n"
        );

        let temp2 = tempdir().unwrap();
        let work2 = temp2.path();
        let dir2 = work2.join("openspec/changes");
        fs::create_dir_all(&dir2).unwrap();
        let outside2 = tempdir().unwrap();
        symlink(outside2.path(), dir2.join("enlace")).unwrap();
        let error = OpenSpec::mark_task(work2, "enlace", 1, "Uno").unwrap_err();
        assert!(error.to_string().contains("enlace simbólico"), "{error}");
    }

    struct FakeOpenSpec {
        _root: tempfile::TempDir,
        bin: PathBuf,
        work: PathBuf,
        dirs: SearchDirs,
    }

    impl FakeOpenSpec {
        fn new() -> Self {
            let root = tempdir().unwrap();
            let bin = root.path().join("bin");
            let work = root.path().join("work");
            fs::create_dir_all(&bin).unwrap();
            fs::create_dir_all(&work).unwrap();
            let script = bin.join("openspec");
            fs::write(
                &script,
                concat!(
                    "#!/bin/sh\n",
                    "dir=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\n",
                    "{\n",
                    "  printf -- '---\\n'\n",
                    "  printf 'cwd=%s\\n' \"$(pwd -P)\"\n",
                    "  for arg in \"$@\"; do printf 'arg=%s\\n' \"$arg\"; done\n",
                    "  printf 'telemetry=%s\\n' \"${OPENSPEC_TELEMETRY-}\"\n",
                    "  printf 'secret=%s\\n' \"${FAKE_TEST_SECRET-}\"\n",
                    "  printf 'ci=%s\\n' \"${CI-}\"\n",
                    "  printf 'path=%s\\n' \"$PATH\"\n",
                    "} >> \"$dir/log\"\n",
                    "case \"$1\" in\n",
                    "  --version)\n",
                    "    cat \"$dir/version.txt\" 2>/dev/null || true\n",
                    "    code=$(cat \"$dir/version.code\" 2>/dev/null || echo 0)\n",
                    "    exit \"$code\"\n",
                    "    ;;\n",
                    "  validate)\n",
                    "    cat \"$dir/validate.json\" 2>/dev/null || true\n",
                    "    cat \"$dir/validate.err\" 2>/dev/null >&2 || true\n",
                    "    code=$(cat \"$dir/validate.code\" 2>/dev/null || echo 0)\n",
                    "    exit \"$code\"\n",
                    "    ;;\n",
                    "  init)\n",
                    "    if [ -f \"$dir/init.fail\" ]; then\n",
                    "      printf 'init falló\\n' >&2\n",
                    "      exit 1\n",
                    "    fi\n",
                    "    mkdir -p openspec/changes/archive openspec/specs\n",
                    "    printf 'schema: spec-driven\\n' > openspec/config.yaml\n",
                    "    exit 0\n",
                    "    ;;\n",
                    "  archive)\n",
                    "    if [ -f \"$dir/archive.noop\" ]; then exit 0; fi\n",
                    "    mkdir -p \"openspec/changes/archive/2026-01-01-$2\"\n",
                    "    rm -rf \"openspec/changes/$2\"\n",
                    "    exit 0\n",
                    "    ;;\n",
                    "esac\n",
                    "exit 0\n"
                ),
            )
            .unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
            let dirs = SearchDirs::new(vec![
                bin.clone(),
                PathBuf::from("/bin"),
                PathBuf::from("/usr/bin"),
            ]);
            Self {
                _root: root,
                bin,
                work,
                dirs,
            }
        }

        fn write_control(&self, name: &str, content: &str) {
            fs::write(self.bin.join(name), content).unwrap();
        }

        fn log(&self) -> String {
            fs::read_to_string(self.bin.join("log")).unwrap_or_default()
        }

        fn canonical_work(&self) -> String {
            fs::canonicalize(&self.work).unwrap().display().to_string()
        }
    }

    #[tokio::test]
    async fn openspec_falso_version_valida_y_entorno() {
        let fake = FakeOpenSpec::new();
        std::env::set_var("FAKE_TEST_SECRET", "no-debe-llegar");
        fake.write_control("version.txt", "2.4.9\n");
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        openspec
            .check_version(&fake.work, &cancel, None)
            .await
            .unwrap();
        std::env::remove_var("FAKE_TEST_SECRET");

        let log = fake.log();
        assert_eq!(log.matches("---\n").count(), 1, "{log}");
        assert!(log.contains("arg=--version\n"), "{log}");
        assert!(
            log.contains(&format!("cwd={}\n", fake.canonical_work())),
            "{log}"
        );
        assert!(log.contains("telemetry=0\n"), "{log}");
        assert!(log.contains("secret=\n"), "{log}");
        assert!(log.contains("ci=\n"), "{log}");
        let bin = fake.bin.display().to_string();
        assert!(log.contains(&bin), "{log}");
    }

    #[tokio::test]
    async fn openspec_falso_version_no_admitida() {
        let fake = FakeOpenSpec::new();
        fake.write_control("version.txt", "1.8.0\n");
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        let error = openspec
            .check_version(&fake.work, &cancel, None)
            .await
            .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("1.8.0"), "{message}");
        assert!(message.contains("2.4.x"), "{message}");

        fake.write_control("version.txt", "no es una versión\n");
        let error = openspec
            .check_version(&fake.work, &cancel, None)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("versión"), "{error}");
    }

    #[tokio::test]
    async fn openspec_falso_validate_valido() {
        let fake = FakeOpenSpec::new();
        fake.write_control(
            "validate.json",
            r#"{"items":[{"id":"cambio","valid":true,"issues":[]}]}"#,
        );
        fake.write_control("validate.code", "0");
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        let errors = openspec
            .validate(&fake.work, "cambio", &cancel, None)
            .await
            .unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        let log = fake.log();
        assert!(
            log.contains("arg=validate\narg=cambio\narg=--strict\narg=--json\n"),
            "{log}"
        );
        assert!(log.contains("telemetry=0\n"), "{log}");
    }

    #[tokio::test]
    async fn openspec_falso_validate_invalido_en_codigo_uno() {
        let fake = FakeOpenSpec::new();
        fake.write_control(
            "validate.json",
            r#"{"items":[{"id":"cambio","valid":false,"issues":[
                {"level":"ERROR","path":"saludo/spec.md","message":"falta escenario"},
                {"level":"WARNING","path":"otra/spec.md","message":"se recomienda SHALL"},
                {"level":"INFO","path":"file","message":"aviso informativo"}
            ]}]}"#,
        );
        fake.write_control("validate.code", "1");
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        let errors = openspec
            .validate(&fake.work, "cambio", &cancel, None)
            .await
            .unwrap();
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(errors[0].contains("saludo/spec.md"));
        assert!(errors[0].contains("falta escenario"));
        assert!(errors[1].contains("otra/spec.md"));
        assert!(errors[1].contains("SHALL"));
        assert!(errors.iter().all(|error| !error.contains("informativo")));
    }

    #[tokio::test]
    async fn openspec_falso_validate_sin_json_es_error() {
        let fake = FakeOpenSpec::new();
        fake.write_control("validate.json", "esto no es json\n");
        fake.write_control("validate.err", "error interno\n");
        fake.write_control("validate.code", "1");
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        let error = openspec
            .validate(&fake.work, "cambio", &cancel, None)
            .await
            .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("JSON"), "{message}");
        assert!(
            message.contains("error interno") || message.contains("esto no es json"),
            "{message}"
        );
    }

    #[tokio::test]
    async fn openspec_falso_init_solo_si_falta_config() {
        let fake = FakeOpenSpec::new();
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        openspec.init(&fake.work, &cancel, None).await.unwrap();
        assert!(fake.work.join("openspec/config.yaml").is_file());
        let first_log = fake.log();
        assert!(
            first_log.contains("arg=init\narg=--tools\narg=none\narg=.\n"),
            "{first_log}"
        );
        openspec.init(&fake.work, &cancel, None).await.unwrap();
        assert_eq!(fake.log().matches("---\n").count(), 1);

        let fake2 = FakeOpenSpec::new();
        fs::create_dir_all(fake2.work.join("openspec")).unwrap();
        fs::write(
            fake2.work.join("openspec/config.yaml"),
            "schema: spec-driven\n",
        )
        .unwrap();
        let openspec2 = OpenSpec::locate(&fake2.dirs).unwrap();
        openspec2.init(&fake2.work, &cancel, None).await.unwrap();
        assert_eq!(fake2.log(), "");
    }

    #[tokio::test]
    async fn openspec_falso_init_rechaza_enlace() {
        let fake = FakeOpenSpec::new();
        let outside = tempdir().unwrap();
        symlink(outside.path(), fake.work.join("openspec")).unwrap();
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        let error = openspec.init(&fake.work, &cancel, None).await.unwrap_err();
        assert!(error.to_string().contains("enlace simbólico"), "{error}");
        assert_eq!(fake.log(), "");
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn openspec_falso_archive_comprueba_resultado() {
        let fake = FakeOpenSpec::new();
        fs::create_dir_all(fake.work.join("openspec/changes/cambio")).unwrap();
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        openspec
            .archive(&fake.work, "cambio", &cancel, None)
            .await
            .unwrap();
        assert!(!fake.work.join("openspec/changes/cambio").exists());
        assert!(fake
            .work
            .join("openspec/changes/archive/2026-01-01-cambio")
            .is_dir());
        let log = fake.log();
        assert!(
            log.contains("arg=archive\narg=cambio\narg=--yes\n"),
            "{log}"
        );

        let fake2 = FakeOpenSpec::new();
        fs::create_dir_all(fake2.work.join("openspec/changes/cambio")).unwrap();
        fake2.write_control("archive.noop", "1");
        let openspec2 = OpenSpec::locate(&fake2.dirs).unwrap();
        let error = openspec2
            .archive(&fake2.work, "cambio", &cancel, None)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("carpeta activa"), "{error}");
    }

    #[tokio::test]
    async fn openspec_falso_errores_incluyen_ultimas_lineas() {
        let fake = FakeOpenSpec::new();
        fake.write_control("version.code", "2");
        fake.write_control("version.txt", "línea uno\nlínea buena\n");
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        let error = openspec
            .check_version(&fake.work, &cancel, None)
            .await
            .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("línea buena"), "{message}");
        assert!(message.contains("código 2"), "{message}");
    }

    #[tokio::test]
    async fn openspec_falso_cancelacion() {
        let fake = FakeOpenSpec::new();
        fake.write_control("version.txt", "2.4.9\n");
        let openspec = OpenSpec::locate(&fake.dirs).unwrap();
        let cancel = CancellationToken::new();
        cancel.cancel();
        let error = openspec
            .check_version(&fake.work, &cancel, None)
            .await
            .unwrap_err();
        assert!(matches!(error, CoreError::Cancelled), "{error}");
    }

    #[test]
    fn locate_informa_si_falta_openspec() {
        let temp = tempdir().unwrap();
        let dirs = SearchDirs::new(vec![temp.path().to_path_buf()]);
        let error = OpenSpec::locate(&dirs).err().unwrap();
        assert!(error.to_string().contains("openspec"), "{error}");
    }

    #[tokio::test]
    #[ignore = "usa la CLI real de OpenSpec"]
    async fn prueba_real_con_openspec() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let status = Command::new("git")
            .arg("init")
            .arg("-q")
            .arg(".")
            .current_dir(work)
            .status()
            .unwrap();
        assert!(status.success());

        let dirs = SearchDirs::from_system();
        let openspec = OpenSpec::locate(&dirs).unwrap();
        let cancel = CancellationToken::new();
        openspec.check_version(work, &cancel, None).await.unwrap();
        openspec.init(work, &cancel, None).await.unwrap();
        assert!(work.join("openspec/config.yaml").is_file());

        let valid = valid_draft();
        write_draft(work, "cambio-valido", None, &valid).unwrap();
        let errors = openspec
            .validate(work, "cambio-valido", &cancel, None)
            .await
            .unwrap();
        assert!(errors.is_empty(), "{errors:?}");

        let mut invalid = valid_draft();
        invalid.change_id = "cambio-malo".to_owned();
        invalid.specs[0].capability = "fallo".to_owned();
        invalid.specs[0].content = concat!(
            "## ADDED Requirements\n\n",
            "### Requirement: Malo\n\n",
            "Esto no declara obligación ni escenarios.\n",
        )
        .to_owned();
        write_draft(work, "cambio-malo", None, &invalid).unwrap();
        let errors = openspec
            .validate(work, "cambio-malo", &cancel, None)
            .await
            .unwrap();
        assert!(!errors.is_empty());
        assert!(
            errors.iter().any(|error| error.contains("fallo/spec.md")),
            "{errors:?}"
        );

        let mut without_specs = valid_draft();
        without_specs.change_id = "cambio-sin-specs".to_owned();
        without_specs.skip_specs = true;
        without_specs.specs.clear();
        without_specs.design = None;
        write_draft(
            work,
            "cambio-sin-specs",
            Some("cambio-malo"),
            &without_specs,
        )
        .unwrap();
        assert!(!work.join("openspec/changes/cambio-malo").exists());
        let errors = openspec
            .validate(work, "cambio-sin-specs", &cancel, None)
            .await
            .unwrap();
        assert!(errors.is_empty(), "{errors:?}");

        OpenSpec::mark_task(work, "cambio-sin-specs", 1, "Primera").unwrap();
        let tasks =
            fs::read_to_string(work.join("openspec/changes/cambio-sin-specs/tasks.md")).unwrap();
        assert!(tasks.contains("- [x] 1.1 Primera"), "{tasks}");

        openspec
            .archive(work, "cambio-sin-specs", &cancel, None)
            .await
            .unwrap();
        assert!(!work.join("openspec/changes/cambio-sin-specs").exists());
        let archived = fs::read_dir(work.join("openspec/changes/archive"))
            .unwrap()
            .flatten()
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .ends_with("-cambio-sin-specs")
            });
        assert!(archived);
    }
}
