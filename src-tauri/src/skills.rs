//! Skills del proyecto: copias guardadas, skills propias y elección para ejecutar.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use harness_core::{Role, RunSkill};
use harness_skills::{discover, read, Origin, SkillInfo, SkillRoots, Snapshot};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::projects::{Project, ProjectStore};

const MAX_ROLE_CHARS: usize = 300_000;
const MAX_NAME_CHARS: usize = 100;
const MAX_DESCRIPTION_CHARS: usize = 2000;
const MAX_INSTRUCTIONS_BYTES: usize = 64 * 1024;
const MAX_DOC_DEPTH: usize = 4;
const MAX_ENTRIES: usize = 2000;
const OWN_FOLDER_ERROR: &str = "La carpeta no contiene un archivo SKILL.md.";
const NO_ROLE_ERROR: &str = "Elige al menos una función.";
const SKILL_PROBLEM_ERROR: &str = "Esta skill no se puede usar.";
const DOCS_TOO_LARGE_ERROR: &str = "Los documentos de esta skill ocupan demasiado para incluirlos.";
const ROLE_LIMIT_ERROR: &str =
    "Las skills de esta función ocupan demasiado. Quita alguna o no incluyas sus documentos.";
const STALE_ERROR: &str = "La skill ha cambiado mientras la mirabas. Vuelve a abrirla.";
const INVALID_HASH_ERROR: &str = "La versión de la skill no es válida.";
const INVALID_OWN_ID_ERROR: &str = "La skill propia indicada no es válida.";
const OWN_SYMLINK_ERROR: &str = "No se puede editar ni borrar una skill propia que es un enlace.";

/// Skill activada en un proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub origin: Origin,
    pub hash: String,
    pub roles: Vec<Role>,
    pub include_documents: bool,
    pub instructions_chars: usize,
    pub documents_chars: usize,
}

impl ActiveSkill {
    fn chars(&self) -> usize {
        self.instructions_chars
            .saturating_add(if self.include_documents {
                self.documents_chars
            } else {
                0
            })
    }
}

/// Estado de la copia activa respecto al original.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillStatus {
    Current,
    Changed,
    Missing,
}

/// Skill activa con el estado de su original.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub origin: Origin,
    pub hash: String,
    pub roles: Vec<Role>,
    pub include_documents: bool,
    pub instructions_chars: usize,
    pub documents_chars: usize,
    pub status: SkillStatus,
}

impl ProjectSkill {
    fn from_active(active: &ActiveSkill, status: SkillStatus) -> Self {
        Self {
            id: active.id.clone(),
            name: active.name.clone(),
            description: active.description.clone(),
            origin: active.origin.clone(),
            hash: active.hash.clone(),
            roles: active.roles.clone(),
            include_documents: active.include_documents,
            instructions_chars: active.instructions_chars,
            documents_chars: active.documents_chars,
            status,
        }
    }
}

/// Skills disponibles y activas de un proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSkills {
    pub available: Vec<SkillInfo>,
    pub active: Vec<ProjectSkill>,
}

/// Versión que se quiere leer de una skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillReadVersion {
    Available,
    Active,
}

fn roots(data_root: &Path, home: &Path, repo: &Path) -> SkillRoots {
    SkillRoots {
        home: home.to_path_buf(),
        repo: repo.to_path_buf(),
        own: data_root.join("own-skills"),
    }
}

async fn blocking<T, F>(work: F) -> Result<T, AppError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, AppError> + Send + 'static,
{
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(err) => Err(AppError::other(format!(
            "No se pudo completar la operación con las skills: {err}."
        ))),
    }
}

fn io_error(context: &str, err: io::Error) -> AppError {
    AppError::other(format!("{context}: {err}."))
}

fn ensure_private_dir(path: &Path) -> Result<(), AppError> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(path).map_err(|err| {
        io_error(
            &format!("No se pudo crear la carpeta {}", path.display()),
            err,
        )
    })?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|err| {
        io_error(
            &format!("No se pudieron ajustar los permisos de {}", path.display()),
            err,
        )
    })
}

fn write_atomic(dir: &Path, name: &str, data: &[u8]) -> Result<(), AppError> {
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
            Ok(mut file) => {
                file.set_permissions(fs::Permissions::from_mode(0o600))
                    .map_err(|err| {
                        io_error("No se pudo ajustar el permiso del archivo temporal", err)
                    })?;
                let written = file.write_all(data).and_then(|_| file.sync_all());
                if let Err(err) = written {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(io_error("No se pudo escribir el archivo temporal", err));
                }
                drop(file);
                if let Err(err) = fs::rename(&path, dir.join(name)) {
                    let _ = fs::remove_file(&path);
                    return Err(io_error(
                        &format!("No se pudo guardar {}", dir.join(name).display()),
                        err,
                    ));
                }
                return Ok(());
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(io_error(
                    &format!("No se pudo crear un archivo temporal en {}", dir.display()),
                    err,
                ))
            }
        }
    }
    Err(AppError::other(format!(
        "No se pudo crear un archivo temporal único en {}.",
        dir.display()
    )))
}

fn create_temp_dir(parent: &Path, prefix: &str) -> Result<PathBuf, AppError> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    for _ in 0..100 {
        let number = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".{prefix}.{}.{}.tmp", std::process::id(), number));
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        match builder.create(&path) {
            Ok(()) => {
                fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).map_err(|err| {
                    io_error(
                        &format!("No se pudieron ajustar los permisos de {}", path.display()),
                        err,
                    )
                })?;
                return Ok(path);
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(io_error(
                    &format!(
                        "No se pudo crear una carpeta temporal en {}",
                        parent.display()
                    ),
                    err,
                ))
            }
        }
    }
    Err(AppError::other(format!(
        "No se pudo crear una carpeta temporal única en {}.",
        parent.display()
    )))
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn copy_error(name: &str) -> AppError {
    AppError::other(format!(
        "No se pudo leer la copia guardada de «{name}». Vuelve a activarla."
    ))
}

fn load_copy(data_root: &Path, active: &ActiveSkill) -> Result<Snapshot, AppError> {
    let invalid = || copy_error(&active.name);
    if !valid_hash(&active.hash) {
        return Err(invalid());
    }
    let path = data_root
        .join("skills")
        .join(format!("{}.json", active.hash));
    let bytes = fs::read(path).map_err(|_| invalid())?;
    let snapshot: Snapshot = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if snapshot.hash() != active.hash {
        return Err(invalid());
    }
    Ok(snapshot)
}

fn write_copy(data_root: &Path, snapshot: &Snapshot) -> Result<(), AppError> {
    let hash = snapshot.hash();
    if !valid_hash(&hash) {
        return Err(AppError::other("El hash de la skill no es válido."));
    }
    let dir = data_root.join("skills");
    ensure_private_dir(&dir)?;
    let mut data = serde_json::to_vec_pretty(snapshot).map_err(|err| {
        AppError::other(format!("No se pudo preparar la copia de la skill: {err}."))
    })?;
    data.push(b'\n');
    write_atomic(&dir, &format!("{hash}.json"), &data)
}

fn statuses_for(discovered: &[SkillInfo], active: &[ActiveSkill]) -> Vec<ProjectSkill> {
    let by_id: HashMap<&str, &SkillInfo> = discovered
        .iter()
        .map(|info| (info.id.as_str(), info))
        .collect();
    active
        .iter()
        .map(|skill| {
            let status = match by_id.get(skill.id.as_str()) {
                Some(info) if info.hash == skill.hash => SkillStatus::Current,
                Some(_) => SkillStatus::Changed,
                None => SkillStatus::Missing,
            };
            ProjectSkill::from_active(skill, status)
        })
        .collect()
}

fn project_skills_blocking(
    data_root: &Path,
    home: &Path,
    project: &Project,
) -> Result<ProjectSkills, AppError> {
    let roots = roots(data_root, home, &project.config.repo);
    let available = discover(&roots);
    let active = statuses_for(&available, &project.skills);
    Ok(ProjectSkills { available, active })
}

/// Lista las skills disponibles y activas de un proyecto.
pub async fn project_skills(
    projects: &ProjectStore,
    data_root: &Path,
    home: &Path,
    project_id: &str,
) -> Result<ProjectSkills, AppError> {
    let project = projects.get(project_id)?;
    let data_root = data_root.to_path_buf();
    let home = home.to_path_buf();
    blocking(move || project_skills_blocking(&data_root, &home, &project)).await
}

async fn active_statuses(
    data_root: &Path,
    home: &Path,
    project: &Project,
) -> Result<Vec<ProjectSkill>, AppError> {
    let data_root = data_root.to_path_buf();
    let home = home.to_path_buf();
    let project = project.clone();
    blocking(move || {
        let roots = roots(&data_root, &home, &project.config.repo);
        let available = discover(&roots);
        Ok(statuses_for(&available, &project.skills))
    })
    .await
}

fn own_folder_name(id: &str) -> Option<&str> {
    let folder = id.strip_prefix("own:")?;
    if folder.is_empty()
        || folder.starts_with('.')
        || folder.contains('/')
        || folder.contains('\\')
        || folder.contains("..")
        || folder.contains('\0')
    {
        return None;
    }
    Some(folder)
}

fn resolve_own_id(own_root: &Path, id: &str, reject_symlink: bool) -> Result<PathBuf, AppError> {
    let Some(folder) = own_folder_name(id) else {
        return Err(AppError::invalid_simple(INVALID_OWN_ID_ERROR));
    };
    let dir = own_root.join(folder);
    let meta = match fs::symlink_metadata(&dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(AppError::not_found(
                "No se encontró la skill propia indicada.",
            ))
        }
        Err(err) => return Err(io_error("No se pudo leer la skill propia", err)),
    };
    if meta.file_type().is_symlink() {
        if reject_symlink {
            return Err(AppError::invalid_simple(OWN_SYMLINK_ERROR));
        }
        match fs::metadata(&dir) {
            Ok(target) if target.is_dir() => {}
            _ => {
                return Err(AppError::not_found(
                    "No se encontró la skill propia indicada.",
                ))
            }
        }
    } else if !meta.is_dir() {
        return Err(AppError::not_found(
            "No se encontró la skill propia indicada.",
        ));
    }
    match fs::symlink_metadata(dir.join("SKILL.md")) {
        Ok(skill_md) if skill_md.file_type().is_file() => Ok(dir),
        _ => Err(AppError::not_found(
            "No se encontró la skill propia indicada.",
        )),
    }
}

/// Lee la versión disponible o la copia activa de una skill.
pub async fn read_skill(
    projects: &ProjectStore,
    data_root: &Path,
    home: &Path,
    project_id: &str,
    id: &str,
    version: SkillReadVersion,
) -> Result<Snapshot, AppError> {
    let project = projects.get(project_id)?;
    match version {
        SkillReadVersion::Available => {
            let data_root = data_root.to_path_buf();
            let home = home.to_path_buf();
            let id = id.to_owned();
            blocking(move || {
                let roots = roots(&data_root, &home, &project.config.repo);
                if id.starts_with("own:") {
                    resolve_own_id(&roots.own, &id, false)?;
                }
                read(&roots, &id)
                    .map(|(_, snapshot)| snapshot)
                    .map_err(|_| AppError::not_found("No se encontró la skill indicada."))
            })
            .await
        }
        SkillReadVersion::Active => {
            let active = project
                .skills
                .iter()
                .find(|skill| skill.id == id)
                .cloned()
                .ok_or_else(|| AppError::not_found("La skill no está activa en el proyecto."))?;
            let data_root = data_root.to_path_buf();
            blocking(move || load_copy(&data_root, &active)).await
        }
    }
}

fn unique_roles(roles: Vec<Role>) -> Vec<Role> {
    let mut result = Vec::new();
    for role in roles {
        if !result.contains(&role) {
            result.push(role);
        }
    }
    result
}

fn check_role_limit(current: &[ActiveSkill], candidate: &ActiveSkill) -> Result<(), AppError> {
    for role in &candidate.roles {
        let mut total = candidate.chars();
        for skill in current
            .iter()
            .filter(|skill| skill.id != candidate.id && skill.roles.contains(role))
        {
            total = total.saturating_add(skill.chars());
        }
        if total > MAX_ROLE_CHARS {
            return Err(AppError::invalid_simple(ROLE_LIMIT_ERROR));
        }
    }
    Ok(())
}

/// Activa una skill, actualiza sus funciones o documentos, y guarda una copia.
#[allow(clippy::too_many_arguments)]
pub async fn activate_skill(
    projects: &ProjectStore,
    data_root: &Path,
    home: &Path,
    project_id: &str,
    id: &str,
    hash: &str,
    roles: Vec<Role>,
    include_documents: bool,
) -> Result<Vec<ProjectSkill>, AppError> {
    let roles = unique_roles(roles);
    if roles.is_empty() {
        return Err(AppError::invalid_simple(NO_ROLE_ERROR));
    }
    if !valid_hash(hash) {
        return Err(AppError::invalid_simple(INVALID_HASH_ERROR));
    }
    let project = projects.get(project_id)?;
    let existing = project.skills.iter().find(|skill| skill.id == id).cloned();

    // Si la copia activa está dañada se vuelve al original, que la repone.
    let copy = match existing.filter(|skill| skill.hash == hash) {
        Some(active) => {
            let data_root = data_root.to_path_buf();
            blocking(move || {
                Ok(load_copy(&data_root, &active)
                    .ok()
                    .map(|copy| (active, copy)))
            })
            .await?
        }
        None => None,
    };
    let candidate = if let Some((active, snapshot)) = copy {
        let mut next = active;
        next.name = snapshot.name.clone();
        next.description = snapshot.description.clone();
        next.roles = roles;
        next.include_documents = include_documents;
        next.instructions_chars = snapshot.instructions.chars().count();
        next.documents_chars = snapshot
            .documents
            .iter()
            .map(|document| document.text.chars().count())
            .sum();
        next
    } else {
        let data_root = data_root.to_path_buf();
        let home = home.to_path_buf();
        let repo = project.config.repo.clone();
        let id_owned = id.to_owned();
        let read_root = data_root.clone();
        let (info, snapshot) = blocking(move || -> Result<(SkillInfo, Snapshot), AppError> {
            let roots = roots(&read_root, &home, &repo);
            if id_owned.starts_with("own:") {
                resolve_own_id(&roots.own, &id_owned, false)?;
            }
            read(&roots, &id_owned)
                .map_err(|_| AppError::not_found("No se encontró la skill indicada."))
        })
        .await?;
        if info.hash != hash {
            return Err(AppError::stale(STALE_ERROR));
        }
        if info.problem.is_some() {
            return Err(AppError::invalid_simple(SKILL_PROBLEM_ERROR));
        }
        if include_documents && info.documents_too_large {
            return Err(AppError::invalid_simple(DOCS_TOO_LARGE_ERROR));
        }
        let candidate = ActiveSkill {
            id: info.id.clone(),
            name: info.name.clone(),
            description: info.description.clone(),
            origin: info.origin.clone(),
            hash: info.hash.clone(),
            roles: roles.clone(),
            include_documents,
            instructions_chars: info.instructions_chars,
            documents_chars: info.documents_chars,
        };
        check_role_limit(&project.skills, &candidate)?;
        let data_root = data_root.to_path_buf();
        blocking(move || write_copy(&data_root, &snapshot)).await?;
        candidate
    };

    check_role_limit(&project.skills, &candidate)?;
    let candidate_for_save = candidate.clone();
    let saved = projects.update_skills(project_id, move |project| {
        check_role_limit(&project.skills, &candidate_for_save)?;
        match project
            .skills
            .iter()
            .position(|skill| skill.id == candidate_for_save.id)
        {
            Some(position) => project.skills[position] = candidate_for_save.clone(),
            None => project.skills.push(candidate_for_save.clone()),
        }
        Ok(())
    })?;
    active_statuses(data_root, home, &saved).await
}

/// Quita una skill de la lista activa del proyecto.
pub async fn deactivate_skill(
    projects: &ProjectStore,
    data_root: &Path,
    home: &Path,
    project_id: &str,
    id: &str,
) -> Result<Vec<ProjectSkill>, AppError> {
    let saved = projects.update_skills(project_id, |project| {
        project.skills.retain(|skill| skill.id != id);
        Ok(())
    })?;
    active_statuses(data_root, home, &saved).await
}

fn normalize_newlines(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_owned()
    }
}

fn quote_header_value(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn render_skill_md(name: &str, description: &str, instructions: &str) -> String {
    format!(
        "---\nname: {}\ndescription: {}\n---\n\n{}\n",
        quote_header_value(name),
        quote_header_value(description),
        instructions
    )
}

fn fold_letter(ch: char) -> Option<char> {
    match ch {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' | 'ā' => Some('a'),
        'é' | 'è' | 'ë' | 'ê' | 'ē' => Some('e'),
        'í' | 'ì' | 'ï' | 'î' | 'ī' => Some('i'),
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ō' => Some('o'),
        'ú' | 'ù' | 'ü' | 'û' | 'ū' => Some('u'),
        'ñ' | 'ń' => Some('n'),
        'ç' => Some('c'),
        'ý' | 'ÿ' => Some('y'),
        'ß' => Some('s'),
        'æ' => Some('a'),
        'œ' => Some('o'),
        _ => None,
    }
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in name.chars() {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        let mapped = if lower.is_ascii_alphanumeric() {
            Some(lower)
        } else {
            fold_letter(lower)
        };
        match mapped {
            Some(letter) => {
                if pending_dash && !out.is_empty() {
                    out.push('-');
                }
                pending_dash = false;
                out.push(letter);
            }
            None => {
                if !out.is_empty() {
                    pending_dash = true;
                }
            }
        }
    }
    if out.is_empty() {
        "skill".to_owned()
    } else {
        out
    }
}

fn unique_folder_name(own_root: &Path, slug: &str) -> Result<String, AppError> {
    for index in 1.. {
        let candidate = if index == 1 {
            slug.to_owned()
        } else {
            format!("{slug}-{index}")
        };
        if fs::symlink_metadata(own_root.join(&candidate)).is_err() {
            return Ok(candidate);
        }
    }
    unreachable!()
}

fn validate_own_fields(
    name: &str,
    description: &str,
    instructions: &str,
) -> Result<(String, String, String), AppError> {
    let mut fields = BTreeMap::new();
    let name = name.trim().to_owned();
    if name.is_empty() {
        fields.insert("name".to_owned(), "El nombre es obligatorio.".to_owned());
    } else if name.contains('\n') || name.contains('\r') {
        fields.insert(
            "name".to_owned(),
            "El nombre debe ocupar una sola línea.".to_owned(),
        );
    } else if name.chars().count() > MAX_NAME_CHARS {
        fields.insert(
            "name".to_owned(),
            "El nombre no puede superar los 100 caracteres.".to_owned(),
        );
    }

    let description = normalize_newlines(description).trim().to_owned();
    if description.chars().count() > MAX_DESCRIPTION_CHARS {
        fields.insert(
            "description".to_owned(),
            "La descripción no puede superar los 2000 caracteres.".to_owned(),
        );
    }

    let instructions = normalize_newlines(instructions).trim().to_owned();
    if instructions.is_empty() {
        fields.insert(
            "instructions".to_owned(),
            "Las instrucciones son obligatorias.".to_owned(),
        );
    } else if instructions.len() > MAX_INSTRUCTIONS_BYTES {
        fields.insert(
            "instructions".to_owned(),
            "Las instrucciones no pueden superar los 64 KiB.".to_owned(),
        );
    }

    if !fields.is_empty() {
        return Err(AppError::invalid("Revisa los campos marcados.", fields));
    }
    Ok((name, description, instructions))
}

/// Crea o edita una skill propia.
pub async fn save_own_skill(
    data_root: &Path,
    id: Option<String>,
    name: String,
    description: String,
    instructions: String,
) -> Result<String, AppError> {
    let (name, description, instructions) =
        validate_own_fields(&name, &description, &instructions)?;
    let data_root = data_root.to_path_buf();
    blocking(move || {
        let own_root = data_root.join("own-skills");
        ensure_private_dir(&own_root)?;
        let content = render_skill_md(&name, &description, &instructions);
        // El límite de lectura cuenta también la cabecera.
        if content.len() > MAX_INSTRUCTIONS_BYTES {
            let fields = BTreeMap::from([(
                "instructions".to_owned(),
                "Las instrucciones no pueden superar los 64 KiB.".to_owned(),
            )]);
            return Err(AppError::invalid("Revisa los campos marcados.", fields));
        }
        if let Some(id) = id {
            let folder = resolve_own_id(&own_root, &id, true)?;
            write_atomic(&folder, "SKILL.md", content.as_bytes())?;
            return Ok(id);
        }
        let slug = slugify(&name);
        let final_name = unique_folder_name(&own_root, &slug)?;
        let staging = create_temp_dir(&own_root, "new")?;
        let result = (|| -> Result<String, AppError> {
            write_atomic(&staging, "SKILL.md", content.as_bytes())?;
            let destination = own_root.join(&final_name);
            fs::rename(&staging, &destination).map_err(|err| {
                io_error(
                    &format!(
                        "No se pudo guardar la skill propia en {}",
                        destination.display()
                    ),
                    err,
                )
            })?;
            Ok(format!("own:{final_name}"))
        })();
        let _ = fs::remove_dir_all(&staging);
        result
    })
    .await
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

fn copy_docs(
    source: &Path,
    dest: &Path,
    rel: &str,
    depth: usize,
    entries: &mut usize,
) -> Result<(), AppError> {
    let dir = if rel.is_empty() {
        source.to_path_buf()
    } else {
        source.join(rel)
    };
    let read_dir = fs::read_dir(&dir)
        .map_err(|err| io_error(&format!("No se pudo leer {}", dir.display()), err))?;
    let mut items: Vec<_> = read_dir
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| io_error(&format!("No se pudo leer {}", dir.display()), err))?;
    items.sort_by_key(|entry| entry.file_name());
    for entry in items {
        if *entries >= MAX_ENTRIES {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if rel.is_empty() && name == "SKILL.md" {
            continue;
        }
        *entries += 1;
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let path = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        if name.to_ascii_uppercase().starts_with("LICENSE") {
            continue;
        }
        if meta.is_dir() {
            if depth + 1 >= MAX_DOC_DEPTH {
                continue;
            }
            let child_dest = dest.join(&child_rel);
            ensure_private_dir(&child_dest)?;
            copy_docs(source, dest, &child_rel, depth + 1, entries)?;
        } else if meta.is_file() && is_doc_name(&name) {
            let bytes = fs::read(&path)
                .map_err(|err| io_error(&format!("No se pudo leer {}", path.display()), err))?;
            if std::str::from_utf8(&bytes).is_err() {
                continue;
            }
            let child_dest = dest.join(&child_rel);
            if let Some(parent) = child_dest.parent() {
                ensure_private_dir(parent)?;
            }
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&child_dest)
                .map_err(|err| {
                    io_error(&format!("No se pudo copiar {}", child_dest.display()), err)
                })?;
            file.set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(|err| io_error("No se pudo ajustar el permiso del documento", err))?;
            file.write_all(&bytes).map_err(|err| {
                io_error(&format!("No se pudo copiar {}", child_dest.display()), err)
            })?;
        }
    }
    Ok(())
}

/// Importa una carpeta con `SKILL.md` y sus documentos entregables como skill propia.
pub async fn import_skill(data_root: &Path, path: &str) -> Result<String, AppError> {
    let data_root = data_root.to_path_buf();
    let path = PathBuf::from(path);
    blocking(move || {
        let own_root = data_root.join("own-skills");
        ensure_private_dir(&own_root)?;
        let meta = fs::symlink_metadata(&path)
            .map_err(|_| AppError::invalid_simple("La carpeta indicada no existe."))?;
        if meta.file_type().is_symlink() {
            return Err(AppError::invalid_simple(
                "No se pueden importar enlaces simbólicos.",
            ));
        }
        if !meta.is_dir() {
            return Err(AppError::invalid_simple("La carpeta indicada no existe."));
        }
        let source = fs::canonicalize(&path)
            .map_err(|err| io_error(&format!("No se pudo abrir {}", path.display()), err))?;
        let own_canonical = fs::canonicalize(&own_root)
            .map_err(|err| io_error(&format!("No se pudo abrir {}", own_root.display()), err))?;
        if source == own_canonical
            || source.starts_with(&own_canonical)
            || own_canonical.starts_with(&source)
        {
            return Err(AppError::invalid_simple(
                "No se puede importar la carpeta de skills propias dentro de sí misma.",
            ));
        }
        match fs::symlink_metadata(source.join("SKILL.md")) {
            Ok(skill_md) if skill_md.file_type().is_file() => {}
            _ => return Err(AppError::invalid_simple(OWN_FOLDER_ERROR)),
        }

        let source_name = source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty() && !name.starts_with('.'))
            .unwrap_or_else(|| "skill".to_owned());
        let staging_parent = create_temp_dir(&own_root, "import")?;
        let result = (|| -> Result<String, AppError> {
            let staging = staging_parent.join(&source_name);
            ensure_private_dir(&staging)?;
            let skill_md = fs::read(source.join("SKILL.md"))
                .map_err(|err| io_error("No se pudo leer SKILL.md", err))?;
            write_atomic(&staging, "SKILL.md", &skill_md)?;
            let mut entries = 0usize;
            copy_docs(&source, &staging, "", 0, &mut entries)?;

            let roots = SkillRoots {
                home: staging_parent.join(".home-inexistente"),
                repo: staging_parent.join(".repo-inexistente"),
                own: staging_parent.clone(),
            };
            let id = format!("own:{source_name}");
            let name = read(&roots, &id)
                .map(|(info, _)| info.name)
                .unwrap_or_else(|_| source_name.clone());
            let slug = slugify(&name);
            let final_name = unique_folder_name(&own_root, &slug)?;
            let destination = own_root.join(&final_name);
            fs::rename(&staging, &destination).map_err(|err| {
                io_error(
                    &format!(
                        "No se pudo guardar la skill importada en {}",
                        destination.display()
                    ),
                    err,
                )
            })?;
            Ok(format!("own:{final_name}"))
        })();
        let _ = fs::remove_dir_all(&staging_parent);
        result
    })
    .await
}

/// Borra una skill propia sin tocar los proyectos que la tengan activa.
pub async fn delete_own_skill(data_root: &Path, id: &str) -> Result<(), AppError> {
    let data_root = data_root.to_path_buf();
    let id = id.to_owned();
    blocking(move || {
        let own_root = data_root.join("own-skills");
        let folder = resolve_own_id(&own_root, &id, true)?;
        fs::remove_dir_all(&folder).map_err(|err| {
            io_error(
                &format!("No se pudo borrar la skill propia {}", folder.display()),
                err,
            )
        })
    })
    .await
}

fn prepare_run_skills_blocking(
    data_root: &Path,
    project: &Project,
    selection: Option<Vec<String>>,
) -> Result<Vec<(RunSkill, Snapshot)>, AppError> {
    let chosen: Option<HashSet<&str>> = match &selection {
        None => None,
        Some(ids) => {
            let active_ids: HashSet<&str> = project
                .skills
                .iter()
                .map(|skill| skill.id.as_str())
                .collect();
            for id in ids {
                if !active_ids.contains(id.as_str()) {
                    return Err(AppError::invalid_simple(format!(
                        "La skill «{id}» ya no está activa en el proyecto."
                    )));
                }
            }
            Some(ids.iter().map(String::as_str).collect())
        }
    };
    let mut selected = Vec::new();
    for active in &project.skills {
        if let Some(chosen) = &chosen {
            if !chosen.contains(active.id.as_str()) {
                continue;
            }
        }
        let snapshot = load_copy(data_root, active)?;
        selected.push((
            RunSkill {
                id: active.id.clone(),
                name: active.name.clone(),
                origin: active.origin.clone(),
                hash: active.hash.clone(),
                roles: active.roles.clone(),
                include_documents: active.include_documents,
            },
            snapshot,
        ));
    }
    Ok(selected)
}

/// Prepara las copias guardadas que usará una ejecución.
pub async fn prepare_run_skills(
    data_root: PathBuf,
    project: Project,
    selection: Option<Vec<String>>,
) -> Result<Vec<(RunSkill, Snapshot)>, AppError> {
    blocking(move || prepare_run_skills_blocking(&data_root, &project, selection)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::sync::Arc;

    use harness_core::{Depth, RunKind};
    use harness_skills::OriginKind;
    use serde_json::json;
    use tempfile::tempdir;
    use tokio::sync::Notify;

    use crate::commands;
    use crate::error::{AppError, ErrorCode};
    use crate::test_support::{FakeStep, TestEnv};

    fn write_skill(folder: &Path, name: &str, description: &str, instructions: &str) {
        fs::create_dir_all(folder).unwrap();
        fs::write(
            folder.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {description}\n---\n{instructions}\n"),
        )
        .unwrap();
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    async fn add_project(env: &TestEnv) -> String {
        commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap()
            .project
            .id
    }

    async fn find_info(env: &TestEnv, project_id: &str, id: &str) -> SkillInfo {
        commands::project_skills(&env.manager, project_id)
            .await
            .unwrap()
            .available
            .into_iter()
            .find(|info| info.id == id)
            .unwrap_or_else(|| panic!("no está la skill {id}"))
    }

    async fn activate_with(
        env: &TestEnv,
        project_id: &str,
        id: &str,
        roles: Vec<Role>,
        include_documents: bool,
    ) -> Result<Vec<ProjectSkill>, AppError> {
        let info = find_info(env, project_id, id).await;
        commands::activate_skill(
            &env.manager,
            project_id,
            id,
            &info.hash,
            roles,
            include_documents,
        )
        .await
    }

    async fn finish_started(env: &TestEnv, id: &str) {
        commands::pause_run(&env.manager, id).await.unwrap();
        commands::discard_run(&env.manager, id).await.unwrap();
    }

    #[tokio::test]
    async fn project_skills_lee_copia_y_marca_current_changed_missing() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let folder = env.home.join(".claude/skills/guia");
        write_skill(&folder, "Guía", "Ayuda", "Instrucciones originales.");
        fs::create_dir_all(folder.join("docs")).unwrap();
        fs::write(folder.join("docs/uso.md"), "Documento de apoyo.\n").unwrap();

        let snapshot = commands::project_skills(&env.manager, &project_id)
            .await
            .unwrap();
        assert_eq!(snapshot.active.len(), 0);
        let info = snapshot
            .available
            .iter()
            .find(|s| s.id == "claude:guia")
            .unwrap();
        assert_eq!(info.origin.kind, OriginKind::Claude);
        assert_eq!(info.origin.label, "Claude");
        assert_eq!(info.documents, vec!["docs/uso.md".to_owned()]);
        let read = commands::read_skill(
            &env.manager,
            &project_id,
            "claude:guia",
            SkillReadVersion::Available,
        )
        .await
        .unwrap();
        assert_eq!(read.instructions, "Instrucciones originales.");
        assert_eq!(read.documents[0].path, "docs/uso.md");

        let active = commands::activate_skill(
            &env.manager,
            &project_id,
            "claude:guia",
            &info.hash,
            vec![Role::Drafter, Role::Implementer],
            true,
        )
        .await
        .unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].status, SkillStatus::Current);
        assert_eq!(active[0].roles, vec![Role::Drafter, Role::Implementer]);
        assert!(active[0].include_documents);

        let copy = env.root.join("skills").join(format!("{}.json", info.hash));
        assert_eq!(mode(env.root.join("skills").as_path()), 0o700);
        assert_eq!(mode(&copy), 0o600);
        let active_read = commands::read_skill(
            &env.manager,
            &project_id,
            "claude:guia",
            SkillReadVersion::Active,
        )
        .await
        .unwrap();
        assert_eq!(active_read.instructions, "Instrucciones originales.");
        assert_eq!(active_read.documents[0].text, "Documento de apoyo.\n");

        let list = commands::project_skills(&env.manager, &project_id)
            .await
            .unwrap();
        assert_eq!(list.active[0].status, SkillStatus::Current);

        write_skill(&folder, "Guía", "Ayuda", "Instrucciones nuevas.");
        let changed = commands::project_skills(&env.manager, &project_id)
            .await
            .unwrap();
        assert_eq!(changed.active[0].status, SkillStatus::Changed);
        let active_read = commands::read_skill(
            &env.manager,
            &project_id,
            "claude:guia",
            SkillReadVersion::Active,
        )
        .await
        .unwrap();
        assert_eq!(active_read.instructions, "Instrucciones originales.");

        fs::remove_dir_all(&folder).unwrap();
        let missing = commands::project_skills(&env.manager, &project_id)
            .await
            .unwrap();
        assert_eq!(missing.active[0].status, SkillStatus::Missing);
        assert!(!missing.available.iter().any(|s| s.id == "claude:guia"));

        let remaining = commands::deactivate_skill(&env.manager, &project_id, "claude:guia")
            .await
            .unwrap();
        assert!(remaining.is_empty());
        assert!(copy.exists());
        let stored = env.manager.projects().get(&project_id).unwrap();
        assert!(stored.skills.is_empty());
    }

    #[tokio::test]
    async fn activar_con_la_copia_ya_guardada_funciona_sin_el_original() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let folder = env.home.join(".claude/skills/guia");
        write_skill(&folder, "Guía", "Ayuda", "Válida.");
        let info = find_info(&env, &project_id, "claude:guia").await;
        commands::activate_skill(
            &env.manager,
            &project_id,
            "claude:guia",
            &info.hash,
            vec![Role::Drafter],
            false,
        )
        .await
        .unwrap();
        fs::remove_dir_all(&folder).unwrap();

        let active = commands::activate_skill(
            &env.manager,
            &project_id,
            "claude:guia",
            &info.hash,
            vec![Role::Reviewer],
            false,
        )
        .await
        .unwrap();
        assert_eq!(active[0].status, SkillStatus::Missing);
        assert_eq!(active[0].roles, vec![Role::Reviewer]);
        let snapshot = commands::read_skill(
            &env.manager,
            &project_id,
            "claude:guia",
            SkillReadVersion::Active,
        )
        .await
        .unwrap();
        assert_eq!(snapshot.instructions, "Válida.");
    }

    #[tokio::test]
    async fn activar_devuelve_los_errores_del_diseno_y_no_acepta_rutas() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let folder = env.home.join(".claude/skills/vacia");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("SKILL.md"), "---\nname: Vacía\n---\n\n").unwrap();
        let info = find_info(&env, &project_id, "claude:vacia").await;
        let err = commands::activate_skill(
            &env.manager,
            &project_id,
            "claude:vacia",
            &info.hash,
            vec![],
            false,
        )
        .await
        .unwrap_err();
        assert_eq!(err.message, "Elige al menos una función.");
        let err = commands::activate_skill(
            &env.manager,
            &project_id,
            "claude:vacia",
            &info.hash,
            vec![Role::Drafter],
            false,
        )
        .await
        .unwrap_err();
        assert_eq!(err.message, "Esta skill no se puede usar.");

        let docs_folder = env.home.join(".claude/skills/gran-doc");
        write_skill(&docs_folder, "Gran doc", "Doc", "Hazlo.");
        let huge = "x".repeat(200 * 1024 + 1);
        fs::write(docs_folder.join("enorme.md"), huge).unwrap();
        let info = find_info(&env, &project_id, "claude:gran-doc").await;
        assert!(info.documents_too_large);
        let err = commands::activate_skill(
            &env.manager,
            &project_id,
            "claude:gran-doc",
            &info.hash,
            vec![Role::Drafter],
            true,
        )
        .await
        .unwrap_err();
        assert_eq!(
            err.message,
            "Los documentos de esta skill ocupan demasiado para incluirlos."
        );
        let active = commands::activate_skill(
            &env.manager,
            &project_id,
            "claude:gran-doc",
            &info.hash,
            vec![Role::Drafter],
            false,
        )
        .await
        .unwrap();
        assert_eq!(active.len(), 1);

        let err = commands::activate_skill(
            &env.manager,
            &project_id,
            "claude:gran-doc",
            "../../fuera",
            vec![Role::Drafter],
            false,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        let err = commands::activate_skill(
            &env.manager,
            &project_id,
            "own:../fuera",
            &"a".repeat(64),
            vec![Role::Drafter],
            false,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(!env.root.join("skills").join("../../fuera.json").exists());
    }

    #[tokio::test]
    async fn activar_detecta_stale_si_el_original_cambia() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let folder = env.home.join(".claude/skills/guia");
        write_skill(&folder, "Guía", "Ayuda", "Primera.");
        let info = find_info(&env, &project_id, "claude:guia").await;
        write_skill(&folder, "Guía", "Ayuda", "Segunda.");
        let err = commands::activate_skill(
            &env.manager,
            &project_id,
            "claude:guia",
            &info.hash,
            vec![Role::Drafter],
            false,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Stale);
        assert_eq!(
            err.message,
            "La skill ha cambiado mientras la mirabas. Vuelve a abrirla."
        );
        assert!(commands::project_skills(&env.manager, &project_id)
            .await
            .unwrap()
            .active
            .is_empty());
    }

    #[tokio::test]
    async fn limite_por_funcion_al_borde_y_pasado_solo_cuenta_documentos_incluidos() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let repeat = "a".repeat(59_998);
        for index in 0..5 {
            let folder = env
                .home
                .join(".claude/skills")
                .join(format!("base-{index}"));
            write_skill(&folder, &format!("Base {index}"), "Base", &repeat);
        }
        let sexta = env.home.join(".claude/skills/sexta");
        write_skill(&sexta, "Sexta", "Base", "bbbbb");
        fs::write(sexta.join("doc.md"), "123456").unwrap();

        for index in 0..5 {
            activate_with(
                &env,
                &project_id,
                &format!("claude:base-{index}"),
                vec![Role::Drafter],
                false,
            )
            .await
            .unwrap();
        }
        // Las instrucciones suman 299.995: si contara el documento de 6, pasaría.
        let active = activate_with(
            &env,
            &project_id,
            "claude:sexta",
            vec![Role::Drafter],
            false,
        )
        .await
        .unwrap();
        assert_eq!(active.len(), 6);

        fs::write(sexta.join("doc.md"), "12345").unwrap();
        let active = activate_with(&env, &project_id, "claude:sexta", vec![Role::Drafter], true)
            .await
            .unwrap();
        assert_eq!(
            active
                .iter()
                .find(|skill| skill.id == "claude:sexta")
                .unwrap()
                .status,
            SkillStatus::Current
        );
        let stored = env.manager.projects().get(&project_id).unwrap();
        let total: usize = stored
            .skills
            .iter()
            .filter(|skill| skill.roles.contains(&Role::Drafter))
            .map(ActiveSkill::chars)
            .sum();
        assert_eq!(total, 300_000);

        fs::write(sexta.join("doc.md"), "123456").unwrap();
        let err = activate_with(&env, &project_id, "claude:sexta", vec![Role::Drafter], true)
            .await
            .unwrap_err();
        assert_eq!(
            err.message,
            "Las skills de esta función ocupan demasiado. Quita alguna o no incluyas sus documentos."
        );

        let septima = env.home.join(".claude/skills/septima");
        write_skill(&septima, "Séptima", "Base", "c");
        let err = activate_with(
            &env,
            &project_id,
            "claude:septima",
            vec![Role::Drafter],
            false,
        )
        .await
        .unwrap_err();
        assert_eq!(
            err.message,
            "Las skills de esta función ocupan demasiado. Quita alguna o no incluyas sus documentos."
        );
    }

    #[tokio::test]
    async fn propia_ida_y_vuelta_cabecera_edicion_y_borrado_conservan_documentos() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let name = "Mi \"guía\" #1: A\\B";
        let description = "Línea 1\nLínea \"2\" \\ barra: #3\tfin";
        let instructions = "Hazlo.\n# no es cabecera";
        let id = commands::save_own_skill(
            &env.manager,
            None,
            name.to_owned(),
            description.to_owned(),
            instructions.to_owned(),
        )
        .await
        .unwrap();
        assert_eq!(id, "own:mi-guia-1-a-b");
        let own_folder = env.root.join("own-skills/mi-guia-1-a-b");
        assert_eq!(mode(&env.root.join("own-skills")), 0o700);
        assert_eq!(mode(&own_folder), 0o700);
        assert_eq!(mode(&own_folder.join("SKILL.md")), 0o600);

        let roots = roots(&env.root, &env.home, &env.repo);
        let (info, snapshot) = read(&roots, &id).unwrap();
        assert_eq!(snapshot.name, name);
        assert_eq!(snapshot.description, description);
        assert_eq!(snapshot.instructions, instructions);
        assert_eq!(info.name, name);
        assert_eq!(info.description, description);

        fs::create_dir_all(own_folder.join("docs")).unwrap();
        fs::write(own_folder.join("docs/guia.md"), "Documento conservado.\n").unwrap();
        write_skill(&own_folder, "Viejo", "Viejo", "Viejo.");
        let extra = format!(
            "---\nallowed-tools: bash\nname: {}\ndescription: {}\n---\n\n{}\n",
            quote_header_value(name),
            quote_header_value(description),
            instructions
        );
        fs::write(own_folder.join("SKILL.md"), extra).unwrap();

        let same = commands::save_own_skill(
            &env.manager,
            Some(id.clone()),
            "Otro nombre".to_owned(),
            "Otra descripción".to_owned(),
            "Nuevas instrucciones.".to_owned(),
        )
        .await
        .unwrap();
        assert_eq!(same, id);
        let raw = fs::read_to_string(own_folder.join("SKILL.md")).unwrap();
        assert!(!raw.contains("allowed-tools"));
        assert!(raw.contains("name: \"Otro nombre\""));
        assert_eq!(
            fs::read_to_string(own_folder.join("docs/guia.md")).unwrap(),
            "Documento conservado.\n"
        );
        let read_back =
            commands::read_skill(&env.manager, &project_id, &id, SkillReadVersion::Available)
                .await
                .unwrap();
        assert_eq!(read_back.name, "Otro nombre");
        assert_eq!(read_back.description, "Otra descripción");
        assert_eq!(read_back.instructions, "Nuevas instrucciones.");
        assert_eq!(read_back.documents[0].path, "docs/guia.md");

        let info = find_info(&env, &project_id, &id).await;
        commands::activate_skill(
            &env.manager,
            &project_id,
            &id,
            &info.hash,
            vec![Role::Implementer],
            true,
        )
        .await
        .unwrap();
        commands::delete_own_skill(&env.manager, &id).await.unwrap();
        assert!(!own_folder.exists());
        let list = commands::project_skills(&env.manager, &project_id)
            .await
            .unwrap();
        assert_eq!(list.active[0].id, id);
        assert_eq!(list.active[0].status, SkillStatus::Missing);
        let copy = commands::read_skill(&env.manager, &project_id, &id, SkillReadVersion::Active)
            .await
            .unwrap();
        assert_eq!(copy.instructions, "Nuevas instrucciones.");
    }

    #[tokio::test]
    async fn propia_valida_campos_y_ids() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let cases = [
            ("", "", "Hazlo.", "name"),
            ("dos\nlíneas", "", "Hazlo.", "name"),
            (&*"n".repeat(101), "", "Hazlo.", "name"),
            ("Bien", &*"d".repeat(2001), "Hazlo.", "description"),
            ("Bien", "", "   ", "instructions"),
            ("Bien", "", &*"i".repeat(64 * 1024 + 1), "instructions"),
        ];
        for (name, description, instructions, field) in cases {
            let err = commands::save_own_skill(
                &env.manager,
                None,
                name.to_owned(),
                description.to_owned(),
                instructions.to_owned(),
            )
            .await
            .unwrap_err();
            assert_eq!(err.code, ErrorCode::Invalid);
            assert!(
                err.fields
                    .as_ref()
                    .is_some_and(|fields| fields.contains_key(field)),
                "{field}: {err:?}"
            );
        }

        let outside = env.tmp_path().join("fuera");
        write_skill(&outside, "Fuera", "Fuera", "No tocar.");
        for bad in [
            "own:../fuera",
            "own:fuera/otra",
            "own:.oculta",
            "own:no-existe",
        ] {
            assert!(commands::delete_own_skill(&env.manager, bad).await.is_err());
            assert!(commands::save_own_skill(
                &env.manager,
                Some(bad.to_owned()),
                "Nuevo".to_owned(),
                String::new(),
                "Hazlo.".to_owned(),
            )
            .await
            .is_err());
            let err =
                commands::read_skill(&env.manager, &project_id, bad, SkillReadVersion::Available)
                    .await
                    .unwrap_err();
            let expected = if bad == "own:no-existe" {
                ErrorCode::NotFound
            } else {
                ErrorCode::Invalid
            };
            assert_eq!(err.code, expected, "{bad}");
        }
        assert_eq!(
            fs::read_to_string(outside.join("SKILL.md")).unwrap(),
            "---\nname: Fuera\ndescription: Fuera\n---\nNo tocar.\n"
        );
    }

    #[tokio::test]
    async fn propia_no_sigue_enlaces_al_editar_ni_borrar() {
        let env = TestEnv::new();
        let external = env.tmp_path().join("externa");
        write_skill(&external, "Externa", "No tocar", "Contenido intacto.");
        let own_root = env.root.join("own-skills");
        ensure_private_dir(&own_root).unwrap();
        symlink(&external, own_root.join("enlazada")).unwrap();

        let err = commands::delete_own_skill(&env.manager, "own:enlazada")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(external.join("SKILL.md").exists());
        let err = commands::save_own_skill(
            &env.manager,
            Some("own:enlazada".to_owned()),
            "Cambio".to_owned(),
            String::new(),
            "Otro.".to_owned(),
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(
            fs::read_to_string(external.join("SKILL.md")).unwrap(),
            "---\nname: Externa\ndescription: No tocar\n---\nContenido intacto.\n"
        );
    }

    #[tokio::test]
    async fn importar_copia_documentos_sin_enlaces_y_limpia_si_falla() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let source = env.tmp_path().join("fuente");
        write_skill(&source, "Skill Importada", "Desde fuera", "Copia esto.");
        fs::write(source.join("notas.markdown"), "Notas.\n").unwrap();
        fs::write(source.join("imagen.png"), [1u8, 2, 3]).unwrap();
        fs::write(source.join("binario.md"), [0xff, 0xfe]).unwrap();
        fs::write(source.join("LICENSE.md"), "Licencia").unwrap();
        fs::create_dir_all(source.join("sub")).unwrap();
        fs::write(source.join("sub/guia.txt"), "Guía.\n").unwrap();
        fs::create_dir_all(source.join(".oculta")).unwrap();
        fs::write(source.join(".oculta/no.md"), "No.").unwrap();
        fs::create_dir_all(source.join("node_modules")).unwrap();
        fs::write(source.join("node_modules/no.md"), "No.").unwrap();
        fs::create_dir_all(source.join("a/b/c/d")).unwrap();
        fs::write(source.join("a/b/c/ok.md"), "Ok.").unwrap();
        fs::write(source.join("a/b/c/d/no.md"), "No.").unwrap();
        let external = env.tmp_path().join("enlace.md");
        fs::write(&external, "Secreto.\n").unwrap();
        symlink(&external, source.join("enlace.md")).unwrap();
        symlink(env.tmp_path(), source.join("enlace-dir")).unwrap();

        let id = commands::import_skill(&env.manager, source.to_str().unwrap())
            .await
            .unwrap();
        assert_eq!(id, "own:skill-importada");
        let dest = env.root.join("own-skills/skill-importada");
        assert_eq!(mode(&dest), 0o700);
        assert_eq!(mode(&dest.join("SKILL.md")), 0o600);
        assert_eq!(
            fs::read_to_string(dest.join("notas.markdown")).unwrap(),
            "Notas.\n"
        );
        assert_eq!(
            fs::read_to_string(dest.join("sub/guia.txt")).unwrap(),
            "Guía.\n"
        );
        assert_eq!(fs::read_to_string(dest.join("a/b/c/ok.md")).unwrap(), "Ok.");
        assert!(!dest.join("imagen.png").exists());
        assert!(!dest.join("binario.md").exists());
        assert!(!dest.join("LICENSE.md").exists());
        assert!(!dest.join(".oculta").exists());
        assert!(!dest.join("node_modules").exists());
        assert!(!dest.join("a/b/c/d/no.md").exists());
        assert!(!dest.join("enlace.md").exists());
        assert!(!dest.join("enlace-dir").exists());
        assert!(external.exists());
        let info = find_info(&env, &project_id, &id).await;
        assert_eq!(info.name, "Skill Importada");
        let snapshot =
            commands::read_skill(&env.manager, &project_id, &id, SkillReadVersion::Available)
                .await
                .unwrap();
        assert_eq!(snapshot.instructions, "Copia esto.");
        let second = commands::import_skill(&env.manager, source.to_str().unwrap())
            .await
            .unwrap();
        assert_eq!(second, "own:skill-importada-2");

        let sin = env.tmp_path().join("sin-skill");
        fs::create_dir_all(&sin).unwrap();
        let err = commands::import_skill(&env.manager, sin.to_str().unwrap())
            .await
            .unwrap_err();
        assert_eq!(err.message, "La carpeta no contiene un archivo SKILL.md.");

        let symlink_source = env.tmp_path().join("enlace-fuente");
        symlink(&source, &symlink_source).unwrap();
        let err = commands::import_skill(&env.manager, symlink_source.to_str().unwrap())
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);

        let own_root = env.root.join("own-skills");
        let before: Vec<String> = fs::read_dir(&own_root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        let err = commands::import_skill(&env.manager, own_root.to_str().unwrap())
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);

        let bad_source = env.tmp_path().join("mala");
        write_skill(&bad_source, "Mala", "Fallo", "Hazlo.");
        let blocked = bad_source.join("bloqueada");
        fs::create_dir_all(&blocked).unwrap();
        fs::write(blocked.join("doc.md"), "No se puede leer.").unwrap();
        fs::set_permissions(&blocked, fs::Permissions::from_mode(0o000)).unwrap();
        let result = commands::import_skill(&env.manager, bad_source.to_str().unwrap()).await;
        fs::set_permissions(&blocked, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(result.is_err());
        let after: Vec<String> = fs::read_dir(&own_root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(after, before);
        assert!(!after.iter().any(|name| name.starts_with('.')));
    }

    #[tokio::test]
    async fn update_project_conserva_skills_y_projects_json_antiguo_se_lee() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let folder = env.home.join(".claude/skills/guia");
        write_skill(&folder, "Guía", "Ayuda", "Hazlo.");
        activate_with(&env, &project_id, "claude:guia", vec![Role::Drafter], false)
            .await
            .unwrap();
        let original = env.manager.projects().get(&project_id).unwrap();
        let active = original.skills[0].clone();

        let mut cleared = original.clone();
        cleared.name = "Renombrado".to_owned();
        cleared.skills.clear();
        let saved = commands::update_project(&env.manager, cleared)
            .await
            .unwrap();
        assert_eq!(saved.name, "Renombrado");
        assert_eq!(saved.skills, vec![active.clone()]);

        let mut other = saved.clone();
        other.skills = vec![ActiveSkill {
            id: "claude:otra".to_owned(),
            ..active.clone()
        }];
        let saved = commands::update_project(&env.manager, other).await.unwrap();
        assert_eq!(saved.skills, vec![active]);

        commands::remove_project(&env.manager, &project_id)
            .await
            .unwrap();
        assert!(!env.root.join("skills").read_dir().unwrap().next().is_none());

        let root = tempdir().unwrap();
        let literal = format!(
            r#"[{{
                "id": "20261224-101112-a1b2",
                "name": "Antiguo",
                "config": {{"repo": "{}", "baseBranch": "main"}},
                "models": {{
                    "drafter": {{"cli": "claude", "model": "d"}},
                    "reviewer": {{"cli": "claude", "model": "r"}},
                    "implementer": {{"cli": "opencode", "model": "i"}}
                }}
            }}]"#,
            env.repo.display()
        );
        fs::write(ProjectStore::new(root.path()).path(), literal).unwrap();
        let projects = ProjectStore::new(root.path()).list().unwrap();
        assert_eq!(projects.len(), 1);
        assert!(projects[0].skills.is_empty());
        assert_eq!(
            serde_json::to_value(&projects[0]).unwrap()["skills"],
            json!([])
        );
    }

    #[tokio::test]
    async fn start_run_selecciona_skills_activas_en_su_orden() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        for (id, letter) in [("a", "A"), ("b", "B"), ("c", "C")] {
            let folder = env.home.join(".claude/skills").join(format!("skill-{id}"));
            write_skill(&folder, &format!("Skill {letter}"), "Prueba", letter);
            activate_with(
                &env,
                &project_id,
                &format!("claude:skill-{id}"),
                vec![Role::Drafter],
                false,
            )
            .await
            .unwrap();
        }

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project_id,
            "Petición",
            RunKind::Change,
            None,
            None,
            Some(vec![
                "claude:skill-c".to_owned(),
                "claude:skill-a".to_owned(),
                "claude:skill-c".to_owned(),
            ]),
        )
        .await
        .unwrap();
        started.notified().await;
        let run = env.store.load(&id).unwrap();
        let ids: Vec<&str> = run.skills.iter().map(|skill| skill.id.as_str()).collect();
        assert_eq!(ids, ["claude:skill-a", "claude:skill-c"]);
        finish_started(&env, &id).await;

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project_id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        let run = env.store.load(&id).unwrap();
        let ids: Vec<&str> = run.skills.iter().map(|skill| skill.id.as_str()).collect();
        assert_eq!(ids, ["claude:skill-a", "claude:skill-b", "claude:skill-c"]);
        finish_started(&env, &id).await;

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project_id,
            "Petición",
            RunKind::Change,
            None,
            None,
            Some(Vec::new()),
        )
        .await
        .unwrap();
        started.notified().await;
        let run = env.store.load(&id).unwrap();
        assert!(run.skills.is_empty());
        finish_started(&env, &id).await;

        let before = env.store.list().unwrap().0.len();
        let requests = env.runner.requests().len();
        let err = commands::start_run(
            &env.manager,
            &project_id,
            "Petición",
            RunKind::Change,
            None,
            None,
            Some(vec!["claude:no-existe".to_owned()]),
        )
        .await
        .unwrap_err();
        assert_eq!(
            err.message,
            "La skill «claude:no-existe» ya no está activa en el proyecto."
        );
        assert_eq!(env.store.list().unwrap().0.len(), before);
        assert_eq!(env.runner.requests().len(), requests);
    }

    #[tokio::test]
    async fn start_run_usa_la_copia_activada_aunque_el_original_cambie() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let folder = env.home.join(".claude/skills/guia");
        write_skill(&folder, "Guía", "Ayuda", "Instrucción original.");
        let activated = activate_with(&env, &project_id, "claude:guia", vec![Role::Drafter], false)
            .await
            .unwrap();
        let old_hash = activated[0].hash.clone();
        write_skill(&folder, "Guía", "Ayuda", "Instrucción nueva.");

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project_id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        let run = env.store.load(&id).unwrap();
        assert_eq!(run.skills.len(), 1);
        assert_eq!(run.skills[0].hash, old_hash);
        let snapshots = env.store.load_skills(&id).unwrap();
        assert_eq!(snapshots[&old_hash].instructions, "Instrucción original.");
        let request = env
            .runner
            .requests()
            .into_iter()
            .find(|request| request.function == "drafter")
            .unwrap();
        assert!(request.prompt.contains("Instrucción original."));
        assert!(!request.prompt.contains("Instrucción nueva."));
        finish_started(&env, &id).await;
    }

    #[tokio::test]
    async fn start_run_falla_sin_crear_ejecucion_si_falta_o_esta_danada_la_copia() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let folder = env.home.join(".claude/skills/guia");
        write_skill(&folder, "Guía", "Ayuda", "Hazlo.");
        let active = activate_with(&env, &project_id, "claude:guia", vec![Role::Drafter], false)
            .await
            .unwrap();
        let copy = env
            .root
            .join("skills")
            .join(format!("{}.json", active[0].hash));
        fs::remove_file(&copy).unwrap();
        let read_err = commands::read_skill(
            &env.manager,
            &project_id,
            "claude:guia",
            SkillReadVersion::Active,
        )
        .await
        .unwrap_err();
        assert!(read_err.message.contains("Guía"), "{}", read_err.message);
        assert!(
            read_err.message.contains("Vuelve a activarla"),
            "{}",
            read_err.message
        );
        let err = commands::start_run(
            &env.manager,
            &project_id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
        )
        .await
        .unwrap_err();
        assert!(err.message.contains("Guía"), "{}", err.message);
        assert!(
            err.message.contains("Vuelve a activarla"),
            "{}",
            err.message
        );
        assert!(env.store.list().unwrap().0.is_empty());
        assert!(env.runner.requests().is_empty());

        fs::write(&copy, "{roto").unwrap();
        let err = commands::start_run(
            &env.manager,
            &project_id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
        )
        .await
        .unwrap_err();
        assert!(err.message.contains("Guía"), "{}", err.message);
        assert!(
            err.message.contains("Vuelve a activarla"),
            "{}",
            err.message
        );
        assert!(env.store.list().unwrap().0.is_empty());
        assert!(env.runner.requests().is_empty());
    }

    #[tokio::test]
    async fn start_run_sin_skills_en_el_proyecto_usa_lista_vacia() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project_id,
            "Petición",
            RunKind::Change,
            Some(Depth::Quick),
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        assert!(env.store.load(&id).unwrap().skills.is_empty());
        finish_started(&env, &id).await;
    }

    #[tokio::test]
    async fn volver_a_activar_repone_una_copia_danada() {
        let env = TestEnv::new();
        let project_id = add_project(&env).await;
        write_skill(&env.home.join(".claude/skills/guia"), "guia", "G", "Hazlo.");
        let id = "claude:guia";
        activate_with(&env, &project_id, id, vec![Role::Drafter], false)
            .await
            .unwrap();
        let hash = find_info(&env, &project_id, id).await.hash;
        let copy = env.root.join("skills").join(format!("{hash}.json"));
        fs::write(&copy, "roto").unwrap();

        activate_with(&env, &project_id, id, vec![Role::Drafter], false)
            .await
            .unwrap();

        let snapshot: Snapshot = serde_json::from_slice(&fs::read(&copy).unwrap()).unwrap();
        assert_eq!(snapshot.hash(), hash);
    }

    #[tokio::test]
    async fn propia_que_no_cabe_con_su_cabecera_no_se_guarda() {
        let env = TestEnv::new();
        let instructions = "a".repeat(MAX_INSTRUCTIONS_BYTES);
        let err = commands::save_own_skill(
            &env.manager,
            None,
            "Guía".to_owned(),
            String::new(),
            instructions,
        )
        .await
        .unwrap_err();
        assert!(err.fields.unwrap().contains_key("instructions"));
    }
}
