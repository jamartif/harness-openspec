//! Lista de proyectos guardada en `projects.json` y consultas al repositorio.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use harness_agents::{valid_effort, ModelChoice};
use harness_core::{
    new_id, suggest, suggest_wants, Check, Models, ProjectConfig, Store, DEFAULT_CHECK_TIMEOUT_SECS,
};
use harness_knowledge::{load, Unreadable};
use harness_work_items::{AzureTarget, JiraTarget};
use harness_workspace::{
    create_repo_folder, inspect_source, source_files, NewRepoError, WorkspaceError,
};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::agents::ProjectAgent;
use crate::error::AppError;
use crate::skills::ActiveSkill;

/// Proyecto recordado por la aplicación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub config: ProjectConfig,
    pub models: Models,
    /// Creado por la app y todavía sin su primera versión entregada.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
    #[serde(default)]
    pub skills: Vec<ActiveSkill>,
    #[serde(default)]
    pub agents: Vec<ProjectAgent>,
    /// Organización y proyecto de Azure DevOps; el token está en el llavero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub azure_devops: Option<AzureTarget>,
    /// Sitio, proyecto y cuenta de Jira; el token está en el llavero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jira: Option<JiraTarget>,
}

/// Resultado de añadir una carpeta como proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddProjectResult {
    pub project: Project,
    pub existing: bool,
}

/// Ramas locales y rama activa de un proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectBranches {
    pub branches: Vec<String>,
    pub current: Option<String>,
}

/// Comandos propuestos para un proyecto a partir de los manifiestos de su rama de partida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSuggestion {
    pub setup: Vec<String>,
    pub checks: Vec<Check>,
}

/// Resultado de comprobar qué documentos se pueden leer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentsReport {
    pub files: usize,
    pub unreadable: Vec<Unreadable>,
    pub unmatched_exclusions: Vec<String>,
}

const PROJECTS_FILE: &str = "projects.json";
const FOLDER_ERROR: &str = "La carpeta no existe.";
const DUPLICATE_FOLDER_ERROR: &str = "Esta carpeta ya está en la lista.";
const EXCLUSION_ERROR: &str = "Escribe una ruta relativa a la carpeta de documentos.";
const CHECK_TIMEOUT_MIN_SECS: u64 = 10;
const TOKEN_LIMIT_MIN: u64 = 10_000;
const TOKEN_LIMIT_MAX: u64 = 1_000_000_000;
const CHECK_TIMEOUT_MAX_SECS: u64 = 14_400;

/// Crea la carpeta de datos con permisos 0700.
pub fn ensure_data_dir(root: &Path) -> Result<(), AppError> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(root).map_err(|err| {
        AppError::other(format!(
            "No se pudo crear la carpeta de datos {}: {err}.",
            root.display()
        ))
    })?;
    fs::set_permissions(root, fs::Permissions::from_mode(0o700)).map_err(|err| {
        AppError::other(format!(
            "No se pudieron ajustar los permisos de {}: {err}.",
            root.display()
        ))
    })
}

#[derive(Debug, Clone)]
pub struct ProjectStore {
    root: PathBuf,
    path: PathBuf,
    lock: Arc<Mutex<()>>,
}

impl ProjectStore {
    pub fn new(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref().to_path_buf();
        let path = root.join(PROJECTS_FILE);
        Self {
            root,
            path,
            lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn acquire(&self) -> Result<MutexGuard<'_, ()>, AppError> {
        match self.lock.lock() {
            Ok(guard) => Ok(guard),
            Err(poisoned) => Ok(poisoned.into_inner()),
        }
    }

    fn load_locked(&self) -> Result<Vec<Project>, AppError> {
        match fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|err| {
                AppError::other(format!(
                    "El archivo de proyectos {} está dañado y no se puede leer: {err}.",
                    self.path.display()
                ))
            }),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(err) => Err(AppError::other(format!(
                "No se pudo leer el archivo de proyectos {}: {err}.",
                self.path.display()
            ))),
        }
    }

    fn save_locked(&self, projects: &[Project]) -> Result<(), AppError> {
        ensure_data_dir(&self.root)?;
        let mut data = serde_json::to_vec_pretty(projects).map_err(|err| {
            AppError::other(format!(
                "No se pudieron preparar los datos de proyectos: {err}."
            ))
        })?;
        data.push(b'\n');

        let (mut file, temp) = create_temp_file(&self.root, PROJECTS_FILE)?;
        let write_result = file.write_all(&data).and_then(|_| file.sync_all());
        if let Err(err) = write_result {
            drop(file);
            let _ = fs::remove_file(&temp);
            return Err(AppError::other(format!(
                "No se pudo guardar el archivo de proyectos {}: {err}.",
                self.path.display()
            )));
        }
        drop(file);
        if let Err(err) = fs::rename(&temp, &self.path) {
            let _ = fs::remove_file(&temp);
            return Err(AppError::other(format!(
                "No se pudo guardar el archivo de proyectos {}: {err}.",
                self.path.display()
            )));
        }
        Ok(())
    }

    /// Lista los proyectos por nombre.
    pub fn list(&self) -> Result<Vec<Project>, AppError> {
        let _guard = self.acquire()?;
        let mut projects = self.load_locked()?;
        projects.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(projects)
    }

    pub fn get(&self, id: &str) -> Result<Project, AppError> {
        let _guard = self.acquire()?;
        self.load_locked()?
            .into_iter()
            .find(|project| project.id == id)
            .ok_or_else(|| AppError::not_found("No se encontró el proyecto indicado."))
    }

    pub fn find_by_repo(&self, repo: &Path) -> Result<Option<Project>, AppError> {
        let _guard = self.acquire()?;
        Ok(self
            .load_locked()?
            .into_iter()
            .find(|project| project.config.repo == repo))
    }

    /// Añade una carpeta que sea un repositorio git con alguna rama local.
    pub async fn add(&self, path: &str) -> Result<AddProjectResult, AppError> {
        let source = inspect_source(Path::new(path))
            .await
            .map_err(source_error)?;
        if source.branches.is_empty() {
            return Err(AppError::invalid_simple(
                "El repositorio no tiene ninguna rama local desde la que partir.",
            ));
        }
        let base_branch = source
            .current
            .clone()
            .unwrap_or_else(|| source.branches[0].clone());
        let root = source.root;
        let name = root
            .file_name()
            .and_then(|value| value.to_str())
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| root.display().to_string());

        let _guard = self.acquire()?;
        let mut projects = self.load_locked()?;
        if let Some(existing) = projects.iter().find(|project| project.config.repo == root) {
            return Ok(AddProjectResult {
                project: existing.clone(),
                existing: true,
            });
        }

        let id = new_id().map_err(AppError::from)?;
        let project = Project {
            id,
            name,
            config: ProjectConfig {
                repo: root,
                base_branch,
                setup: Vec::new(),
                checks: Vec::new(),
                check_timeout_secs: DEFAULT_CHECK_TIMEOUT_SECS,
                documents: Vec::new(),
                document_exclusions: Vec::new(),
                token_limit: None,
            },
            models: Models::default(),
            fresh: false,
            skills: Vec::new(),
            agents: Vec::new(),
            azure_devops: None,
            jira: None,
        };
        projects.push(project.clone());
        self.save_locked(&projects)?;
        Ok(AddProjectResult {
            project,
            existing: false,
        })
    }

    /// Crea la carpeta con su repositorio y la da de alta como proyecto nuevo.
    pub async fn create(&self, parent: &str, name: &str) -> Result<Project, AppError> {
        let parent = parent.trim();
        if parent.is_empty() {
            return Err(AppError::invalid_simple(
                "Elige la carpeta donde crear el proyecto.",
            ));
        }
        let repo = create_repo_folder(Path::new(parent), name)
            .await
            .map_err(new_repo_error)?;
        let added = self.add(&repo.to_string_lossy()).await?;
        self.modify(&added.project.id, |project| {
            project.fresh = true;
            Ok(())
        })
    }

    /// Guarda los comandos aprobados en la primera versión de un proyecto nuevo.
    pub fn finish_first_version(&self, config: &ProjectConfig) -> Result<bool, AppError> {
        let Some(project) = self.find_by_repo(&config.repo)? else {
            return Ok(false);
        };
        if !project.fresh {
            return Ok(false);
        }
        self.modify(&project.id, |project| {
            project.config.setup = config.setup.clone();
            project.config.checks = config.checks.clone();
            project.fresh = false;
            Ok(())
        })?;
        Ok(true)
    }

    pub async fn branches(&self, id: &str) -> Result<ProjectBranches, AppError> {
        let project = self.get(id)?;
        let source = inspect_source(&project.config.repo)
            .await
            .map_err(|err| AppError::from_workspace(&err))?;
        Ok(ProjectBranches {
            branches: source.branches,
            current: source.current,
        })
    }

    pub async fn suggest_commands(&self, id: &str) -> Result<CommandSuggestion, AppError> {
        let project = self.get(id)?;
        let tree = source_files(
            &project.config.repo,
            &project.config.base_branch,
            &suggest_wants,
        )
        .await
        .map_err(|err| AppError::from_workspace(&err))?;
        let suggestion = suggest(&tree);
        Ok(CommandSuggestion {
            setup: suggestion.setup,
            checks: suggestion.checks,
        })
    }

    /// Comprueba los documentos de las carpetas indicadas sin guardar cambios.
    pub async fn check_documents(
        &self,
        documents: &[String],
        exclusions: &[String],
    ) -> Result<DocumentsReport, AppError> {
        let mut fields = BTreeMap::new();
        let exclusions = normalize_exclusions(exclusions, &mut fields);
        if !fields.is_empty() {
            return Err(AppError::invalid("Revisa los campos marcados.", fields));
        }
        let folders: Vec<PathBuf> = documents
            .iter()
            .map(|folder| PathBuf::from(folder.trim()))
            .collect();
        let cache_dir = Store::new(&self.root).knowledge_dir();
        let cancel = CancellationToken::new();
        let corpus = load(&folders, &exclusions, &cache_dir, None, &cancel)
            .await
            .map_err(|err| {
                AppError::other(format!("No se pudieron leer los documentos: {err}."))
            })?;
        Ok(DocumentsReport {
            files: corpus.files.len(),
            unreadable: corpus.unreadable,
            unmatched_exclusions: corpus.unmatched_exclusions,
        })
    }

    /// Valida todos los campos y guarda el proyecto; conserva su repositorio original.
    pub async fn update(&self, input: Project) -> Result<Project, AppError> {
        let stored = self.get(&input.id)?;
        let mut fields = BTreeMap::new();

        let name = input.name.trim().to_owned();
        if name.is_empty() {
            fields.insert("name".to_owned(), "El nombre es obligatorio.".to_owned());
        }

        let base_branch = input.config.base_branch.trim().to_owned();
        if base_branch.is_empty() {
            fields.insert(
                "baseBranch".to_owned(),
                "La rama de partida es obligatoria.".to_owned(),
            );
        }

        let setup: Vec<String> = input
            .config
            .setup
            .iter()
            .map(|command| command.trim().to_owned())
            .collect();
        for (index, command) in setup.iter().enumerate() {
            if command.is_empty() {
                fields.insert(
                    format!("setup.{index}"),
                    "El comando de preparación no puede estar vacío.".to_owned(),
                );
            }
        }

        let mut checks = Vec::with_capacity(input.config.checks.len());
        let mut seen_names = HashSet::new();
        for (index, check) in input.config.checks.iter().enumerate() {
            let check_name = check.name.trim().to_owned();
            let command = check.command.trim().to_owned();
            if check_name.is_empty() {
                fields.insert(
                    format!("checks.{index}.name"),
                    "El nombre de la comprobación es obligatorio.".to_owned(),
                );
            } else if !seen_names.insert(check_name.clone()) {
                fields.insert(
                    format!("checks.{index}.name"),
                    "Ya hay otra comprobación con este nombre.".to_owned(),
                );
            }
            if command.is_empty() {
                fields.insert(
                    format!("checks.{index}.command"),
                    "El comando de la comprobación es obligatorio.".to_owned(),
                );
            }
            let fix = check
                .fix
                .as_deref()
                .map(str::trim)
                .filter(|fix| !fix.is_empty())
                .map(str::to_owned);
            if fix.as_deref().is_some_and(|fix| fix.contains(['\n', '\r'])) {
                fields.insert(
                    format!("checks.{index}.fix"),
                    "La orden de arreglo debe ir en una sola línea.".to_owned(),
                );
            }
            checks.push(Check {
                name: check_name,
                command,
                fix,
            });
        }

        let documents = normalize_documents(
            &input.config.documents,
            &stored.config.documents,
            &mut fields,
        );
        let document_exclusions =
            normalize_exclusions(&input.config.document_exclusions, &mut fields);

        let check_timeout_secs = input.config.check_timeout_secs;
        if !(CHECK_TIMEOUT_MIN_SECS..=CHECK_TIMEOUT_MAX_SECS).contains(&check_timeout_secs) {
            fields.insert(
                "checkTimeoutSecs".to_owned(),
                "El límite de tiempo debe estar entre 10 y 14400 segundos.".to_owned(),
            );
        }

        let token_limit = input.config.token_limit;
        if token_limit.is_some_and(|limit| !(TOKEN_LIMIT_MIN..=TOKEN_LIMIT_MAX).contains(&limit)) {
            fields.insert(
                "tokenLimit".to_owned(),
                "Escribe un número entre 10 000 y 1 000 000 000.".to_owned(),
            );
        }

        let mut models = input.models;
        normalize_models(&mut models, &mut fields);

        match inspect_source(&stored.config.repo).await {
            Ok(source) => {
                if !base_branch.is_empty() && !source.branches.contains(&base_branch) {
                    fields.insert(
                        "baseBranch".to_owned(),
                        format!("La rama «{base_branch}» no existe en el repositorio."),
                    );
                }
            }
            Err(err) => {
                if !base_branch.is_empty() {
                    fields.insert(
                        "baseBranch".to_owned(),
                        format!(
                            "No se pudo comprobar la rama en el repositorio: {}",
                            source_error_text(&err)
                        ),
                    );
                }
            }
        }

        if !fields.is_empty() {
            return Err(AppError::invalid("Revisa los campos marcados.", fields));
        }

        let mut updated = Project {
            id: stored.id.clone(),
            name,
            config: ProjectConfig {
                repo: stored.config.repo.clone(),
                base_branch,
                setup,
                checks,
                check_timeout_secs,
                documents,
                document_exclusions,
                token_limit,
            },
            models,
            fresh: stored.fresh,
            skills: stored.skills.clone(),
            agents: stored.agents.clone(),
            azure_devops: stored.azure_devops.clone(),
            jira: stored.jira.clone(),
        };

        let _guard = self.acquire()?;
        let mut projects = self.load_locked()?;
        let Some(slot) = projects.iter_mut().find(|project| project.id == stored.id) else {
            return Err(AppError::not_found("No se encontró el proyecto indicado."));
        };
        // Las skills, los agentes y las integraciones pueden haber cambiado mientras se validaban los demás campos.
        updated.fresh = slot.fresh;
        updated.skills = slot.skills.clone();
        updated.agents = slot.agents.clone();
        updated.azure_devops = slot.azure_devops.clone();
        updated.jira = slot.jira.clone();
        *slot = updated.clone();
        self.save_locked(&projects)?;
        Ok(updated)
    }

    /// Modifica lo que se guarda aparte del formulario releyendo el proyecto dentro del bloqueo.
    pub fn modify<F>(&self, id: &str, change: F) -> Result<Project, AppError>
    where
        F: FnOnce(&mut Project) -> Result<(), AppError>,
    {
        let _guard = self.acquire()?;
        let mut projects = self.load_locked()?;
        let Some(slot) = projects.iter_mut().find(|project| project.id == id) else {
            return Err(AppError::not_found("No se encontró el proyecto indicado."));
        };
        change(slot)?;
        let updated = slot.clone();
        self.save_locked(&projects)?;
        Ok(updated)
    }

    pub fn remove(&self, id: &str) -> Result<(), AppError> {
        let _guard = self.acquire()?;
        let mut projects = self.load_locked()?;
        let position = projects
            .iter()
            .position(|project| project.id == id)
            .ok_or_else(|| AppError::not_found("No se encontró el proyecto indicado."))?;
        projects.remove(position);
        self.save_locked(&projects)
    }
}

/// Recorta un modelo elegido y anota en `fields` por qué no vale.
pub(crate) fn normalize_choice(
    choice: &mut ModelChoice,
    key: &str,
    fields: &mut BTreeMap<String, String>,
) {
    choice.model = choice.model.trim().to_owned();
    choice.effort = choice
        .effort
        .take()
        .map(|effort| effort.trim().to_owned())
        .filter(|effort| !effort.is_empty());
    if choice.model.is_empty() {
        fields.insert(key.to_owned(), "Elige un modelo.".to_owned());
    } else if choice
        .effort
        .as_deref()
        .is_some_and(|effort| !valid_effort(effort))
    {
        fields.insert(key.to_owned(), "Elige otro esfuerzo.".to_owned());
    }
}

/// Recorta los modelos elegidos y anota en `fields` los que no valen.
pub(crate) fn normalize_models(models: &mut Models, fields: &mut BTreeMap<String, String>) {
    let choices = [
        ("drafter", Some(&mut models.drafter)),
        ("reviewer", Some(&mut models.reviewer)),
        ("implementer", Some(&mut models.implementer)),
        ("escalation", models.escalation.as_mut()),
    ];
    for (role, choice) in choices {
        let Some(choice) = choice else {
            continue;
        };
        normalize_choice(choice, &format!("models.{role}"), fields);
    }
    if models.escalation.as_ref() == Some(&models.implementer)
        && !models.implementer.model.is_empty()
    {
        fields.insert(
            "models.escalation".to_owned(),
            "Elige un modelo distinto del que implementa, o el mismo con otro esfuerzo.".to_owned(),
        );
    }
}

fn normalize_documents(
    raw: &[PathBuf],
    stored: &[PathBuf],
    fields: &mut BTreeMap<String, String>,
) -> Vec<PathBuf> {
    let mut documents = Vec::with_capacity(raw.len());
    let mut seen = HashSet::new();
    for (index, value) in raw.iter().enumerate() {
        let text = value.to_string_lossy();
        let trimmed = text.trim();
        let already_stored = stored
            .iter()
            .find(|saved| saved.as_path() == Path::new(trimmed));
        let canonical = if let Some(saved) = already_stored {
            saved.clone()
        } else {
            let path = Path::new(trimmed);
            if trimmed.is_empty() || !path.is_absolute() {
                fields.insert(format!("documents.{index}"), FOLDER_ERROR.to_owned());
                continue;
            }
            match fs::metadata(path) {
                Ok(meta) if meta.is_dir() => {}
                _ => {
                    fields.insert(format!("documents.{index}"), FOLDER_ERROR.to_owned());
                    continue;
                }
            }
            match fs::canonicalize(path) {
                Ok(canonical) => canonical,
                Err(_) => {
                    fields.insert(format!("documents.{index}"), FOLDER_ERROR.to_owned());
                    continue;
                }
            }
        };
        if !seen.insert(canonical.clone()) {
            fields.insert(
                format!("documents.{index}"),
                DUPLICATE_FOLDER_ERROR.to_owned(),
            );
            continue;
        }
        documents.push(canonical);
    }
    documents
}

fn normalize_exclusions(raw: &[String], fields: &mut BTreeMap<String, String>) -> Vec<String> {
    let mut exclusions = Vec::with_capacity(raw.len());
    for (index, value) in raw.iter().enumerate() {
        match clean_exclusion(value) {
            Some(clean) => exclusions.push(clean),
            None => {
                fields.insert(
                    format!("documentExclusions.{index}"),
                    EXCLUSION_ERROR.to_owned(),
                );
            }
        }
    }
    exclusions
}

fn clean_exclusion(raw: &str) -> Option<String> {
    let mut text = raw.trim();
    while let Some(rest) = text.strip_prefix("./") {
        text = rest;
    }
    text = text.trim_end_matches('/');
    if text.is_empty() {
        return None;
    }
    let path = Path::new(text);
    if path
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        Some(text.to_owned())
    } else {
        None
    }
}

fn source_error_text(err: &WorkspaceError) -> String {
    match err {
        WorkspaceError::NotARepository(path) => {
            format!("la carpeta no es un repositorio git ({})", path.display())
        }
        WorkspaceError::NoCommits => "el repositorio no tiene ningún commit".to_owned(),
        WorkspaceError::BranchNotFound(branch) => format!("no existe la rama «{branch}»"),
        WorkspaceError::BranchExists(branch) => {
            format!("la rama «{branch}» ya existe con otro contenido")
        }
        WorkspaceError::Git(detail) => format!("Git falló: {detail}"),
        WorkspaceError::Io(err) => format!("error de archivos: {err}"),
        WorkspaceError::Cancelled => "la operación se canceló".to_owned(),
    }
}

fn new_repo_error(err: NewRepoError) -> AppError {
    match err {
        NewRepoError::InvalidName => AppError::invalid_simple(
            "El nombre no es válido: hasta 100 caracteres, sin barras ni dos puntos, y sin empezar por punto o guion.",
        ),
        NewRepoError::ParentMissing => {
            AppError::invalid_simple("La carpeta donde crear el proyecto no existe.")
        }
        NewRepoError::InsideRepository(root) => AppError::invalid_simple(format!(
            "Esa carpeta pertenece al repositorio {}. Elige otra que no esté dentro de un repositorio.",
            root.display()
        )),
        NewRepoError::NotEmpty(path) => AppError::invalid_simple(format!(
            "{} ya existe y tiene contenido. Elige otro nombre u otra carpeta.",
            path.display()
        )),
        NewRepoError::Io(err) => {
            AppError::other(format!("No se pudo crear el proyecto: {err}."))
        }
        NewRepoError::Git(detail) => {
            AppError::other(format!("Git no pudo crear el repositorio.\n{detail}"))
        }
    }
}

fn source_error(err: WorkspaceError) -> AppError {
    match err {
        WorkspaceError::NotARepository(_) => {
            AppError::invalid_simple("La carpeta seleccionada no es un repositorio git.")
        }
        WorkspaceError::NoCommits => {
            AppError::invalid_simple("El repositorio no tiene ningún commit.")
        }
        other => AppError::from_workspace(&other),
    }
}

fn create_temp_file(dir: &Path, name: &str) -> Result<(File, PathBuf), AppError> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    for _ in 0..100 {
        let number = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), number));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(file) => {
                file.set_permissions(fs::Permissions::from_mode(0o600))
                    .map_err(|err| {
                        AppError::other(format!(
                            "No se pudo ajustar el permiso del archivo temporal: {err}."
                        ))
                    })?;
                return Ok((file, path));
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(AppError::other(format!(
                    "No se pudo crear un archivo temporal en {}: {err}.",
                    dir.display()
                )))
            }
        }
    }
    Err(AppError::other(format!(
        "No se pudo crear un archivo temporal único en {}.",
        dir.display()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use harness_core::Models;
    use serde_json::json;
    use tempfile::tempdir;
    use tokio::sync::Barrier;

    use crate::commands;
    use crate::error::ErrorCode;
    use crate::test_support::{commit_all, git_ok, init_repo, snapshot_repo, write_file, TestEnv};

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[tokio::test]
    async fn alta_valida_guarda_proyecto_sin_tocar_repo_ni_dejar_temporales() {
        let env = TestEnv::new();
        let before = snapshot_repo(&env.repo);
        let store = ProjectStore::new(&env.root);
        let result = store.add(env.repo.to_str().unwrap()).await.unwrap();
        assert!(!result.existing);
        let project = result.project;
        assert_eq!(project.name, "repo");
        assert_eq!(project.config.repo, fs::canonicalize(&env.repo).unwrap());
        assert_eq!(project.config.base_branch, "main");
        assert!(project.config.setup.is_empty());
        assert!(project.config.checks.is_empty());
        assert!(project.config.documents.is_empty());
        assert!(project.config.document_exclusions.is_empty());
        assert_eq!(
            project.config.check_timeout_secs,
            DEFAULT_CHECK_TIMEOUT_SECS
        );
        assert_eq!(project.models, Models::default());
        assert!(harness_core::is_valid_id(&project.id));

        assert_eq!(store.list().unwrap(), vec![project.clone()]);
        assert_eq!(
            ProjectStore::new(&env.root).list().unwrap(),
            vec![project.clone()]
        );
        assert_eq!(snapshot_repo(&env.repo), before);

        assert_eq!(mode(&env.root), 0o700);
        assert_eq!(mode(store.path()), 0o600);
        let names: Vec<String> = fs::read_dir(&env.root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["projects.json".to_owned()]);
    }

    #[tokio::test]
    async fn subcarpeta_usa_la_raiz_y_repetido_devuelve_el_existente() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let sub = env.repo.join("src").join("subcarpeta");
        fs::create_dir_all(&sub).unwrap();
        let first = store.add(sub.to_str().unwrap()).await.unwrap();
        assert!(!first.existing);
        assert_eq!(
            first.project.config.repo,
            fs::canonicalize(&env.repo).unwrap()
        );
        let again = store.add(env.repo.to_str().unwrap()).await.unwrap();
        assert!(again.existing);
        assert_eq!(again.project, first.project);
        let again_sub = store.add(sub.to_str().unwrap()).await.unwrap();
        assert!(again_sub.existing);
        assert_eq!(again_sub.project, first.project);
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn alta_rechaza_sin_repositorio_sin_commits_y_sin_ramas() {
        let store = ProjectStore::new(tempdir().unwrap().path().join("datos"));

        let plain = tempdir().unwrap();
        let err = store.add(plain.path().to_str().unwrap()).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(err.message.to_lowercase().contains("repositorio"));

        let missing = plain.path().join("no-existe");
        let err = store.add(missing.to_str().unwrap()).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);

        let no_commits = tempdir().unwrap();
        init_repo(no_commits.path(), "main");
        let err = store
            .add(no_commits.path().to_str().unwrap())
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(err.message.to_lowercase().contains("commit"));

        let no_branches = tempdir().unwrap();
        init_repo(no_branches.path(), "main");
        write_file(no_branches.path(), "a.txt", "hola\n");
        commit_all(no_branches.path(), "inicial");
        git_ok(no_branches.path(), &["checkout", "--detach", "-q"]);
        git_ok(no_branches.path(), &["branch", "-D", "-q", "main"]);
        let err = store
            .add(no_branches.path().to_str().unwrap())
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(err.message.to_lowercase().contains("rama"));
    }

    #[tokio::test]
    async fn dos_altas_simultaneas_del_mismo_repositorio_dejan_un_proyecto() {
        let env = TestEnv::new();
        let store = Arc::new(ProjectStore::new(&env.root));
        let barrier = Arc::new(Barrier::new(2));
        let path = env.repo.to_str().unwrap().to_owned();
        let mut handles = Vec::new();
        for _ in 0..2 {
            let store = store.clone();
            let barrier = barrier.clone();
            let path = path.clone();
            handles.push(tokio::spawn(async move {
                barrier.wait().await;
                store.add(&path).await
            }));
        }
        let mut handles = handles.into_iter();
        let first = handles.next().unwrap().await.unwrap().unwrap();
        let second = handles.next().unwrap().await.unwrap().unwrap();
        assert_ne!(first.existing, second.existing);
        assert_eq!(first.project, second.project);
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn projects_json_danado_no_se_sobrescribe_y_el_error_lleva_la_ruta() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let path = store.path().to_path_buf();
        fs::write(&path, b"{roto").unwrap();

        let err = store.list().unwrap_err();
        assert_eq!(err.code, ErrorCode::Other);
        assert!(
            err.message.contains(&*path.to_string_lossy()),
            "{}",
            err.message
        );

        let err = store.add(env.repo.to_str().unwrap()).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Other);
        assert!(
            err.message.contains(&*path.to_string_lossy()),
            "{}",
            err.message
        );

        let err = store.remove("20261224-101112-ffff").unwrap_err();
        assert!(
            err.message.contains(&*path.to_string_lossy()),
            "{}",
            err.message
        );

        assert_eq!(fs::read(&path).unwrap(), b"{roto");
        let names: Vec<String> = fs::read_dir(&env.root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["projects.json".to_owned()]);
    }

    #[tokio::test]
    async fn actualizar_valida_todos_los_campos_y_devuelve_todas_las_claves() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let project = store.add(env.repo.to_str().unwrap()).await.unwrap().project;

        let mut invalid = project.clone();
        invalid.name = "   ".to_owned();
        invalid.config.repo = PathBuf::from("/tmp/otro-repo");
        invalid.config.base_branch = "no-existe".to_owned();
        invalid.config.setup = vec!["   ".to_owned(), " npm ci ".to_owned()];
        invalid.config.checks = vec![
            Check {
                name: " ".to_owned(),
                command: " ".to_owned(),
                fix: None,
            },
            Check {
                name: "tests".to_owned(),
                command: "node --test".to_owned(),
                fix: None,
            },
            Check {
                name: " tests ".to_owned(),
                command: " ".to_owned(),
                fix: None,
            },
        ];
        invalid.config.check_timeout_secs = 9;
        invalid.models.drafter.model = "  ".to_owned();
        invalid.models.reviewer.model = String::new();
        invalid.models.implementer.model = "  ".to_owned();

        let err = store.update(invalid).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        let fields = err.fields.expect("campos");
        let expected: BTreeSet<&str> = [
            "name",
            "baseBranch",
            "setup.0",
            "checks.0.name",
            "checks.0.command",
            "checks.2.name",
            "checks.2.command",
            "checkTimeoutSecs",
            "models.drafter",
            "models.reviewer",
            "models.implementer",
        ]
        .into_iter()
        .collect();
        let actual: BTreeSet<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(actual, expected, "{fields:?}");
        assert!(fields.values().all(|message| !message.trim().is_empty()));
        for role in ["drafter", "reviewer", "implementer"] {
            assert_eq!(
                fields.get(&format!("models.{role}")).map(String::as_str),
                Some("Elige un modelo.")
            );
        }
        assert_eq!(store.get(&project.id).unwrap(), project);

        let mut valid = project.clone();
        valid.name = "  Nuevo nombre  ".to_owned();
        valid.config.repo = PathBuf::from("/tmp/otro-repo");
        valid.config.base_branch = " main ".to_owned();
        valid.config.setup = vec!["  npm ci  ".to_owned()];
        valid.config.checks = vec![Check {
            name: " tests ".to_owned(),
            command: " node --test ".to_owned(),
            fix: None,
        }];
        valid.config.check_timeout_secs = 14400;
        valid.models.drafter.model = "  modelo-d  ".to_owned();
        valid.models.reviewer.model = " modelo-r ".to_owned();
        valid.models.implementer.model = " modelo-i ".to_owned();
        let updated = store.update(valid).await.unwrap();
        assert_eq!(updated.id, project.id);
        assert_eq!(updated.name, "Nuevo nombre");
        assert_eq!(updated.config.repo, project.config.repo);
        assert_eq!(updated.config.base_branch, "main");
        assert_eq!(updated.config.setup, vec!["npm ci"]);
        assert_eq!(
            updated.config.checks,
            vec![Check {
                name: "tests".to_owned(),
                command: "node --test".to_owned(),
                fix: None,
            }]
        );
        assert_eq!(updated.config.check_timeout_secs, 14400);
        assert_eq!(updated.models.drafter.model, "modelo-d");
        assert_eq!(updated.models.reviewer.model, "modelo-r");
        assert_eq!(updated.models.implementer.model, "modelo-i");
        assert_eq!(store.list().unwrap(), vec![updated.clone()]);

        let mut too_big = updated.clone();
        too_big.config.check_timeout_secs = 14401;
        let err = store.update(too_big).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(err.fields.unwrap().contains_key("checkTimeoutSecs"));

        let mut no_checks = updated.clone();
        no_checks.config.checks.clear();
        no_checks.config.check_timeout_secs = 10;
        let saved = store.update(no_checks).await.unwrap();
        assert!(saved.config.checks.is_empty());
        assert_eq!(saved.config.check_timeout_secs, 10);
    }

    #[tokio::test]
    async fn la_orden_de_arreglo_se_recorta_se_omite_vacia_y_va_en_una_linea() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let mut project = store.add(env.repo.to_str().unwrap()).await.unwrap().project;
        let check = |name: &str, fix: &str| Check {
            name: name.to_owned(),
            command: "true".to_owned(),
            fix: Some(fix.to_owned()),
        };

        project.config.checks = vec![check("formato", "  cargo fmt --all  "), check("tests", " ")];
        let saved = store.update(project.clone()).await.unwrap();
        assert_eq!(
            saved.config.checks[0].fix.as_deref(),
            Some("cargo fmt --all")
        );
        assert_eq!(saved.config.checks[1].fix, None);
        assert_eq!(store.get(&project.id).unwrap(), saved);

        project.config.checks = vec![check("formato", "una\notra")];
        let err = store.update(project).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(
            err.fields.unwrap().keys().collect::<Vec<_>>(),
            vec!["checks.0.fix"]
        );
    }

    #[tokio::test]
    async fn actualizar_id_inexistente_es_not_found_y_rama_inexistente_es_invalid() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let project = store.add(env.repo.to_str().unwrap()).await.unwrap().project;

        let mut missing = project.clone();
        missing.id = "20261224-101112-ffff".to_owned();
        assert_eq!(
            store.update(missing).await.unwrap_err().code,
            ErrorCode::NotFound
        );

        let mut bad_branch = project.clone();
        bad_branch.config.base_branch = "rama-que-no-existe".to_owned();
        let err = store.update(bad_branch).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        let fields = err.fields.unwrap();
        assert_eq!(fields.len(), 1);
        assert!(fields.contains_key("baseBranch"));
    }

    #[tokio::test]
    async fn lista_por_nombre_y_consulta_ramas_locales_y_activa() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let zeta = env.tmp_path().join("zeta");
        init_repo(&zeta, "main");
        write_file(&zeta, "a.txt", "zeta\n");
        commit_all(&zeta, "inicial");
        let alfa = env.tmp_path().join("alfa");
        init_repo(&alfa, "main");
        write_file(&alfa, "a.txt", "alfa\n");
        commit_all(&alfa, "inicial");
        git_ok(&alfa, &["branch", "rama-b"]);

        let zeta_project = store.add(zeta.to_str().unwrap()).await.unwrap().project;
        let alfa_project = store.add(alfa.to_str().unwrap()).await.unwrap().project;
        let names: Vec<String> = store
            .list()
            .unwrap()
            .into_iter()
            .map(|project| project.name)
            .collect();
        assert_eq!(names, vec!["alfa".to_owned(), "zeta".to_owned()]);

        let branches = store.branches(&alfa_project.id).await.unwrap();
        assert_eq!(
            branches,
            ProjectBranches {
                branches: vec!["main".to_owned(), "rama-b".to_owned()],
                current: Some("main".to_owned()),
            }
        );
        assert_eq!(
            serde_json::to_value(&branches).unwrap(),
            json!({"branches":["main","rama-b"],"current":"main"})
        );

        git_ok(&alfa, &["checkout", "--detach", "-q"]);
        let detached = store.branches(&alfa_project.id).await.unwrap();
        assert_eq!(detached.current, None);

        assert_eq!(
            store.branches(&zeta_project.id).await.unwrap().branches,
            vec!["main".to_owned()]
        );
        assert_eq!(
            store
                .branches("20261224-101112-ffff")
                .await
                .unwrap_err()
                .code,
            ErrorCode::NotFound
        );
    }

    #[tokio::test]
    async fn suggest_commands_propone_manifiestos_sin_tocar_repo_ni_projects_json() {
        let env = TestEnv::with_extra(&[
            (
                "package.json",
                r#"{"scripts":{"lint":"eslint .","test":"node --test"}}"#,
            ),
            ("package-lock.json", "{}"),
            ("Cargo.toml", "[package]\nname = \"demo\"\n"),
        ]);
        let before_repo = snapshot_repo(&env.repo);
        let project = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap()
            .project;
        let projects_path = ProjectStore::new(&env.root).path().to_path_buf();
        let before_projects = fs::read(&projects_path).unwrap();

        let suggestion = commands::suggest_commands(&env.manager, &project.id)
            .await
            .unwrap();
        assert_eq!(
            suggestion,
            CommandSuggestion {
                setup: vec!["npm ci".to_owned()],
                checks: vec![
                    Check {
                        name: "lint".to_owned(),
                        command: "npm run lint".to_owned(),
                        fix: None,
                    },
                    Check {
                        name: "test".to_owned(),
                        command: "npm run test".to_owned(),
                        fix: None,
                    },
                    Check {
                        name: "tests".to_owned(),
                        command: "cargo test".to_owned(),
                        fix: None,
                    },
                ],
            }
        );
        assert_eq!(snapshot_repo(&env.repo), before_repo);
        assert_eq!(fs::read(&projects_path).unwrap(), before_projects);
    }

    #[tokio::test]
    async fn suggest_commands_sin_manifiestos_devuelve_listas_vacias() {
        let env = TestEnv::new();
        let project = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap()
            .project;
        let suggestion = commands::suggest_commands(&env.manager, &project.id)
            .await
            .unwrap();
        assert_eq!(
            suggestion,
            CommandSuggestion {
                setup: Vec::new(),
                checks: Vec::new(),
            }
        );
    }

    #[tokio::test]
    async fn suggest_commands_usa_la_rama_guardada_y_no_la_activa_ni_cambios_sin_confirmar() {
        let env = TestEnv::new();
        write_file(
            &env.repo,
            "package.json",
            r#"{"scripts":{"test":"node --test"}}"#,
        );
        commit_all(&env.repo, "manifiesto en main");
        let project = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap()
            .project;
        assert_eq!(project.config.base_branch, "main");

        git_ok(&env.repo, &["checkout", "-q", "-b", "otra"]);
        write_file(
            &env.repo,
            "package.json",
            r#"{"scripts":{"lint":"eslint .","test":"node --test"}}"#,
        );
        write_file(&env.repo, "Cargo.toml", "[package]\nname = \"otra\"\n");
        commit_all(&env.repo, "rama otra");
        write_file(
            &env.repo,
            "package.json",
            r#"{"scripts":{"check":"comprobacion-sucia","test":"node --test"}}"#,
        );
        let before_repo = snapshot_repo(&env.repo);
        let projects_path = ProjectStore::new(&env.root).path().to_path_buf();
        let before_projects = fs::read(&projects_path).unwrap();

        let suggestion = commands::suggest_commands(&env.manager, &project.id)
            .await
            .unwrap();
        assert_eq!(
            suggestion,
            CommandSuggestion {
                setup: Vec::new(),
                checks: vec![Check {
                    name: "test".to_owned(),
                    command: "npm run test".to_owned(),
                    fix: None,
                }],
            }
        );
        assert_eq!(snapshot_repo(&env.repo), before_repo);
        assert_eq!(fs::read(&projects_path).unwrap(), before_projects);
        assert_eq!(
            git_ok(&env.repo, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
            "otra"
        );
        assert_eq!(
            fs::read_to_string(env.repo.join("package.json")).unwrap(),
            r#"{"scripts":{"check":"comprobacion-sucia","test":"node --test"}}"#
        );
    }

    #[tokio::test]
    async fn suggest_commands_errores_como_project_branches() {
        let env = TestEnv::new();
        commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap();
        let err = commands::suggest_commands(&env.manager, "20261224-101112-ffff")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);

        let env_deleted = TestEnv::new();
        let project_deleted =
            commands::add_project(&env_deleted.manager, env_deleted.repo.to_str().unwrap())
                .await
                .unwrap()
                .project;
        fs::remove_dir_all(&env_deleted.repo).unwrap();
        let branches_err = commands::project_branches(&env_deleted.manager, &project_deleted.id)
            .await
            .unwrap_err();
        let suggest_err = commands::suggest_commands(&env_deleted.manager, &project_deleted.id)
            .await
            .unwrap_err();
        assert_eq!(suggest_err, branches_err);
        assert!(suggest_err.message.contains("repositorio"));

        let env_branch = TestEnv::new();
        git_ok(&env_branch.repo, &["checkout", "-q", "-b", "rama-guardada"]);
        let project_branch =
            commands::add_project(&env_branch.manager, env_branch.repo.to_str().unwrap())
                .await
                .unwrap()
                .project;
        assert_eq!(project_branch.config.base_branch, "rama-guardada");
        git_ok(&env_branch.repo, &["checkout", "-q", "main"]);
        git_ok(&env_branch.repo, &["branch", "-D", "rama-guardada"]);
        let err = commands::suggest_commands(&env_branch.manager, &project_branch.id)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Other);
        assert_eq!(
            err.message,
            AppError::from_workspace(&WorkspaceError::BranchNotFound("rama-guardada".to_owned()))
                .message
        );
        assert_eq!(err.message, "No existe la rama «rama-guardada».");
    }
    #[tokio::test]
    async fn actualizar_valida_carpetas_y_exclusiones_de_documentos() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let project = store.add(env.repo.to_str().unwrap()).await.unwrap().project;
        let docs = env.tmp_path().join("docs");
        fs::create_dir_all(&docs).unwrap();
        write_file(&docs, "guia.md", "# Guía\n\nContenido.\n");
        let file = env.tmp_path().join("archivo.txt");
        fs::write(&file, "x").unwrap();
        let link = env.tmp_path().join("enlace-docs");
        std::os::unix::fs::symlink(&docs, &link).unwrap();

        let mut invalid = project.clone();
        invalid.config.documents = vec![
            PathBuf::from(""),
            PathBuf::from("relativa"),
            env.tmp_path().join("no-existe"),
            file,
            docs.clone(),
            link,
        ];
        invalid.config.document_exclusions = vec![
            String::new(),
            "../fuera".to_owned(),
            "./privado/".to_owned(),
            "/abs".to_owned(),
            "a/../b".to_owned(),
            "privado2".to_owned(),
        ];
        let err = store.update(invalid).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        let fields = err.fields.expect("campos");
        for index in [0, 1, 2, 3] {
            assert_eq!(
                fields
                    .get(&format!("documents.{index}"))
                    .map(String::as_str),
                Some("La carpeta no existe."),
                "{fields:?}"
            );
        }
        assert_eq!(
            fields.get("documents.5").map(String::as_str),
            Some("Esta carpeta ya está en la lista.")
        );
        for index in [0, 1, 3, 4] {
            assert_eq!(
                fields
                    .get(&format!("documentExclusions.{index}"))
                    .map(String::as_str),
                Some("Escribe una ruta relativa a la carpeta de documentos."),
                "{fields:?}"
            );
        }
        assert_eq!(fields.len(), 9, "{fields:?}");
        assert_eq!(store.get(&project.id).unwrap(), project);

        let mut valid = project.clone();
        valid.config.documents = vec![docs.clone()];
        valid.config.document_exclusions = vec!["./privado/".to_owned(), "privado2".to_owned()];
        let updated = store.update(valid).await.unwrap();
        assert_eq!(
            updated.config.documents,
            vec![fs::canonicalize(&docs).unwrap()]
        );
        assert_eq!(updated.config.document_exclusions, ["privado", "privado2"]);
        assert_eq!(store.get(&project.id).unwrap(), updated);

        let mut keep = updated.clone();
        keep.name = "Otro".to_owned();
        let kept = store.update(keep).await.unwrap();
        assert_eq!(kept.config.documents, updated.config.documents);
        assert_eq!(
            kept.config.document_exclusions,
            updated.config.document_exclusions
        );
    }

    #[tokio::test]
    async fn carpeta_guardada_que_desaparece_no_impide_guardar_otro_campo() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let project = store.add(env.repo.to_str().unwrap()).await.unwrap().project;
        let docs = env.tmp_path().join("docs");
        fs::create_dir_all(&docs).unwrap();
        write_file(&docs, "guia.md", "Contenido.\n");
        let mut with_docs = project.clone();
        with_docs.config.documents = vec![docs.clone()];
        let saved = store.update(with_docs).await.unwrap();
        let canonical = fs::canonicalize(&docs).unwrap();
        assert_eq!(saved.config.documents, vec![canonical.clone()]);
        fs::remove_dir_all(&docs).unwrap();

        let mut renamed = saved.clone();
        renamed.name = "Sin documentos".to_owned();
        let updated = store.update(renamed).await.unwrap();
        assert_eq!(updated.name, "Sin documentos");
        assert_eq!(updated.config.documents, vec![canonical.clone()]);
        assert_eq!(store.get(&project.id).unwrap(), updated);

        let new_docs = env.tmp_path().join("nuevos");
        fs::create_dir_all(&new_docs).unwrap();
        let mut added = saved.clone();
        added.config.documents.push(new_docs.clone());
        let updated = store.update(added).await.unwrap();
        assert_eq!(
            updated.config.documents,
            vec![canonical, fs::canonicalize(&new_docs).unwrap()]
        );

        let mut missing = saved.clone();
        missing.config.documents = vec![env.tmp_path().join("no-existe")];
        let err = store.update(missing).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(
            err.fields.unwrap().get("documents.0").map(String::as_str),
            Some("La carpeta no existe.")
        );
    }

    #[tokio::test]
    async fn check_documents_cuenta_legibles_avisa_y_no_guarda_ni_llama_agentes() {
        let env = TestEnv::new();
        let docs = env.tmp_path().join("docs");
        fs::create_dir_all(&docs).unwrap();
        write_file(&docs, "guia.md", "# Guía\n\nContenido sobre ajustes.\n");
        let missing = env.tmp_path().join("no-existe");
        let report = commands::check_documents(
            &env.manager,
            vec![
                docs.to_string_lossy().into_owned(),
                missing.to_string_lossy().into_owned(),
            ],
            vec!["privado".to_owned()],
        )
        .await
        .unwrap();
        assert_eq!(report.files, 1);
        assert_eq!(report.unmatched_exclusions, vec!["privado"]);
        assert_eq!(report.unreadable.len(), 1);
        assert_eq!(report.unreadable[0].path, missing.to_string_lossy());
        assert_eq!(
            report.unreadable[0].reason,
            harness_core::UnreadableReason::MissingFolder
        );
        assert!(env.runner.requests().is_empty());
        assert!(commands::list_projects(&env.manager)
            .await
            .unwrap()
            .is_empty());

        let err = commands::check_documents(
            &env.manager,
            vec![docs.to_string_lossy().into_owned()],
            vec!["../fuera".to_owned()],
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(
            err.fields
                .unwrap()
                .get("documentExclusions.0")
                .map(String::as_str),
            Some("Escribe una ruta relativa a la carpeta de documentos.")
        );
    }

    #[tokio::test]
    async fn update_valida_el_refuerzo_y_el_limite_de_tokens() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let project = store.add(env.repo.to_str().unwrap()).await.unwrap().project;

        let mut invalid = project.clone();
        invalid.models.escalation = Some(invalid.models.implementer.clone());
        invalid.config.token_limit = Some(9_999);
        let err = store.update(invalid.clone()).await.unwrap_err();
        let fields = err.fields.unwrap();
        assert_eq!(
            fields["models.escalation"],
            "Elige un modelo distinto del que implementa, o el mismo con otro esfuerzo."
        );
        assert_eq!(
            fields["tokenLimit"],
            "Escribe un número entre 10 000 y 1 000 000 000."
        );

        invalid.models.escalation.as_mut().unwrap().model = "  ".to_owned();
        invalid.config.token_limit = Some(1_000_000_001);
        let fields = store.update(invalid).await.unwrap_err().fields.unwrap();
        assert_eq!(fields["models.escalation"], "Elige un modelo.");
        assert!(fields.contains_key("tokenLimit"));

        let mut valid = project;
        let mut escalation = valid.models.drafter.clone();
        escalation.model = " fuerte ".to_owned();
        valid.models.escalation = Some(escalation);
        valid.config.token_limit = Some(10_000);
        let updated = store.update(valid).await.unwrap();
        assert_eq!(updated.models.escalation.unwrap().model, "fuerte");
        assert_eq!(updated.config.token_limit, Some(10_000));
    }

    #[tokio::test]
    async fn esfuerzos_se_validan_normalizan_y_refuerzo_admite_otro_esfuerzo() {
        let env = TestEnv::new();
        let store = ProjectStore::new(&env.root);
        let project = store.add(env.repo.to_str().unwrap()).await.unwrap().project;

        let mut invalid = project.clone();
        invalid.models.drafter.effort = Some("  --alto".to_owned());
        invalid.models.reviewer.effort = Some("ALTO".to_owned());
        invalid.models.implementer.effort = Some("a".repeat(33));
        let err = store.update(invalid).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        let fields = err.fields.expect("campos");
        for role in ["drafter", "reviewer", "implementer"] {
            assert_eq!(
                fields.get(&format!("models.{role}")).map(String::as_str),
                Some("Elige otro esfuerzo."),
                "{fields:?}"
            );
        }
        assert_eq!(fields.len(), 3);

        let mut valid = project.clone();
        valid.models.drafter.effort = Some(" high ".to_owned());
        valid.models.reviewer.effort = Some("   ".to_owned());
        valid.models.implementer.effort = Some("low".to_owned());
        let mut escalation = valid.models.implementer.clone();
        escalation.effort = Some("high".to_owned());
        valid.models.escalation = Some(escalation.clone());
        let saved = store.update(valid).await.unwrap();
        assert_eq!(saved.models.drafter.effort.as_deref(), Some("high"));
        assert_eq!(saved.models.reviewer.effort, None);
        assert_eq!(saved.models.escalation, Some(escalation.clone()));
        assert_eq!(
            saved.models.effective_escalation(&saved.models.implementer),
            Some(&escalation)
        );
        assert_eq!(
            serde_json::to_value(&saved).unwrap()["models"]["reviewer"],
            json!({"cli": "claude", "model": "claude-opus-5-6"})
        );

        let mut same = saved.clone();
        same.models.escalation = Some(saved.models.implementer.clone());
        let err = store.update(same).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(
            err.fields.unwrap()["models.escalation"],
            "Elige un modelo distinto del que implementa, o el mismo con otro esfuerzo."
        );
    }

    #[test]
    fn projects_json_antiguo_sin_esfuerzo_se_lee_y_se_guarda_sin_el_campo() {
        let root = tempdir().unwrap();
        let store = ProjectStore::new(root.path());
        let literal = r#"[
            {
                "id": "20261224-101112-a1b2",
                "name": "Viejo",
                "config": {
                    "repo": "/tmp/proyecto",
                    "baseBranch": "main",
                    "setup": [],
                    "checks": [],
                    "checkTimeoutSecs": 1800
                },
                "models": {
                    "drafter": {"cli": "claude", "model": "d"},
                    "reviewer": {"cli": "claude", "model": "r"},
                    "implementer": {"cli": "opencode", "model": "i"}
                }
            }
        ]"#;
        fs::write(store.path(), literal).unwrap();
        let projects = store.list().unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].models.drafter.effort, None);
        assert_eq!(projects[0].models.reviewer.effort, None);
        assert_eq!(projects[0].models.implementer.effort, None);
        let saved = serde_json::to_string(&projects[0]).unwrap();
        assert!(!saved.contains("effort"));
    }
}
