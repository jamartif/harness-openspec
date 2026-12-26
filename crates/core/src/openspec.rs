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

use crate::model::{Check, CoreError, Diagnosis, KnowledgeFragment, Overview, RunKind, SourceUse};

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
    #[serde(default, deserialize_with = "crate::model::deserialize_overview")]
    pub overview: Option<Overview>,
    pub design: Option<String>,
    pub skip_specs: bool,
    pub specs: Vec<DraftSpec>,
    pub tasks: Vec<DraftTask>,
    pub open_questions: Vec<String>,
    #[serde(default)]
    pub unverified: Vec<String>,
    #[serde(default)]
    pub diagnosis: Option<Diagnosis>,
    #[serde(default)]
    pub reproduction: Option<DraftReproduction>,
    #[serde(default)]
    pub no_reproduction_reason: Option<String>,
    #[serde(default)]
    pub sources: Option<Vec<SourceUse>>,
    #[serde(default)]
    pub conflicts: Option<Vec<String>>,
    #[serde(default)]
    pub commands: Option<DraftCommands>,
}

/// Comandos de preparación y comprobación propuestos para un proyecto nuevo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftCommands {
    pub setup: Vec<String>,
    pub checks: Vec<Check>,
}

/// Test y comprobaciones con los que un bug se reproduce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftReproduction {
    pub checks: Vec<String>,
    pub instructions: String,
    pub files: Vec<String>,
}

/// Momento del borrador de un bug.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftStage {
    Fresh,
    Reproduced,
    CodeDone,
}

/// Reglas que dependen de la ejecución y del momento del borrador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRules {
    pub kind: RunKind,
    pub passing_checks: Vec<String>,
    pub stage: DraftStage,
    /// La ejecución ya tiene código implementado.
    pub has_code: bool,
    pub fragments: Option<Vec<KnowledgeFragment>>,
}

impl Default for DraftRules {
    fn default() -> Self {
        Self {
            kind: RunKind::Change,
            passing_checks: Vec::new(),
            stage: DraftStage::Fresh,
            has_code: false,
            fragments: None,
        }
    }
}

/// Título fijo de la tarea que reproduce un bug.
pub const REPRODUCTION_TASK_TITLE: &str = "Reproducir el bug con un test";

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
pub fn draft_schema(kind: RunKind, with_documents: bool) -> Value {
    let mut schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "additionalProperties": false,
        "required": [
            "changeId",
            "title",
            "proposal",
            "overview",
            "design",
            "skipSpecs",
            "specs",
            "tasks",
            "openQuestions",
            "unverified"
        ],
        "properties": {
            "changeId": { "type": "string" },
            "title": { "type": "string" },
            "proposal": { "type": "string" },
            "overview": {
                "type": "object",
                "additionalProperties": false,
                "required": ["why", "what"],
                "properties": {
                    "why": { "type": "string" },
                    "what": { "type": "string" }
                }
            },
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
            },
            "unverified": {
                "type": "array",
                "items": { "type": "string" }
            }
        }
    });
    if with_documents {
        schema["required"]
            .as_array_mut()
            .expect("required del esquema")
            .extend(
                ["sources", "conflicts"]
                    .into_iter()
                    .map(|value| Value::String(value.to_owned())),
            );
        schema["properties"]["sources"] = json!({
            "type": "array",
            "items": {
                "type": "object",
                "additionalProperties": false,
                "required": ["id", "use"],
                "properties": {
                    "id": { "type": "string" },
                    "use": { "type": "string" }
                }
            }
        });
        schema["properties"]["conflicts"] = json!({
            "type": "array",
            "items": { "type": "string" }
        });
    }
    if kind == RunKind::Project {
        schema["required"]
            .as_array_mut()
            .expect("required del esquema")
            .push(Value::String("commands".to_owned()));
        schema["properties"]["commands"] = json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["setup", "checks"],
            "properties": {
                "setup": {
                    "type": "array",
                    "items": { "type": "string" }
                },
                "checks": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["name", "command", "fix"],
                        "properties": {
                            "name": { "type": "string" },
                            "command": { "type": "string" },
                            "fix": { "type": ["string", "null"] }
                        }
                    }
                }
            }
        });
    }
    if kind == RunKind::Bug {
        schema["required"]
            .as_array_mut()
            .expect("required del esquema")
            .extend(
                ["diagnosis", "reproduction", "noReproductionReason"]
                    .into_iter()
                    .map(|value| Value::String(value.to_owned())),
            );
        schema["properties"]["diagnosis"] = json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["expected", "observed", "cause"],
            "properties": {
                "expected": { "type": "string" },
                "observed": { "type": "string" },
                "cause": { "type": "string" }
            }
        });
        schema["properties"]["reproduction"] = json!({
            "type": ["object", "null"],
            "additionalProperties": false,
            "required": ["checks", "instructions", "files"],
            "properties": {
                "checks": {
                    "type": "array",
                    "items": { "type": "string" }
                },
                "instructions": { "type": "string" },
                "files": {
                    "type": "array",
                    "items": { "type": "string" }
                }
            }
        });
        schema["properties"]["noReproductionReason"] = json!({
            "type": ["string", "null"]
        });
    }
    schema
}

/// Reglas del borrador: identificadores, tareas, textos, capacidades y bug.
pub fn check_draft(draft: &DraftOutput, rules: &DraftRules) -> Vec<String> {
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

    let spec_only = rules.kind == RunKind::Change
        && !draft.skip_specs
        && !draft.specs.is_empty()
        && !rules.has_code;
    if draft.tasks.is_empty() && !spec_only {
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

    if let Some(fragments) = &rules.fragments {
        check_draft_sources(draft, fragments, &mut errors);
    }

    if rules.kind == RunKind::Bug {
        check_bug_draft(draft, rules, &mut errors);
    }
    if rules.kind == RunKind::Project {
        check_project_draft(draft, &mut errors);
    } else if draft.commands.is_some() {
        errors.push("commands solo se admite en una petición de proyecto nuevo".to_owned());
    }

    errors
}

fn check_project_draft(draft: &DraftOutput, errors: &mut Vec<String>) {
    if draft.skip_specs {
        errors.push("skipSpecs debe ser false en un proyecto nuevo".to_owned());
    }
    let Some(commands) = &draft.commands else {
        errors.push(
            "falta commands: un proyecto nuevo necesita los comandos de preparación y comprobación"
                .to_owned(),
        );
        return;
    };
    if commands.setup.len() > 5 {
        errors.push("commands.setup admite como mucho 5 comandos".to_owned());
    }
    for (index, command) in commands.setup.iter().enumerate() {
        let number = index + 1;
        if command.trim().is_empty() {
            errors.push(format!("el comando de preparación {number} está vacío"));
        } else if command.contains(['\r', '\n']) {
            errors.push(format!(
                "el comando de preparación {number} debe ocupar una sola línea"
            ));
        }
    }
    if commands.checks.is_empty() {
        errors.push("commands.checks debe incluir al menos una comprobación".to_owned());
    } else if commands.checks.len() > 8 {
        errors.push("commands.checks admite como mucho 8 comprobaciones".to_owned());
    }
    let mut seen = HashSet::new();
    for (index, check) in commands.checks.iter().enumerate() {
        let number = index + 1;
        let name = check.name.trim();
        let label = if name.is_empty() {
            format!("la comprobación {number}")
        } else {
            format!("la comprobación «{name}»")
        };
        if name.is_empty() {
            errors.push(format!("la comprobación {number} no tiene nombre"));
        } else if !seen.insert(name) {
            errors.push(format!("la comprobación «{name}» está repetida"));
        }
        if check.command.trim().is_empty() {
            errors.push(format!("{label} no tiene orden"));
        } else if check.command.contains(['\r', '\n']) {
            errors.push(format!("{label} debe ejecutar una orden de una sola línea"));
        }
        if let Some(fix) = &check.fix {
            if !fix.trim().is_empty() && fix.contains(['\r', '\n']) {
                errors.push(format!("el arreglo de {label} debe ocupar una sola línea"));
            }
        }
    }
}

fn check_draft_sources(
    draft: &DraftOutput,
    fragments: &[KnowledgeFragment],
    errors: &mut Vec<String>,
) {
    match &draft.sources {
        None => errors.push(
            "falta sources: indica en qué fragmentos se apoya la propuesta y para qué".to_owned(),
        ),
        Some(sources) => {
            let mut seen = HashSet::new();
            for source in sources {
                if !fragments.iter().any(|fragment| fragment.id == source.id) {
                    let ids: Vec<&str> = fragments.iter().map(|item| item.id.as_str()).collect();
                    errors.push(if ids.is_empty() {
                        "no se entregó ningún fragmento: sources debe ir vacío".to_owned()
                    } else {
                        format!(
                            "la fuente «{}» no corresponde a ningún fragmento entregado; en id usa uno de estos: {}",
                            source.id,
                            ids.join(", ")
                        )
                    });
                }
                if !seen.insert(source.id.as_str()) {
                    errors.push(format!("la fuente «{}» está repetida", source.id));
                }
                if source.purpose.trim().is_empty() {
                    errors.push(format!(
                        "la fuente «{}» no indica para qué se usa (use en blanco)",
                        source.id
                    ));
                }
            }
        }
    }
    if draft.conflicts.is_none() {
        errors.push(
            "falta conflicts: indica las contradicciones encontradas o una lista vacía".to_owned(),
        );
    }
}

fn check_bug_draft(draft: &DraftOutput, rules: &DraftRules, errors: &mut Vec<String>) {
    match &draft.diagnosis {
        None => errors.push(
            "falta el diagnóstico del bug: expected, observed y cause son obligatorios".to_owned(),
        ),
        Some(diagnosis) => {
            for (name, value) in [
                ("expected", diagnosis.expected.as_str()),
                ("observed", diagnosis.observed.as_str()),
                ("cause", diagnosis.cause.as_str()),
            ] {
                if value.trim().is_empty() {
                    errors.push(format!("el diagnóstico no tiene {name}"));
                }
            }
        }
    }

    let has_reproduction = draft.reproduction.is_some();
    let has_reason = draft
        .no_reproduction_reason
        .as_deref()
        .is_some_and(|reason| !reason.trim().is_empty());
    match rules.stage {
        DraftStage::Fresh => {
            if has_reproduction && has_reason {
                errors.push(
                    "el borrador nuevo indica reproduction y noReproductionReason: elige uno"
                        .to_owned(),
                );
            } else if !has_reproduction && !has_reason {
                errors.push(
                    "el borrador nuevo necesita reproduction o noReproductionReason no vacío"
                        .to_owned(),
                );
            }
        }
        DraftStage::Reproduced => {
            if draft.reproduction.is_some() || draft.no_reproduction_reason.is_some() {
                errors.push(
                    "el bug ya está reproducido: reproduction y noReproductionReason deben ser null"
                        .to_owned(),
                );
            }
        }
        DraftStage::CodeDone => {
            if draft.reproduction.is_some() {
                errors.push("el arreglo ya está empezado: reproduction debe ser null".to_owned());
            }
            if !has_reason {
                errors.push(
                    "el arreglo ya está empezado: noReproductionReason debe explicar el motivo"
                        .to_owned(),
                );
            }
        }
    }

    if let Some(reproduction) = &draft.reproduction {
        if reproduction.instructions.trim().is_empty() {
            errors.push("la reproducción no tiene instrucciones".to_owned());
        }
        if reproduction.checks.is_empty() {
            errors.push("la reproducción no indica ninguna comprobación".to_owned());
        }
        let mut repeated = HashSet::new();
        for name in &reproduction.checks {
            if !repeated.insert(name.as_str()) {
                errors.push(format!("la reproducción repite la comprobación «{name}»"));
            }
        }
        let invalid: Vec<&str> = reproduction
            .checks
            .iter()
            .map(String::as_str)
            .filter(|name| !rules.passing_checks.iter().any(|passing| passing == name))
            .collect();
        if !invalid.is_empty() {
            let allowed = if rules.passing_checks.is_empty() {
                "ninguna".to_owned()
            } else {
                rules.passing_checks.join(", ")
            };
            errors.push(format!(
                "reproduction.checks solo puede usar comprobaciones que pasaban al empezar ({allowed}); no valen: {}",
                invalid.join(", ")
            ));
        }
    }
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
    rules: &DraftRules,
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
    let errors = check_draft(draft, rules);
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
    let base_proposal = if rules.fragments.is_some() {
        strip_sources_section(&draft.proposal)
    } else {
        draft.proposal.clone()
    };
    let mut proposal = if rules.kind == RunKind::Bug {
        proposal_with_diagnosis(&base_proposal, draft)
    } else {
        base_proposal
    };
    if rules.kind == RunKind::Project {
        if let Some(commands) = &draft.commands {
            proposal = proposal_with_commands(&proposal, commands);
        }
    }
    if let Some(fragments) = &rules.fragments {
        if let Some(sources) = &draft.sources {
            append_sources(&mut proposal, sources, fragments);
        }
    }
    write_file_no_symlink(&change_dir, "proposal.md", &proposal)?;
    if let Some(design) = &draft.design {
        write_file_no_symlink(&change_dir, "design.md", design)?;
    }
    for spec in &draft.specs {
        let spec_rel = format!("{change_rel}/specs/{}", spec.capability);
        let spec_dir = ensure_dir_no_symlink(work, &spec_rel)?;
        write_file_no_symlink(&spec_dir, "spec.md", &spec.content)?;
    }
    let reproduction = if rules.kind == RunKind::Bug {
        draft.reproduction.as_ref()
    } else {
        None
    };
    let tasks = render_tasks(&draft.tasks, reproduction);
    write_file_no_symlink(&change_dir, "tasks.md", &tasks)?;
    Ok(())
}

fn proposal_with_diagnosis(base: &str, draft: &DraftOutput) -> String {
    let mut text = base.to_owned();
    if let Some(diagnosis) = &draft.diagnosis {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str("## Diagnosis\n\n");
        text.push_str(&format!("**Expected:** {}\n\n", diagnosis.expected));
        text.push_str(&format!("**Observed:** {}\n\n", diagnosis.observed));
        text.push_str(&format!("**Cause:** {}\n", diagnosis.cause));
        if let Some(reason) = &draft.no_reproduction_reason {
            if !reason.trim().is_empty() {
                text.push('\n');
                text.push_str(&format!("**No automated reproduction:** {reason}\n"));
            }
        }
    }
    text
}

fn strip_sources_section(text: &str) -> String {
    let mut offset = 0usize;
    let mut cut = None;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        if content.trim_end() == "## Sources" {
            cut = Some(offset);
            break;
        }
        offset += line.len();
    }
    let Some(position) = cut else {
        return text.to_owned();
    };
    let mut kept = text[..position].trim_end_matches('\n').to_owned();
    if !kept.is_empty() {
        kept.push('\n');
    }
    kept
}

fn append_sources(proposal: &mut String, sources: &[SourceUse], fragments: &[KnowledgeFragment]) {
    let mut lines = Vec::new();
    for source in sources {
        let Some(fragment) = fragments.iter().find(|fragment| fragment.id == source.id) else {
            continue;
        };
        let mut location = sanitize_inline(&fragment.fragment.path);
        if let Some(section) = &fragment.fragment.section {
            location.push_str(" > ");
            location.push_str(&sanitize_inline(section));
        }
        if let Some(page) = fragment.fragment.page {
            location.push_str(&format!(", página {page}"));
        }
        let purpose = sanitize_inline(&source.purpose);
        lines.push(format!("- {location}: {purpose}\n"));
    }
    if lines.is_empty() {
        return;
    }
    if !proposal.is_empty() && !proposal.ends_with('\n') {
        proposal.push('\n');
    }
    if !proposal.is_empty() {
        proposal.push('\n');
    }
    proposal.push_str("## Sources\n\n");
    for line in lines {
        proposal.push_str(&line);
    }
}

fn max_backtick_run(text: &str) -> usize {
    let mut longest = 0usize;
    let mut current = 0usize;
    for ch in text.chars() {
        if ch == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    longest
}

fn code_block(text: &str) -> String {
    let fence = "`".repeat((max_backtick_run(text) + 1).max(3));
    format!("{fence}sh\n{}\n{fence}", text.trim())
}

fn commands_section(commands: &DraftCommands) -> String {
    let mut text = String::from("## Commands\n\n### Preparación\n\n");
    if commands.setup.is_empty() {
        text.push_str("Ninguna.\n\n");
    } else {
        for command in &commands.setup {
            text.push_str(&code_block(command));
            text.push_str("\n\n");
        }
    }
    text.push_str("### Comprobaciones\n\n");
    for check in &commands.checks {
        let name = sanitize_inline(check.name.trim());
        text.push_str(&format!("**{name}**\n\nOrden:\n\n"));
        text.push_str(&code_block(&check.command));
        text.push_str("\n\nArreglo:\n\n");
        match check
            .fix
            .as_deref()
            .map(str::trim)
            .filter(|fix| !fix.is_empty())
        {
            Some(fix) => text.push_str(&code_block(fix)),
            None => text.push_str("Ninguno."),
        }
        text.push_str("\n\n");
    }
    while text.ends_with("\n\n") {
        text.pop();
    }
    text
}

fn is_level_two_heading(line: &str) -> bool {
    let content = line.trim_end_matches(['\r', '\n']);
    content.trim_end() == "## Commands" || content.starts_with("# ") || content.starts_with("## ")
}

fn proposal_with_commands(proposal: &str, commands: &DraftCommands) -> String {
    let section = commands_section(commands);
    let mut offset = 0usize;
    let mut start = None;
    for line in proposal.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        if content.trim_end() == "## Commands" {
            start = Some(offset);
            break;
        }
        offset += line.len();
    }
    let Some(start) = start else {
        let mut text = proposal.trim_end_matches('\n').to_owned();
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&section);
        text.push('\n');
        return text;
    };
    let mut end = proposal.len();
    let mut offset = start;
    let mut first = true;
    for line in proposal[start..].split_inclusive('\n') {
        if first {
            first = false;
        } else if is_level_two_heading(line) {
            end = offset;
            break;
        }
        offset += line.len();
    }
    let mut text = String::new();
    text.push_str(&proposal[..start]);
    text.push_str(&section);
    text.push('\n');
    if end < proposal.len() {
        let rest = &proposal[end..];
        if !rest.starts_with('\n') {
            text.push('\n');
        }
        text.push_str(rest);
    }
    text
}

fn sanitize_inline(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                ch
            }
        })
        .collect()
}

fn render_tasks(tasks: &[DraftTask], reproduction: Option<&DraftReproduction>) -> String {
    let mut all: Vec<(&str, &str)> = Vec::new();
    if let Some(reproduction) = reproduction {
        all.push((REPRODUCTION_TASK_TITLE, reproduction.instructions.as_str()));
    }
    for task in tasks {
        all.push((task.title.as_str(), task.instructions.as_str()));
    }
    if all.is_empty() {
        return "No hay tareas de código: el cambio solo corrige especificaciones.\n".to_owned();
    }
    let mut out = String::from("## 1. Implementación\n");
    for (index, (title, instructions)) in all.iter().enumerate() {
        let title = title.replace(['\r', '\n'], " ");
        out.push('\n');
        out.push_str(&format!("- [ ] 1.{} {}\n", index + 1, title));
        let instructions = instructions.replace("\r\n", "\n").replace('\r', "\n");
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
        if output.ending == Ending::Stopped {
            return Err(CoreError::OpenSpec(format!(
                "openspec validate se detuvo inesperadamente: {}",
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
            Ending::Stopped => Err(CoreError::OpenSpec(format!(
                "openspec {action} se detuvo inesperadamente: {}",
                output_summary(&output)
            ))),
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
            overview: Some(Overview {
                why: "Hace falta saludar a cada cliente.".to_owned(),
                what: "Se añade un saludo al entrar y el resto no cambia.".to_owned(),
            }),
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
            unverified: vec![],
            diagnosis: None,
            reproduction: None,
            no_reproduction_reason: None,
            sources: None,
            conflicts: None,
            commands: None,
        }
    }

    fn change_rules() -> DraftRules {
        DraftRules::default()
    }

    #[test]
    fn check_draft_acepta_un_borrador_valido() {
        assert!(check_draft(&valid_draft(), &change_rules()).is_empty());

        let mut without_specs = valid_draft();
        without_specs.skip_specs = true;
        without_specs.specs.clear();
        assert!(check_draft(&without_specs, &change_rules()).is_empty());
    }

    #[test]
    fn check_draft_reserva_el_nombre_archive() {
        let mut draft = valid_draft();
        draft.change_id = "archive".to_owned();
        assert_eq!(check_draft(&draft, &change_rules()).len(), 1);
    }

    #[test]
    fn sin_tareas_solo_vale_un_cambio_de_especificaciones_sin_codigo() {
        let mut spec_only = valid_draft();
        spec_only.tasks.clear();
        assert!(check_draft(&spec_only, &change_rules()).is_empty());

        let has_code = DraftRules {
            has_code: true,
            ..change_rules()
        };
        assert!(!check_draft(&spec_only, &has_code).is_empty());
        let bug = DraftRules {
            kind: RunKind::Bug,
            ..change_rules()
        };
        assert!(check_draft(&spec_only, &bug)
            .iter()
            .any(|error| error.contains("al menos una tarea")));
        let mut skipped = spec_only.clone();
        skipped.skip_specs = true;
        skipped.specs.clear();
        assert!(check_draft(&skipped, &change_rules())
            .iter()
            .any(|error| error.contains("al menos una tarea")));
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
        let errors = check_draft(&draft, &change_rules()).join("\n");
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
        no_tasks.skip_specs = true;
        no_tasks.specs.clear();
        assert!(check_draft(&no_tasks, &change_rules())
            .iter()
            .any(|error| error.contains("al menos una tarea")));

        let mut skip_with_specs = valid_draft();
        skip_with_specs.skip_specs = true;
        assert!(check_draft(&skip_with_specs, &change_rules())
            .iter()
            .any(|error| error.contains("skipSpecs es true")));

        let mut specs_without_skip = valid_draft();
        specs_without_skip.specs.clear();
        assert!(check_draft(&specs_without_skip, &change_rules())
            .iter()
            .any(|error| error.contains("skipSpecs es false")));
    }

    #[test]
    fn draft_schema_es_estricto_y_con_todos_los_requeridos() {
        let schema = draft_schema(RunKind::Change, false);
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
            "overview",
            "design",
            "skipSpecs",
            "specs",
            "tasks",
            "openQuestions",
            "unverified",
        ] {
            assert!(required.contains(&key), "falta {key}");
            assert!(schema["properties"].get(key).is_some(), "falta {key}");
        }
        assert_eq!(
            schema["properties"]["unverified"],
            json!({
                "type": "array",
                "items": { "type": "string" }
            })
        );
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
            overview: Some(Overview {
                why: "Motivo".to_owned(),
                what: "Cambio".to_owned(),
            }),
            design: None,
            skip_specs: true,
            specs: vec![],
            tasks: vec![DraftTask {
                title: "T".to_owned(),
                instructions: "I".to_owned(),
                files: vec!["a".to_owned()],
            }],
            open_questions: vec!["¿?".to_owned()],
            unverified: vec!["Dato supuesto".to_owned()],
            diagnosis: None,
            reproduction: None,
            no_reproduction_reason: None,
            sources: None,
            conflicts: None,
            commands: None,
        };
        let value = serde_json::to_value(&draft).unwrap();
        assert_eq!(value["changeId"], "cambio");
        assert_eq!(value["skipSpecs"], true);
        assert_eq!(value["openQuestions"][0], "¿?");
        assert_eq!(value["unverified"][0], "Dato supuesto");
        assert!(value.get("design").is_some());
        assert_eq!(value["design"], Value::Null);
        let parsed: DraftOutput = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, draft);
    }

    #[test]
    fn draft_output_lee_overview_de_forma_tolerante() {
        let base = json!({
            "changeId": "cambio",
            "title": "Título",
            "proposal": "P",
            "design": null,
            "skipSpecs": true,
            "specs": [],
            "tasks": [{"title": "T", "instructions": "I", "files": []}],
            "openQuestions": []
        });

        let absent: DraftOutput = serde_json::from_value(base.clone()).unwrap();
        assert_eq!(absent.overview, None);
        assert_eq!(absent.change_id, "cambio");
        assert!(absent.unverified.is_empty());

        let valid = json!({
            "why": "Motivo del cambio.",
            "what": "Cambio que se hará."
        });
        let mut with_valid = base.clone();
        with_valid["overview"] = valid.clone();
        let parsed: DraftOutput = serde_json::from_value(with_valid).unwrap();
        assert_eq!(
            parsed.overview,
            Some(Overview {
                why: "Motivo del cambio.".to_owned(),
                what: "Cambio que se hará.".to_owned(),
            })
        );

        let invalid_cases = [
            Value::Null,
            json!({"why": "Solo el motivo"}),
            json!({"what": "Solo lo que se hará"}),
            json!({"why": "Motivo", "what": " "}),
            json!({"why": "\n\t", "what": "Cambio"}),
            json!({"why": "", "what": "Cambio"}),
            json!({"why": 3, "what": "Cambio"}),
            json!(["Motivo", "Cambio"]),
            json!("Motivo y cambio"),
            json!(42),
            json!({"why": "Motivo", "what": "Cambio", "extra": true}),
        ];
        for overview in invalid_cases {
            let mut value = base.clone();
            value["overview"] = overview;
            let parsed: DraftOutput = serde_json::from_value(value).unwrap();
            assert_eq!(parsed.overview, None);
            assert_eq!(parsed.change_id, "cambio");
            assert_eq!(parsed.title, "Título");
        }
    }

    #[test]
    fn draft_schema_exige_overview_en_los_dos_tipos() {
        for kind in [RunKind::Change, RunKind::Bug] {
            let schema = draft_schema(kind, false);
            let required: Vec<&str> = schema["required"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap())
                .collect();
            assert!(required.contains(&"overview"), "kind {kind:?}");
            let overview = &schema["properties"]["overview"];
            assert_eq!(overview["type"], "object", "kind {kind:?}");
            assert_eq!(overview["additionalProperties"], false, "kind {kind:?}");
            let overview_required: Vec<&str> = overview["required"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap())
                .collect();
            assert_eq!(overview_required, vec!["why", "what"], "kind {kind:?}");
            assert_eq!(
                overview["properties"]["why"]["type"], "string",
                "kind {kind:?}"
            );
            assert_eq!(
                overview["properties"]["what"]["type"], "string",
                "kind {kind:?}"
            );
        }
    }

    #[test]
    fn write_draft_no_escribe_overview_en_openspec() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let draft = valid_draft();
        write_draft(work, "cambio", None, &draft, &change_rules()).unwrap();
        let dir = work.join("openspec/changes/cambio");
        assert!(!dir.join("resumen.md").exists());
        let proposal = fs::read_to_string(dir.join("proposal.md")).unwrap();
        assert!(!proposal.contains("Hace falta saludar a cada cliente."));
        assert!(!proposal.contains("Se añade un saludo al entrar"));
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
        write_draft(work, "agregar-saludo", None, &draft, &change_rules()).unwrap();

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
        write_draft(work, "viejo", None, &valid_draft(), &change_rules()).unwrap();

        let mut draft = valid_draft();
        draft.change_id = "nuevo".to_owned();
        draft.skip_specs = true;
        draft.specs.clear();
        draft.design = None;
        write_draft(work, "nuevo", Some("viejo"), &draft, &change_rules()).unwrap();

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
        assert!(write_draft(work, "../malo", None, &draft, &change_rules()).is_err());
        assert!(write_draft(work, "malo", Some("../otro"), &draft, &change_rules()).is_err());
        let mut bad_capability = valid_draft();
        bad_capability.specs[0].capability = "../fuera".to_owned();
        assert!(write_draft(work, "malo", None, &bad_capability, &change_rules()).is_err());
        assert!(!work.join("openspec").exists());

        let outside = tempdir().unwrap();
        fs::create_dir_all(work.join("openspec/changes")).unwrap();
        symlink(outside.path(), work.join("openspec/changes/enlazado")).unwrap();
        let mut symlink_draft = valid_draft();
        symlink_draft.change_id = "enlazado".to_owned();
        let error =
            write_draft(work, "enlazado", None, &symlink_draft, &change_rules()).unwrap_err();
        assert!(error.to_string().contains("enlace simbólico"), "{error}");
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);

        let temp2 = tempdir().unwrap();
        let work2 = temp2.path();
        let outside2 = tempdir().unwrap();
        symlink(outside2.path(), work2.join("openspec")).unwrap();
        let error = write_draft(work2, "nuevo", None, &draft, &change_rules()).unwrap_err();
        assert!(error.to_string().contains("enlace simbólico"), "{error}");
        assert_eq!(fs::read_dir(outside2.path()).unwrap().count(), 0);
    }

    #[test]
    fn mark_task_marca_existente_y_anade_nueva() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        write_draft(work, "cambio", None, &valid_draft(), &change_rules()).unwrap();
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
        write_draft(work, "cambio-valido", None, &valid, &change_rules()).unwrap();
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
        write_draft(work, "cambio-malo", None, &invalid, &change_rules()).unwrap();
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
            &change_rules(),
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

    fn bug_draft() -> DraftOutput {
        let mut draft = valid_draft();
        draft.diagnosis = Some(Diagnosis {
            expected: "El total nunca es negativo".to_owned(),
            observed: "El total queda en negativo".to_owned(),
            cause: "Falta limitar en src/saludo.js".to_owned(),
        });
        draft.reproduction = Some(DraftReproduction {
            checks: vec!["tests".to_owned()],
            instructions: "Añade un test en tests/saludo.test.js.".to_owned(),
            files: vec!["tests/saludo.test.js".to_owned()],
        });
        draft.no_reproduction_reason = None;
        draft
    }

    fn bug_rules(stage: DraftStage, passing: &[&str]) -> DraftRules {
        DraftRules {
            has_code: false,
            kind: RunKind::Bug,
            passing_checks: passing.iter().map(|name| (*name).to_owned()).collect(),
            stage,
            fragments: None,
        }
    }

    #[test]
    fn check_draft_de_bug_valida_diagnostico_reproduccion_y_etapas() {
        let rules = bug_rules(DraftStage::Fresh, &["tests", "lint"]);
        assert!(check_draft(&bug_draft(), &rules).is_empty());

        let mut missing = bug_draft();
        missing.diagnosis = None;
        let errors = check_draft(&missing, &rules).join("\n");
        assert!(errors.contains("diagnóstico"), "{errors}");

        let mut blank = bug_draft();
        blank.diagnosis = Some(Diagnosis {
            expected: " ".to_owned(),
            observed: String::new(),
            cause: "\n".to_owned(),
        });
        let errors = check_draft(&blank, &rules).join("\n");
        for name in ["expected", "observed", "cause"] {
            assert!(errors.contains(name), "falta {name}: {errors}");
        }

        let mut both = bug_draft();
        both.no_reproduction_reason = Some("no hay test".to_owned());
        let errors = check_draft(&both, &rules).join("\n");
        assert!(errors.contains("reproduction"), "{errors}");

        let mut neither = bug_draft();
        neither.reproduction = None;
        let errors = check_draft(&neither, &rules).join("\n");
        assert!(errors.contains("noReproductionReason"), "{errors}");

        let mut no_reproduction = bug_draft();
        no_reproduction.reproduction = None;
        no_reproduction.no_reproduction_reason = Some("defecto visual".to_owned());
        assert!(check_draft(&no_reproduction, &rules).is_empty());

        let mut bad_reproduction = bug_draft();
        bad_reproduction.reproduction = Some(DraftReproduction {
            checks: vec![
                "tests".to_owned(),
                "tests".to_owned(),
                "lint".to_owned(),
                "no-pasaba".to_owned(),
            ],
            instructions: "  ".to_owned(),
            files: vec![],
        });
        let errors = check_draft(&bad_reproduction, &rules).join("\n");
        assert!(errors.contains("instrucciones"), "{errors}");
        assert!(errors.contains("repite"), "{errors}");
        assert!(errors.contains("tests, lint"), "{errors}");
        assert!(errors.contains("no-pasaba"), "{errors}");

        let empty_checks = DraftRules {
            kind: RunKind::Bug,
            passing_checks: Vec::new(),
            stage: DraftStage::Fresh,
            has_code: false,
            fragments: None,
        };
        let errors = check_draft(&bug_draft(), &empty_checks).join("\n");
        assert!(errors.contains("ninguna"), "{errors}");

        // Reproduced: reproduction y noReproductionReason deben ser null.
        let reproduced = bug_rules(DraftStage::Reproduced, &["tests"]);
        assert!(!check_draft(&bug_draft(), &reproduced).is_empty());
        let mut reproduced_ok = bug_draft();
        reproduced_ok.reproduction = None;
        reproduced_ok.no_reproduction_reason = None;
        assert!(check_draft(&reproduced_ok, &reproduced).is_empty());
        reproduced_ok.no_reproduction_reason = Some("motivo".to_owned());
        assert!(!check_draft(&reproduced_ok, &reproduced).is_empty());

        // CodeDone: reproduction null y noReproductionReason no en blanco.
        let code_done = bug_rules(DraftStage::CodeDone, &["tests"]);
        let mut done = bug_draft();
        done.reproduction = None;
        done.no_reproduction_reason = None;
        assert!(!check_draft(&done, &code_done).is_empty());
        done.no_reproduction_reason = Some("  ".to_owned());
        assert!(!check_draft(&done, &code_done).is_empty());
        done.no_reproduction_reason = Some("defecto visual".to_owned());
        assert!(check_draft(&done, &code_done).is_empty());
        done.reproduction = bug_draft().reproduction;
        assert!(!check_draft(&done, &code_done).is_empty());
    }

    #[test]
    fn draft_schema_de_bug_anade_campos_obligatorios() {
        let change = draft_schema(RunKind::Change, false);
        assert!(change["properties"].get("diagnosis").is_none());
        assert!(change["properties"].get("reproduction").is_none());
        let bug = draft_schema(RunKind::Bug, false);
        let required: Vec<&str> = bug["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        for key in [
            "changeId",
            "title",
            "proposal",
            "overview",
            "design",
            "skipSpecs",
            "specs",
            "tasks",
            "openQuestions",
            "unverified",
            "diagnosis",
            "reproduction",
            "noReproductionReason",
        ] {
            assert!(required.contains(&key), "falta {key}");
            assert!(bug["properties"].get(key).is_some(), "falta {key}");
        }
        assert_eq!(
            bug["properties"]["unverified"],
            json!({
                "type": "array",
                "items": { "type": "string" }
            })
        );
        let diagnosis = &bug["properties"]["diagnosis"];
        assert_eq!(diagnosis["additionalProperties"], false);
        let diagnosis_required: Vec<&str> = diagnosis["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert_eq!(diagnosis_required, vec!["expected", "observed", "cause"]);
        let reproduction = &bug["properties"]["reproduction"];
        let types: Vec<&str> = reproduction["type"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert!(types.contains(&"object"));
        assert!(types.contains(&"null"));
        for key in ["checks", "instructions", "files"] {
            assert!(reproduction["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|value| value == key));
        }
        let reason_types: Vec<&str> = bug["properties"]["noReproductionReason"]["type"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert!(reason_types.contains(&"string"));
        assert!(reason_types.contains(&"null"));
    }

    #[test]
    fn write_draft_de_bug_anade_diagnostico_y_tarea_de_reproduccion() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let draft = bug_draft();
        let rules = bug_rules(DraftStage::Fresh, &["tests"]);
        write_draft(work, "corregir-total", None, &draft, &rules).unwrap();
        let dir = work.join("openspec/changes/corregir-total");
        let proposal = fs::read_to_string(dir.join("proposal.md")).unwrap();
        assert!(proposal.starts_with(&draft.proposal), "{proposal}");
        assert!(proposal.ends_with(
            "## Diagnosis\n\n**Expected:** El total nunca es negativo\n\n**Observed:** El total queda en negativo\n\n**Cause:** Falta limitar en src/saludo.js\n"
        ), "{proposal}");
        let tasks = fs::read_to_string(dir.join("tasks.md")).unwrap();
        assert!(
            tasks.contains("- [ ] 1.1 Reproducir el bug con un test\n"),
            "{tasks}"
        );
        assert!(tasks.contains("  Añade un test en tests/saludo.test.js.\n"));
        assert!(tasks.contains("- [ ] 1.2 Primera\n"), "{tasks}");
        assert!(tasks.contains("- [ ] 1.3 Segunda\n"), "{tasks}");

        let temp2 = tempdir().unwrap();
        let work2 = temp2.path();
        let mut no_test = bug_draft();
        no_test.reproduction = None;
        no_test.no_reproduction_reason = Some("defecto visual".to_owned());
        let rules2 = bug_rules(DraftStage::Fresh, &["tests"]);
        write_draft(work2, "sin-test", None, &no_test, &rules2).unwrap();
        let dir2 = work2.join("openspec/changes/sin-test");
        let proposal2 = fs::read_to_string(dir2.join("proposal.md")).unwrap();
        assert!(proposal2.ends_with("**No automated reproduction:** defecto visual\n"));
        let tasks2 = fs::read_to_string(dir2.join("tasks.md")).unwrap();
        assert!(!tasks2.contains("Reproducir el bug"), "{tasks2}");
        assert!(tasks2.contains("- [ ] 1.1 Primera\n"), "{tasks2}");

        let temp3 = tempdir().unwrap();
        let work3 = temp3.path();
        let mut reproduced = bug_draft();
        reproduced.reproduction = None;
        write_draft(
            work3,
            "ya-reproducido",
            None,
            &reproduced,
            &bug_rules(DraftStage::Reproduced, &["tests"]),
        )
        .unwrap();
        let dir3 = work3.join("openspec/changes/ya-reproducido");
        let proposal3 = fs::read_to_string(dir3.join("proposal.md")).unwrap();
        assert!(proposal3.contains("## Diagnosis"), "{proposal3}");
        assert!(
            !proposal3.contains("No automated reproduction"),
            "{proposal3}"
        );
    }
    fn document_fragments() -> Vec<KnowledgeFragment> {
        vec![
            KnowledgeFragment {
                id: "D1".to_owned(),
                fragment: harness_knowledge::Fragment {
                    path: "docs/ipc.md".to_owned(),
                    section: Some("Ajustes > Remotos".to_owned()),
                    page: Some(3),
                    text: "TEXTO-SECRETO-DEL-DOCUMENTO".to_owned(),
                },
            },
            KnowledgeFragment {
                id: "D2".to_owned(),
                fragment: harness_knowledge::Fragment {
                    path: "notas.txt".to_owned(),
                    section: None,
                    page: None,
                    text: "Otro texto.".to_owned(),
                },
            },
        ]
    }

    fn document_rules() -> DraftRules {
        DraftRules {
            fragments: Some(document_fragments()),
            ..DraftRules::default()
        }
    }

    fn draft_with_sources() -> DraftOutput {
        let mut draft = valid_draft();
        draft.sources = Some(vec![
            SourceUse {
                id: "D1".to_owned(),
                purpose: "Justifica\nel cambio.".to_owned(),
            },
            SourceUse {
                id: "D2".to_owned(),
                purpose: "Da\tcontexto.".to_owned(),
            },
        ]);
        draft.conflicts = Some(vec!["El documento fija 5 y el código 6.".to_owned()]);
        draft
    }

    #[test]
    fn check_draft_con_fragmentos_valida_fuentes_y_conflictos() {
        let rules = document_rules();
        let mut draft = draft_with_sources();
        assert!(check_draft(&draft, &rules).is_empty());

        draft.sources = None;
        let errors = check_draft(&draft, &rules).join("\n");
        assert!(errors.contains("sources"), "{errors}");

        draft.sources = Some(vec![]);
        draft.conflicts = None;
        let errors = check_draft(&draft, &rules).join("\n");
        assert!(errors.contains("conflicts"), "{errors}");

        let mut bad = draft_with_sources();
        bad.sources = Some(vec![
            SourceUse {
                id: "D9".to_owned(),
                purpose: "No existe.".to_owned(),
            },
            SourceUse {
                id: "D1".to_owned(),
                purpose: "   ".to_owned(),
            },
            SourceUse {
                id: "D1".to_owned(),
                purpose: "Repetida.".to_owned(),
            },
            SourceUse {
                id: "D2".to_owned(),
                purpose: "Vale.".to_owned(),
            },
        ]);
        let errors = check_draft(&bad, &rules).join("\n");
        assert!(errors.contains("D9"), "{errors}");
        assert!(errors.contains("no corresponde"), "{errors}");
        assert!(errors.contains("D1, D2"), "{errors}");
        assert!(errors.contains("repetida"), "{errors}");
        assert!(errors.contains("en blanco"), "{errors}");

        let base = valid_draft();
        assert!(check_draft(&base, &rules).join("\n").contains("sources"));

        // Sin fragmentos se descartan aunque lleguen.
        let without_documents = change_rules();
        assert!(check_draft(&draft_with_sources(), &without_documents).is_empty());
    }

    #[test]
    fn draft_schema_con_documentos_exige_fuentes_y_conflictos() {
        for kind in [RunKind::Change, RunKind::Bug] {
            let schema = draft_schema(kind, true);
            let required: Vec<&str> = schema["required"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap())
                .collect();
            assert!(required.contains(&"sources"), "kind {kind:?}");
            assert!(required.contains(&"conflicts"), "kind {kind:?}");
            assert_eq!(
                schema["properties"]["sources"]["items"]["required"],
                json!(["id", "use"])
            );
            assert_eq!(
                schema["properties"]["sources"]["items"]["additionalProperties"],
                false
            );
            assert_eq!(schema["properties"]["conflicts"]["type"], "array");
            assert_eq!(schema["properties"]["conflicts"]["items"]["type"], "string");
        }
        for kind in [RunKind::Change, RunKind::Bug] {
            let schema = draft_schema(kind, false);
            assert!(schema["properties"].get("sources").is_none());
            assert!(schema["properties"].get("conflicts").is_none());
            let required = schema["required"].as_array().unwrap();
            assert!(!required.iter().any(|value| value == "sources"));
            assert!(!required.iter().any(|value| value == "conflicts"));
        }
    }

    #[test]
    fn write_draft_anade_sources_al_final_saneado_y_sin_duplicar() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let draft = draft_with_sources();
        write_draft(work, "con-fuentes", None, &draft, &document_rules()).unwrap();
        let path = work.join("openspec/changes/con-fuentes/proposal.md");
        let proposal = fs::read_to_string(&path).unwrap();
        assert!(proposal.contains(
            "## Sources\n\n- docs/ipc.md > Ajustes > Remotos, página 3: Justifica el cambio.\n- notas.txt: Da contexto.\n"
        ), "{proposal}");
        assert!(!proposal.contains("TEXTO-SECRETO-DEL-DOCUMENTO"));
        assert!(!proposal.contains(&*work.to_string_lossy()));
        assert!(
            !proposal.chars().any(|ch| ch.is_control() && ch != '\n'),
            "{:?}",
            proposal
        );
        assert_eq!(proposal.matches("## Sources").count(), 1);

        // Un segundo borrador que arrastra la sección anterior no la duplica.
        let mut second = draft.clone();
        second.proposal = proposal.clone();
        write_draft(
            work,
            "con-fuentes",
            Some("con-fuentes"),
            &second,
            &document_rules(),
        )
        .unwrap();
        let proposal2 = fs::read_to_string(&path).unwrap();
        assert_eq!(proposal2.matches("## Sources").count(), 1, "{proposal2}");
        assert!(proposal2.contains("- docs/ipc.md > Ajustes > Remotos, página 3:"));

        // Sin fuentes no se escribe la sección, pero se quita la antigua.
        let mut no_sources = draft.clone();
        no_sources.proposal = proposal.clone();
        no_sources.sources = Some(vec![]);
        write_draft(
            work,
            "con-fuentes",
            Some("con-fuentes"),
            &no_sources,
            &document_rules(),
        )
        .unwrap();
        let proposal3 = fs::read_to_string(&path).unwrap();
        assert!(!proposal3.contains("## Sources"), "{proposal3}");

        // Sin documentos, las fuentes se descartan y no se toca el texto.
        let mut discarded = draft_with_sources();
        discarded.proposal = "## Why\n\nTexto con ## Sources dentro.\n".to_owned();
        write_draft(work, "sin-docs", None, &discarded, &change_rules()).unwrap();
        let proposal4 =
            fs::read_to_string(work.join("openspec/changes/sin-docs/proposal.md")).unwrap();
        assert_eq!(proposal4, discarded.proposal);
    }

    fn project_rules() -> DraftRules {
        DraftRules {
            kind: RunKind::Project,
            ..DraftRules::default()
        }
    }

    fn project_draft() -> DraftOutput {
        let mut draft = valid_draft();
        draft.commands = Some(DraftCommands {
            setup: vec!["npm install".to_owned(), "npm run preparar".to_owned()],
            checks: vec![
                Check {
                    name: "tests".to_owned(),
                    command: "npm test".to_owned(),
                    fix: Some("npm run format".to_owned()),
                },
                Check {
                    name: "lint".to_owned(),
                    command: "npm run lint".to_owned(),
                    fix: None,
                },
            ],
        });
        draft
    }

    #[test]
    fn check_draft_de_proyecto_exige_y_valida_los_comandos() {
        let rules = project_rules();
        assert!(check_draft(&project_draft(), &rules).is_empty());

        let mut no_commands = project_draft();
        no_commands.commands = None;
        assert!(check_draft(&no_commands, &rules)
            .iter()
            .any(|error| error.contains("commands")));

        let mut no_checks = project_draft();
        no_checks.commands.as_mut().unwrap().checks.clear();
        assert!(check_draft(&no_checks, &rules)
            .iter()
            .any(|error| error.contains("al menos una comprobación")));

        let mut too_many = project_draft();
        too_many.commands.as_mut().unwrap().checks = (0..9)
            .map(|index| Check {
                name: format!("c{index}"),
                command: "exit 0".to_owned(),
                fix: None,
            })
            .collect();
        assert!(check_draft(&too_many, &rules)
            .iter()
            .any(|error| error.contains("como mucho 8")));

        let mut too_many_setup = project_draft();
        too_many_setup.commands.as_mut().unwrap().setup =
            (0..6).map(|index| format!("echo {index}")).collect();
        assert!(check_draft(&too_many_setup, &rules)
            .iter()
            .any(|error| error.contains("como mucho 5")));

        let mut repeated = project_draft();
        repeated.commands.as_mut().unwrap().checks[1].name = "tests".to_owned();
        assert!(check_draft(&repeated, &rules)
            .iter()
            .any(|error| error.contains("repetida")));

        let mut blank_name = project_draft();
        blank_name.commands.as_mut().unwrap().checks[0].name = "  ".to_owned();
        assert!(check_draft(&blank_name, &rules)
            .iter()
            .any(|error| error.contains("no tiene nombre")));

        let mut blank_command = project_draft();
        blank_command.commands.as_mut().unwrap().checks[0].command = " \n ".to_owned();
        assert!(check_draft(&blank_command, &rules)
            .iter()
            .any(|error| error.contains("no tiene orden")));

        let mut multiline_check = project_draft();
        multiline_check.commands.as_mut().unwrap().checks[0].command =
            "npm test\nnpm run lint".to_owned();
        assert!(check_draft(&multiline_check, &rules)
            .iter()
            .any(|error| error.contains("una sola línea")));

        let mut multiline_setup = project_draft();
        multiline_setup.commands.as_mut().unwrap().setup[0] = "npm install\necho fin".to_owned();
        assert!(check_draft(&multiline_setup, &rules)
            .iter()
            .any(|error| error.contains("una sola línea")));

        let mut multiline_fix = project_draft();
        multiline_fix.commands.as_mut().unwrap().checks[0].fix = Some("uno\ndos".to_owned());
        assert!(check_draft(&multiline_fix, &rules)
            .iter()
            .any(|error| error.contains("una sola línea")));

        let mut skip_specs = project_draft();
        skip_specs.skip_specs = true;
        skip_specs.specs.clear();
        assert!(check_draft(&skip_specs, &rules)
            .iter()
            .any(|error| error.contains("skipSpecs")));

        let mut no_tasks = project_draft();
        no_tasks.tasks.clear();
        assert!(check_draft(&no_tasks, &rules)
            .iter()
            .any(|error| error.contains("al menos una tarea")));

        let mut computed = valid_draft();
        computed.commands = Some(DraftCommands {
            setup: Vec::new(),
            checks: Vec::new(),
        });
        assert!(check_draft(&computed, &change_rules())
            .iter()
            .any(|error| error.contains("commands")));
        let mut bug = bug_draft();
        bug.commands = Some(DraftCommands {
            setup: Vec::new(),
            checks: Vec::new(),
        });
        assert!(check_draft(&bug, &bug_rules(DraftStage::Fresh, &["tests"]))
            .iter()
            .any(|error| error.contains("commands")));
    }

    #[test]
    fn draft_output_lee_commands_con_fix_null() {
        let mut value = serde_json::to_value(project_draft()).unwrap();
        value["commands"]["checks"][1]["fix"] = Value::Null;
        let parsed: DraftOutput = serde_json::from_value(value).unwrap();
        let commands = parsed.commands.as_ref().unwrap();
        assert_eq!(commands.setup[0], "npm install");
        assert_eq!(commands.checks[1].fix, None);
        assert!(check_draft(&parsed, &project_rules()).is_empty());
    }

    #[test]
    fn draft_schema_de_proyecto_exige_commands_estricto() {
        let project = draft_schema(RunKind::Project, false);
        let required: Vec<&str> = project["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert!(required.contains(&"commands"));
        let commands = &project["properties"]["commands"];
        assert_eq!(commands["type"], "object");
        assert_eq!(commands["additionalProperties"], false);
        assert_eq!(commands["required"], json!(["setup", "checks"]));
        assert_eq!(commands["properties"]["setup"]["type"], "array");
        assert_eq!(commands["properties"]["setup"]["items"]["type"], "string");
        let check = &commands["properties"]["checks"]["items"];
        assert_eq!(check["type"], "object");
        assert_eq!(check["additionalProperties"], false);
        assert_eq!(check["required"], json!(["name", "command", "fix"]));
        let fix_types: Vec<&str> = check["properties"]["fix"]["type"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert!(fix_types.contains(&"string"));
        assert!(fix_types.contains(&"null"));
        assert_eq!(check["properties"]["name"]["type"], "string");
        assert_eq!(check["properties"]["command"]["type"], "string");

        for kind in [RunKind::Change, RunKind::Bug] {
            let schema = draft_schema(kind, false);
            assert!(schema["properties"].get("commands").is_none(), "{kind:?}");
            let required = schema["required"].as_array().unwrap();
            assert!(
                !required.iter().any(|value| value == "commands"),
                "{kind:?}"
            );
        }
        let with_documents = draft_schema(RunKind::Project, true);
        let required: Vec<&str> = with_documents["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        for key in ["commands", "sources", "conflicts"] {
            assert!(required.contains(&key), "falta {key}");
        }
    }

    #[test]
    fn write_draft_de_proyecto_anade_y_sustituye_la_seccion_commands() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let mut draft = project_draft();
        draft.commands.as_mut().unwrap().checks[0].command =
            "echo ```fin``` && npm test".to_owned();
        draft.proposal = concat!(
            "## Why\n\n",
            "Motivo.\n\n",
            "## Commands\n\n",
            "```sh\nviejo-comando\n```\n\n",
            "## Impact\n\n",
            "- `src/app.js`.\n"
        )
        .to_owned();
        let rules = project_rules();
        write_draft(work, "proyecto", None, &draft, &rules).unwrap();
        let proposal =
            fs::read_to_string(work.join("openspec/changes/proyecto/proposal.md")).unwrap();
        assert_eq!(proposal.matches("## Commands").count(), 1, "{proposal}");
        assert!(!proposal.contains("viejo-comando"), "{proposal}");
        assert!(proposal.contains("### Preparación"), "{proposal}");
        assert!(proposal.contains("### Comprobaciones"), "{proposal}");
        assert!(proposal.contains("npm install"), "{proposal}");
        assert!(proposal.contains("npm run preparar"), "{proposal}");
        assert!(proposal.contains("**tests**"), "{proposal}");
        assert!(proposal.contains("npm run format"), "{proposal}");
        assert!(proposal.contains("**lint**"), "{proposal}");
        assert!(proposal.contains("Ninguno."), "{proposal}");
        assert!(proposal.contains("````sh\n"), "{proposal}");
        assert!(
            proposal.contains("````sh\necho ```fin``` && npm test\n````"),
            "{proposal}"
        );
        let commands_at = proposal.find("## Commands").unwrap();
        let impact_at = proposal.find("## Impact").unwrap();
        assert!(commands_at < impact_at, "{proposal}");
        assert!(proposal[impact_at..].starts_with("## Impact\n\n- `src/app.js`."));
    }

    #[test]
    fn write_draft_de_proyecto_sin_seccion_previa_la_anade_al_final() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let draft = project_draft();
        let rules = project_rules();
        write_draft(work, "proyecto-nuevo", None, &draft, &rules).unwrap();
        let proposal =
            fs::read_to_string(work.join("openspec/changes/proyecto-nuevo/proposal.md")).unwrap();
        assert!(proposal.starts_with(&draft.proposal), "{proposal}");
        assert_eq!(proposal.matches("## Commands").count(), 1, "{proposal}");
        assert!(proposal.trim_end().ends_with("Ninguno."), "{proposal}");
    }

    #[test]
    fn write_draft_de_bug_escribe_sources_despues_de_diagnosis() {
        let temp = tempdir().unwrap();
        let work = temp.path();
        let mut draft = bug_draft();
        draft.sources = Some(vec![SourceUse {
            id: "D1".to_owned(),
            purpose: "Sostiene el arreglo.".to_owned(),
        }]);
        draft.conflicts = Some(vec![]);
        let rules = DraftRules {
            fragments: Some(document_fragments()),
            ..bug_rules(DraftStage::Fresh, &["tests"])
        };
        write_draft(work, "bug-con-fuentes", None, &draft, &rules).unwrap();
        let proposal =
            fs::read_to_string(work.join("openspec/changes/bug-con-fuentes/proposal.md")).unwrap();
        let diagnosis = proposal.find("## Diagnosis").unwrap();
        let sources = proposal.find("## Sources").unwrap();
        assert!(diagnosis < sources, "{proposal}");
        assert!(
            proposal[sources..].starts_with(
                "## Sources\n\n- docs/ipc.md > Ajustes > Remotos, página 3: Sostiene el arreglo.\n"
            ),
            "{proposal}"
        );
    }
}
