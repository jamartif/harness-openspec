//! Almacén en disco de las ejecuciones.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

use harness_skills::Snapshot;

use crate::drift::DriftReport;
use crate::model::{is_valid_id, now_rfc3339, CallRecord, CoreError, Event, EventKind, Run};

/// Identificador de una carpeta de ejecución y resultado de leer su `run.json`.
pub(crate) type ScannedRun = (String, Result<Run, CoreError>);

/// Almacén con una carpeta raíz de datos; las ejecuciones viven en `<root>/runs/<id>/`.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

/// Bloqueo exclusivo de una ejecución; se libera al soltarlo.
pub struct RunLock {
    file: File,
}

impl Drop for RunLock {
    /// Un proceso recién lanzado puede heredar el descriptor por un instante:
    /// cerrarlo no bastaría para liberar el bloqueo.
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

impl Store {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    /// Carpeta que contiene todas las ejecuciones.
    fn runs_dir(&self) -> PathBuf {
        self.root.join("runs")
    }

    /// Carpeta de una ejecución.
    pub fn run_dir(&self, id: &str) -> Result<PathBuf, CoreError> {
        validate_id(id)?;
        Ok(self.runs_dir().join(id))
    }

    /// Copia privada de una ejecución.
    pub fn workspace_dir(&self, id: &str) -> Result<PathBuf, CoreError> {
        Ok(self.run_dir(id)?.join("workspace"))
    }

    /// Copia de solo lectura que usa el redactor mientras se comprueba el estado de partida.
    pub fn reading_dir(&self, id: &str) -> Result<PathBuf, CoreError> {
        Ok(self.run_dir(id)?.join("lectura"))
    }

    /// Carpeta de las revisiones de una ejecución.
    pub fn reviews_dir(&self, id: &str) -> Result<PathBuf, CoreError> {
        Ok(self.run_dir(id)?.join("reviews"))
    }

    /// Carpeta de los procesos en marcha de una ejecución.
    pub fn procs_dir(&self, id: &str) -> Result<PathBuf, CoreError> {
        Ok(self.run_dir(id)?.join("procs"))
    }

    /// Archivo de bloqueo de una ejecución.
    pub fn lock_path(&self, id: &str) -> Result<PathBuf, CoreError> {
        Ok(self.run_dir(id)?.join("lock"))
    }

    /// Carpeta de la caché de documentos del proyecto.
    pub fn knowledge_dir(&self) -> PathBuf {
        self.root.join("knowledge")
    }

    /// Crea la estructura de una ejecución nueva y guarda `run.json`.
    pub fn create(&self, run: &Run) -> Result<(), CoreError> {
        self.create_with_skills(run, &BTreeMap::new())
    }

    /// Crea la estructura de una ejecución y guarda `skills.json` (con las
    /// copias de skills y agentes) antes que `run.json`. El archivo no vuelve a
    /// cambiar.
    pub fn create_with_skills(
        &self,
        run: &Run,
        skills: &BTreeMap<String, Snapshot>,
    ) -> Result<(), CoreError> {
        validate_id(&run.id)?;
        let run_dir = self.run_dir(&run.id)?;
        create_dir_0700(&self.runs_dir())?;
        create_dir_0700(&run_dir)?;
        create_dir_0700(&run_dir.join("workspace"))?;
        create_dir_0700(&run_dir.join("reviews"))?;
        create_dir_0700(&run_dir.join("procs"))?;
        let mut data = serde_json::to_vec_pretty(skills)?;
        data.push(b'\n');
        write_atomic(&run_dir, "skills.json", &data)?;
        self.save(run)
    }

    /// Lee las instantáneas guardadas de una ejecución.
    pub fn load_skills(&self, id: &str) -> Result<BTreeMap<String, Snapshot>, CoreError> {
        let path = self.run_dir(id)?.join("skills.json");
        let bytes = fs::read(path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Guarda el estado de forma atómica: temporal en la misma carpeta, `sync_all` y `rename`.
    pub fn save(&self, run: &Run) -> Result<(), CoreError> {
        validate_id(&run.id)?;
        let mut data = serde_json::to_vec_pretty(run)?;
        data.push(b'\n');

        let run_dir = self.run_dir(&run.id)?;
        ensure_dir_0700(&run_dir)?;
        write_atomic(&run_dir, "run.json", &data)
    }

    /// Lee `run.json` de una ejecución.
    pub fn load(&self, id: &str) -> Result<Run, CoreError> {
        let path = self.run_dir(id)?.join("run.json");
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Err(CoreError::NotFound(id.to_owned()));
            }
            Err(err) => return Err(err.into()),
        };
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Lista las ejecuciones legibles, de la más reciente a la más antigua.
    ///
    /// Devuelve también un aviso por cada ejecución ilegible, que se omite.
    pub fn list(&self) -> Result<(Vec<Run>, Vec<String>), CoreError> {
        let entries = match fs::read_dir(self.runs_dir()) {
            Ok(entries) => entries,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Ok((Vec::new(), Vec::new()));
            }
            Err(err) => return Err(err.into()),
        };

        let mut runs = Vec::new();
        let mut warnings = Vec::new();
        for entry in entries {
            let entry = entry?;
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(err) => {
                    warnings.push(format!(
                        "se omite la entrada {}: {err}",
                        entry.file_name().to_string_lossy()
                    ));
                    continue;
                }
            };
            if !metadata.is_dir() {
                continue;
            }
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                warnings.push("se omite una ejecución con nombre no UTF-8".to_owned());
                continue;
            };
            match self.load(name) {
                Ok(run) => runs.push(run),
                Err(err) => warnings.push(format!("se omite la ejecución {name}: {err}")),
            }
        }
        runs.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok((runs, warnings))
    }

    /// Lista las carpetas de ejecución con el resultado de leer cada una.
    ///
    /// A diferencia de [`Store::list`], incluye las dañadas para que quien llame
    /// pueda anotar el problema y seguir con las demás.
    pub(crate) fn scan_runs(&self) -> Result<Vec<ScannedRun>, CoreError> {
        let entries = match fs::read_dir(self.runs_dir()) {
            Ok(entries) => entries,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err.into()),
        };
        let mut scanned = Vec::new();
        for entry in entries {
            let entry = entry?;
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            if !metadata.is_dir() {
                continue;
            }
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            scanned.push((name.to_owned(), self.load(name)));
        }
        Ok(scanned)
    }

    /// Añade un evento completo a `events.jsonl`.
    pub fn append_event(&self, id: &str, kind: EventKind, message: &str) -> Result<(), CoreError> {
        let path = self.run_dir(id)?.join("events.jsonl");
        let event = Event {
            at: now_rfc3339()?,
            kind,
            message: message.to_owned(),
        };
        append_json_line(&path, &event)
    }

    /// Lee los eventos completos de una ejecución; ignora una última línea incompleta.
    pub fn events(&self, id: &str) -> Result<Vec<Event>, CoreError> {
        let path = self.run_dir(id)?.join("events.jsonl");
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err.into()),
        };
        let mut events = Vec::new();
        for raw in bytes.split_inclusive(|&byte| byte == b'\n') {
            if !raw.ends_with(b"\n") {
                // Última línea incompleta (escritura interrumpida): se ignora.
                break;
            }
            let line = &raw[..raw.len() - 1];
            if line.is_empty() {
                continue;
            }
            // Un corte a mitad de escritura puede estropear una línea; las demás siguen sirviendo.
            if let Ok(event) = serde_json::from_slice::<Event>(line) {
                events.push(event);
            }
        }
        Ok(events)
    }

    /// Toma un bloqueo exclusivo y no bloqueante de la ejecución.
    pub fn lock(&self, id: &str) -> Result<RunLock, CoreError> {
        let run_dir = self.run_dir(id)?;
        if !run_dir.is_dir() {
            return Err(CoreError::NotFound(id.to_owned()));
        }
        lock_file(&run_dir.join("lock"))
    }

    /// Carpeta de las comprobaciones de especificaciones de un proyecto.
    pub fn drift_dir(&self, project_id: &str) -> Result<PathBuf, CoreError> {
        validate_id(project_id)?;
        Ok(self.root.join("drift").join(project_id))
    }

    /// Bloqueo exclusivo de las comprobaciones de un proyecto; crea su carpeta.
    pub fn lock_drift(&self, project_id: &str) -> Result<RunLock, CoreError> {
        let dir = self.drift_dir(project_id)?;
        create_dir_0700(&self.root.join("drift"))?;
        create_dir_0700(&dir)?;
        lock_file(&dir.join("lock"))
    }

    /// Proyectos con carpeta de comprobaciones.
    pub(crate) fn drift_projects(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.root.join("drift")) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| is_valid_id(name))
            .collect()
    }

    /// Guarda el último informe de un proyecto.
    pub(crate) fn save_drift_report(
        &self,
        project_id: &str,
        report: &DriftReport,
    ) -> Result<(), CoreError> {
        let mut data = serde_json::to_vec_pretty(report)?;
        data.push(b'\n');
        write_atomic(&self.drift_dir(project_id)?, "report.json", &data)
    }

    /// Último informe de un proyecto, si lo hay.
    pub fn load_drift_report(&self, project_id: &str) -> Result<Option<DriftReport>, CoreError> {
        match fs::read(self.drift_dir(project_id)?.join("report.json")) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err.into()),
        }
    }

    /// Añade una llamada de una comprobación a `calls.jsonl`.
    pub(crate) fn append_drift_call(
        &self,
        project_id: &str,
        call: &CallRecord,
    ) -> Result<(), CoreError> {
        append_json_line(&self.drift_dir(project_id)?.join("calls.jsonl"), call)
    }

    /// Llamadas de todas las comprobaciones; las líneas ilegibles se saltan.
    pub fn drift_calls(&self, project_id: &str) -> Result<Vec<CallRecord>, CoreError> {
        let bytes = match fs::read(self.drift_dir(project_id)?.join("calls.jsonl")) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err.into()),
        };
        Ok(bytes
            .split(|&byte| byte == b'\n')
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect())
    }

    /// Borra el informe, las llamadas y la copia de un proyecto.
    pub fn remove_drift(&self, project_id: &str) -> Result<(), CoreError> {
        match fs::remove_dir_all(self.drift_dir(project_id)?) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err.into()),
        }
    }
}

fn lock_file(path: &Path) -> Result<RunLock, CoreError> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    match file.try_lock() {
        Ok(()) => Ok(RunLock { file }),
        Err(TryLockError::WouldBlock) => Err(CoreError::Busy),
        Err(TryLockError::Error(err)) => Err(err.into()),
    }
}

/// Escribe en un temporal de la misma carpeta, `sync_all` y `rename`.
fn write_atomic(dir: &Path, name: &str, data: &[u8]) -> Result<(), CoreError> {
    let (mut file, temp) = create_temp_file(dir, name)?;
    let write_result = file.write_all(data).and_then(|_| file.sync_all());
    if let Err(err) = write_result {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(err.into());
    }
    drop(file);
    if let Err(err) = fs::rename(&temp, dir.join(name)) {
        let _ = fs::remove_file(&temp);
        return Err(err.into());
    }
    Ok(())
}

fn append_json_line<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), CoreError> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(&line)?;
    Ok(())
}

fn validate_id(id: &str) -> Result<(), CoreError> {
    if is_valid_id(id) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("identificador de ejecución no válido: {id}"),
        )
        .into())
    }
}

fn create_dir_0700(path: &Path) -> Result<(), CoreError> {
    let existed = path.exists();
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(path)?;
    if !existed {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn ensure_dir_0700(path: &Path) -> Result<(), CoreError> {
    if !path.exists() {
        create_dir_0700(path)?;
    }
    Ok(())
}

fn create_temp_file(dir: &Path, name: &str) -> Result<(File, PathBuf), CoreError> {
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
                file.set_permissions(fs::Permissions::from_mode(0o600))?;
                return Ok((file, path));
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err.into()),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no se pudo crear un archivo temporal único",
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Models, Phase, ProjectConfig};
    use std::collections::BTreeSet;

    fn sample_run(id: &str, created_at: &str) -> Run {
        Run {
            id: id.to_owned(),
            created_at: created_at.to_owned(),
            request: "Petición".to_owned(),
            project: ProjectConfig {
                repo: PathBuf::from("/tmp/proyecto"),
                base_branch: "main".to_owned(),
                setup: Vec::new(),
                checks: Vec::new(),
                check_timeout_secs: 1800,
                documents: Vec::new(),
                document_exclusions: Vec::new(),
                token_limit: None,
            },
            models: Models::default(),
            kind: crate::model::RunKind::Change,
            phase: Phase::Preparing,
            base_commit: None,
            head: None,
            archived: false,
            baseline: Vec::new(),
            baseline_pending: false,
            change: None,
            spec_reviews: Vec::new(),
            diff_reviews: Vec::new(),
            spec_feedback: None,
            redrafted: false,
            spec_unreviewed: false,
            diff_fixed: false,
            retry_edits: false,
            reproduction: None,
            result: None,
            knowledge: None,
            skills: Vec::new(),
            agents: Vec::new(),
            calls: Vec::new(),
            help: None,
            attempts: Vec::new(),
            attempts_complete: true,
            tokens_accepted: 0,
            depth: Default::default(),
            scoping: None,
            pushed: None,
            pull_request: None,
            corrects: None,
        }
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn create_guarda_y_load_recupera() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let run = sample_run("20261224-101112-a1b2", "2026-12-24T10:11:12Z");
        store.create(&run).unwrap();

        assert_eq!(
            store.run_dir(&run.id).unwrap(),
            dir.path().join("runs").join(&run.id)
        );
        assert_eq!(
            store.workspace_dir(&run.id).unwrap(),
            store.run_dir(&run.id).unwrap().join("workspace")
        );
        assert_eq!(
            store.reading_dir(&run.id).unwrap(),
            store.run_dir(&run.id).unwrap().join("lectura")
        );
        assert_eq!(
            store.reviews_dir(&run.id).unwrap(),
            store.run_dir(&run.id).unwrap().join("reviews")
        );
        assert_eq!(
            store.procs_dir(&run.id).unwrap(),
            store.run_dir(&run.id).unwrap().join("procs")
        );
        assert_eq!(
            store.lock_path(&run.id).unwrap(),
            store.run_dir(&run.id).unwrap().join("lock")
        );
        assert_eq!(store.knowledge_dir(), dir.path().join("knowledge"));
        assert!(store.workspace_dir(&run.id).unwrap().is_dir());
        assert!(store.reviews_dir(&run.id).unwrap().is_dir());
        assert!(store.procs_dir(&run.id).unwrap().is_dir());

        assert_eq!(store.load(&run.id).unwrap(), run);
        assert!(matches!(
            store.load("20261224-101112-ffff").unwrap_err(),
            CoreError::NotFound(_)
        ));
    }

    #[test]
    fn ids_invalidos_no_escapan_de_la_carpeta() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let absolute = dir.path().join("absoluta");
        let absolute_id = absolute.to_str().unwrap();
        let mut bad_ids = vec!["../x", "/tmp/x", "20261224-101112-ABCD", "x"];
        bad_ids.push(absolute_id);
        for bad in bad_ids {
            let run = sample_run(bad, "2026-12-24T10:11:12Z");
            assert!(store.create(&run).is_err(), "{bad}");
            assert!(store.save(&run).is_err(), "{bad}");
            assert!(store.load(bad).is_err(), "{bad}");
            assert!(store.run_dir(bad).is_err(), "{bad}");
            assert!(store.workspace_dir(bad).is_err(), "{bad}");
            assert!(store.reading_dir(bad).is_err(), "{bad}");
            assert!(store.reviews_dir(bad).is_err(), "{bad}");
            assert!(store.procs_dir(bad).is_err(), "{bad}");
            assert!(store.lock_path(bad).is_err(), "{bad}");
            assert!(
                store.append_event(bad, EventKind::Info, "x").is_err(),
                "{bad}"
            );
            assert!(store.events(bad).is_err(), "{bad}");
            assert!(store.lock(bad).is_err(), "{bad}");
        }
        assert!(!dir.path().join("runs").exists());
        assert!(!absolute.exists());
        assert!(!Path::new("/tmp/x").join("run.json").exists());
    }

    #[test]
    fn guardado_atomico_sin_temporales_y_conserva_el_anterior_si_falla() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let id = "20261224-101112-a1b2";
        let mut run = sample_run(id, "2026-12-24T10:11:12Z");
        store.create(&run).unwrap();

        let run_dir = store.run_dir(id).unwrap();
        let entries_after_create: BTreeSet<String> = fs::read_dir(&run_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            entries_after_create,
            ["procs", "reviews", "run.json", "skills.json", "workspace"]
                .into_iter()
                .map(str::to_owned)
                .collect()
        );

        run.request = "Segunda versión".to_owned();
        store.save(&run).unwrap();
        let entries_after_save: BTreeSet<String> = fs::read_dir(&run_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries_after_save, entries_after_create);
        assert_eq!(store.load(id).unwrap().request, "Segunda versión");

        fs::set_permissions(&run_dir, fs::Permissions::from_mode(0o500)).unwrap();
        let before = fs::read(run_dir.join("run.json")).unwrap();
        let mut changed = run.clone();
        changed.request = "No debe guardarse".to_owned();
        assert!(store.save(&changed).is_err());
        fs::set_permissions(&run_dir, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(fs::read(run_dir.join("run.json")).unwrap(), before);
        assert_eq!(store.load(id).unwrap().request, "Segunda versión");
        let entries_after_failure: BTreeSet<String> = fs::read_dir(&run_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries_after_failure, entries_after_create);
    }

    #[test]
    fn permisos_de_carpetas_y_archivos() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let id = "20261224-101112-a1b2";
        let run = sample_run(id, "2026-12-24T10:11:12Z");
        store.create(&run).unwrap();

        assert_eq!(mode(&store.run_dir(id).unwrap()), 0o700);
        assert_eq!(mode(&store.workspace_dir(id).unwrap()), 0o700);
        assert_eq!(mode(&store.reviews_dir(id).unwrap()), 0o700);
        assert_eq!(mode(&store.procs_dir(id).unwrap()), 0o700);
        assert_eq!(mode(&store.run_dir(id).unwrap().join("run.json")), 0o600);
        assert_eq!(mode(&store.run_dir(id).unwrap().join("skills.json")), 0o600);

        store.append_event(id, EventKind::Info, "hola").unwrap();
        assert_eq!(
            mode(&store.run_dir(id).unwrap().join("events.jsonl")),
            0o600
        );
        let _lock = store.lock(id).unwrap();
        assert_eq!(mode(&store.lock_path(id).unwrap()), 0o600);
    }

    #[test]
    fn list_ordena_por_fecha_y_avisa_de_ejecuciones_danadas() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let older = sample_run("20261224-090000-aaaa", "2026-12-24T09:00:00Z");
        let newer = sample_run("20261224-110000-bbbb", "2026-12-24T11:00:00Z");
        store.create(&older).unwrap();
        store.create(&newer).unwrap();

        let broken_id = "20261224-100000-cccc";
        let broken_dir = store.run_dir(broken_id).unwrap();
        create_dir_0700(&broken_dir).unwrap();
        fs::write(broken_dir.join("run.json"), b"{no es json").unwrap();

        let junk_dir = store.runs_dir().join("basura");
        create_dir_0700(&junk_dir).unwrap();

        let (runs, warnings) = store.list().unwrap();
        let ids: Vec<&str> = runs.iter().map(|run| run.id.as_str()).collect();
        assert_eq!(ids, [newer.id.as_str(), older.id.as_str()]);
        assert_eq!(warnings.len(), 2);
        assert!(warnings.iter().any(|warning| warning.contains(broken_id)));
        assert!(warnings.iter().any(|warning| warning.contains("basura")));
    }

    #[test]
    fn events_escapa_saltos_de_linea_y_ignora_linea_final_incompleta() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let id = "20261224-101112-a1b2";
        store
            .create(&sample_run(id, "2026-12-24T10:11:12Z"))
            .unwrap();

        assert!(store.events(id).unwrap().is_empty());
        store
            .append_event(id, EventKind::Warning, "primera\nlínea")
            .unwrap();
        store.append_event(id, EventKind::Error, "segunda").unwrap();

        let path = store.run_dir(id).unwrap().join("events.jsonl");
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content.lines().count(), 2);
        assert!(!content.contains("primera\nlínea"));
        assert!(content.contains("primera\\nlínea"));

        let events = store.events(id).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, EventKind::Warning);
        assert_eq!(events[0].message, "primera\nlínea");
        assert!(!events[0].at.is_empty());
        assert_eq!(events[1].kind, EventKind::Error);
        assert_eq!(events[1].message, "segunda");

        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{\"at\":\"2026-12-24T10:00:00Z\",\"kind\":\"inf")
            .unwrap();
        drop(file);
        let events = store.events(id).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].message, "segunda");
    }

    #[test]
    fn events_sobrevive_a_un_evento_cortado_en_medio() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let id = "20261224-101530-ab12";
        let dir = store.run_dir(id).unwrap();
        fs::create_dir_all(&dir).unwrap();
        store.append_event(id, EventKind::Info, "uno").unwrap();
        let path = dir.join("events.jsonl");
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{\"at\":\"cor").unwrap();
        store.append_event(id, EventKind::Info, "pegado").unwrap();
        store.append_event(id, EventKind::Info, "tres").unwrap();
        let messages: Vec<_> = store
            .events(id)
            .unwrap()
            .into_iter()
            .map(|event| event.message)
            .collect();
        assert_eq!(messages, ["uno", "tres"]);
    }

    #[test]
    fn lock_ocupado_devuelve_busy_y_se_libera_al_soltar() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let id = "20261224-101112-a1b2";
        store
            .create(&sample_run(id, "2026-12-24T10:11:12Z"))
            .unwrap();

        let lock_path = store.lock_path(id).unwrap();
        let lock = store.lock(id).unwrap();
        let other = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock_path)
            .unwrap();
        assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
        drop(other);
        assert!(matches!(store.lock(id), Err(CoreError::Busy)));
        // Como un proceso hijo que aún conserva el descriptor heredado.
        let inherited = lock.file.try_clone().unwrap();
        drop(lock);

        let other = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock_path)
            .unwrap();
        other.try_lock().unwrap();
        drop(other);
        drop(inherited);
        let lock = store.lock(id).unwrap();
        drop(lock);
        assert!(store.lock(id).is_ok());

        let missing = "20261224-101112-ffff";
        assert!(matches!(store.lock(missing), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn run_json_antiguo_sin_campos_nuevos_se_lee() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let id = "20261224-101112-a1b2";
        let run_dir = store.run_dir(id).unwrap();
        create_dir_0700(&run_dir).unwrap();
        let literal = r#"{
            "id": "20261224-101112-a1b2",
            "createdAt": "2026-12-24T10:11:12Z",
            "request": "Petición antigua",
            "project": {"repo": "/tmp/proyecto", "baseBranch": "main"},
            "models": {
                "drafter": {"cli": "claude", "model": "claude-opus-5-6"},
                "reviewer": {"cli": "claude", "model": "claude-opus-5-6"},
                "implementer": {"cli": "opencode", "model": "opencode-go/deepseek-v4.1-flash"}
            },
            "phase": {"name": "awaitingResult"},
            "baseline": [{"name": "tests", "passed": true, "failedBefore": false, "outputTail": "ok", "durationMs": 3}],
            "change": {
                "id": "cambio",
                "title": "Cambio",
                "skipSpecs": true,
                "tasks": [{"title": "Uno", "instructions": "Hazlo.", "files": ["src/app.js"], "commit": "abc"}]
            },
            "result": {
                "files": [{"path": "src/app.js", "status": "modified"}],
                "modifiedTests": [],
                "extendedTests": [],
                "checks": [{"name": "tests", "passed": true, "failedBefore": false, "outputTail": "ok", "durationMs": 5}]
            }
        }"#;
        fs::write(run_dir.join("run.json"), literal).unwrap();
        let run = store.load(id).unwrap();
        assert_eq!(run.kind, crate::model::RunKind::Change);
        assert!(!run.baseline_pending);
        assert!(!run.spec_unreviewed);
        assert!(run.reproduction.is_none());
        assert!(run.knowledge.is_none());
        assert!(run.skills.is_empty());
        assert!(run.agents.is_empty());
        assert!(run.pushed.is_none());
        assert!(run.pull_request.is_none());
        assert!(run.corrects.is_none());
        assert_eq!(run.pull_branch(), format!("harness/{}", run.id));
        assert!(run.project.documents.is_empty());
        assert!(run.project.document_exclusions.is_empty());
        assert!(!run.baseline[0].timed_out);
        let change = run.change.unwrap();
        assert!(change.sources.is_empty());
        assert!(change.conflicts.is_empty());
        assert!(change.diagnosis.is_none());
        assert!(change.no_reproduction_reason.is_none());
        assert!(change.tasks[0].reproduces.is_empty());
        assert!(!change.tasks[0].may_edit_reproduction);
        assert_eq!(change.tasks[0].agent, None);
        let result = run.result.unwrap();
        assert!(!result.reproduction_changed);
        assert!(!result.checks[0].timed_out);
        assert!(!run.retry_edits);
        assert!(run.project.checks.is_empty());
    }

    #[test]
    fn correction_se_guarda_y_se_lee() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let id = "20261224-101112-a1b2";
        let mut run = sample_run(id, "2026-12-24T10:11:12Z");
        let correction = crate::model::Correction {
            run_id: "20261224-090000-aaaa".to_owned(),
            remote: "origin".to_owned(),
            repo: "O/R".to_owned(),
            number: 7,
            url: "https://github.com/O/R/pull/7".to_owned(),
            branch: "harness/20261224-090000-aaaa".to_owned(),
        };
        run.corrects = Some(correction.clone());
        store.create(&run).unwrap();
        let loaded = store.load(id).unwrap();
        assert_eq!(loaded.corrects, Some(correction));
        assert_eq!(loaded.pull_branch(), "harness/20261224-090000-aaaa");
    }

    #[test]
    fn skills_json_se_escribe_antes_que_run_json_y_no_cambia() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let id = "20261224-101112-a1b2";
        let run = sample_run(id, "2026-12-24T10:11:12Z");
        let snapshot = Snapshot {
            name: "Guía".to_owned(),
            description: "Descripción".to_owned(),
            instructions: "Hazlo.".to_owned(),
            documents: Vec::new(),
        };
        let mut skills = BTreeMap::new();
        skills.insert("abc".to_owned(), snapshot.clone());
        store.create_with_skills(&run, &skills).unwrap();

        let run_dir = store.run_dir(id).unwrap();
        let skills_path = run_dir.join("skills.json");
        assert_eq!(mode(&skills_path), 0o600);
        assert_eq!(store.load_skills(id).unwrap(), skills);
        let before = fs::read(&skills_path).unwrap();
        let entries: BTreeSet<String> = fs::read_dir(&run_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(entries.contains("skills.json"));
        assert!(!entries.iter().any(|name| name.ends_with(".tmp")));
        store.save(&run).unwrap();
        assert_eq!(fs::read(&skills_path).unwrap(), before);

        let again_id = "20261224-101113-a1b2";
        let again = sample_run(again_id, "2026-12-24T10:11:13Z");
        let again_dir = store.run_dir(again_id).unwrap();
        create_dir_0700(&again_dir).unwrap();
        fs::create_dir_all(again_dir.join("run.json")).unwrap();
        assert!(store.create_with_skills(&again, &skills).is_err());
        assert_eq!(store.load_skills(again_id).unwrap(), skills);
    }
}
