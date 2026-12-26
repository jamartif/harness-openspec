//! Ejecuciones en marcha: reservas por repositorio, trabajo en segundo plano y cierre.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use harness_agents::{locate, AgentRunner, SearchDirs};
use harness_core::{
    now_rfc3339, pull_request_text, usage_report, AgentOverride, ApprovalView, CoreError,
    Correction, Decision, Depth, DriftProgress, DriftReport, Engine, Event, EventKind, FindingRef,
    Models, NewRun, Phase, PullInfo, Pushed, ReviewStage, Run, RunKind, Scope, ScopeChoice,
    ScopeDecision, Store, UsageReport,
};
use harness_workspace::{
    branch_commit, create_github_repo, create_pull, failed_check_logs, find_pull, github_repo,
    list_remotes, pull_comments, push_base_if_empty, push_branch, strip_credentials, web_links,
    FailedCheck, GhCli, GhError, GhReason, GitHubRepo, NewPull, PullComment, PullRequest,
    PullState, PushError, PushReason, Remote, WebLinks,
};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::error::AppError;
use crate::projects::{
    ensure_data_dir, normalize_models, AddProjectResult, DocumentsReport, Project, ProjectBranches,
    ProjectStore,
};
use crate::work_items::SecretStores;

const START_BUSY: &str =
    "Ya hay una ejecución en marcha en este proyecto. Espera a que termine o ponla en pausa.";
const RESUME_BUSY: &str =
    "Ya hay una ejecución en marcha en este proyecto. Espera a que termine o ponla en pausa.";
const DECIDE_BUSY: &str =
    "Ya hay una ejecución en marcha en este proyecto. Espera a que termine o ponla en pausa.";
const RETRY_BUSY: &str =
    "Ya hay una ejecución en marcha en este proyecto. Espera a que termine o ponla en pausa.";
const REVISE_BUSY: &str =
    "Ya hay una ejecución en marcha en este proyecto. Espera a que termine o ponla en pausa.";
const DISCARD_BUSY: &str =
    "Hay una ejecución en marcha en este proyecto. Ponla en pausa antes de descartarla.";
const REMOVE_BUSY: &str =
    "Hay una ejecución en marcha en este proyecto. Ponla en pausa antes de quitar el proyecto.";
const BLANK_COMMENT: &str = "Escribe un comentario para pedir cambios.";
const DRIFT_BUSY: &str = "Ya se están comprobando las especificaciones de este proyecto.";
const REMOVE_DRIFT_BUSY: &str = "Se están comprobando las especificaciones de este proyecto. Cancela la comprobación antes de quitarlo.";
const NO_SPECS: &str =
    "Este proyecto todavía no tiene especificaciones. Se crean al entregar cambios.";
const UNREADABLE_REPORT: &str = "No se pudo leer el último informe. Vuelve a comprobar.";
const CLOSING: &str = "La aplicación se está cerrando y no acepta más trabajo.";
const CLEAN_BUSY: &str = "Hay una ejecución en marcha en este proyecto. No se puede limpiar ahora.";
const PUSH_BUSY: &str = "Ya hay una subida o una consulta a GitHub en marcha en esta ejecución.";
const PUSH_WRONG_PHASE: &str = "Solo se puede subir la rama de una ejecución entregada.";
const PUSH_SAVE_WAIT: Duration = Duration::from_secs(3);
const PUSH_SAVE_RETRY: Duration = Duration::from_millis(100);

/// Resumen de una ejecución para la lista de ejecuciones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub id: String,
    pub project_id: String,
    pub created_at: String,
    pub request: String,
    pub title: Option<String>,
    pub kind: RunKind,
    pub depth: Depth,
    pub phase: Phase,
    pub working: bool,
    pub task_count: usize,
    pub stopped: bool,
}

/// Lista de ejecuciones con avisos de las que no se pudieron leer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunList {
    pub items: Vec<RunSummary>,
    pub warnings: Vec<String>,
}

/// Informe de uso de un proyecto, con avisos de las ejecuciones ilegibles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUsage {
    pub report: UsageReport,
    pub warnings: Vec<String>,
}

/// Comprobación de especificaciones de un proyecto y su último informe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftState {
    pub working: bool,
    pub done: usize,
    /// 0 hasta conocerlo.
    pub total: usize,
    pub report: Option<DriftReport>,
    /// La rama de partida ya no está en el commit del informe.
    pub stale: bool,
    pub last_error: Option<String>,
}

/// Detalle de una ejecución y su estado en esta ventana.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDetails {
    pub run: Run,
    pub working: bool,
    pub working_since: Option<String>,
    pub last_error: Option<String>,
    pub pushing: bool,
}

/// Sucesos desde una posición del registro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunEvents {
    pub events: Vec<Event>,
    pub total: usize,
}

/// Decisión del usuario tal como la envía la ventana.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DecisionInput {
    Approve {
        tree: String,
    },
    RequestChanges {
        tree: String,
        comment: String,
        scope: ScopeInput,
        #[serde(default, rename = "skipReview")]
        skip_review: bool,
    },
    Review {
        tree: String,
    },
}

/// Alcance de una petición de cambios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScopeInput {
    Code,
    Spec,
}

impl DecisionInput {
    pub fn into_core(self) -> Result<Decision, AppError> {
        match self {
            DecisionInput::Approve { tree } => Ok(Decision::Approve { tree }),
            DecisionInput::Review { tree } => Ok(Decision::Review { tree }),
            DecisionInput::RequestChanges {
                tree,
                comment,
                scope,
                skip_review,
            } => {
                if comment.trim().is_empty() {
                    return Err(AppError::invalid_simple(BLANK_COMMENT));
                }
                let scope = match scope {
                    ScopeInput::Code => Scope::Code,
                    ScopeInput::Spec => Scope::Spec,
                };
                Ok(Decision::RequestChanges {
                    tree,
                    comment,
                    scope,
                    skip_review,
                })
            }
        }
    }
}

/// Decisión sobre el alcance tal como la envía la ventana.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ScopeDecisionInput {
    Approve {
        revision: u32,
        alternative: usize,
        answers: Vec<String>,
        #[serde(default)]
        comment: String,
    },
    RequestChanges {
        revision: u32,
        comment: String,
    },
}

impl ScopeDecisionInput {
    pub fn into_core(self) -> Result<ScopeChoice, AppError> {
        match self {
            ScopeDecisionInput::Approve {
                revision,
                alternative,
                answers,
                comment,
            } => Ok(ScopeChoice::Approve {
                revision,
                decision: ScopeDecision {
                    alternative,
                    answers,
                    comment,
                },
            }),
            ScopeDecisionInput::RequestChanges { revision, comment } => {
                if comment.trim().is_empty() {
                    return Err(AppError::invalid_simple(BLANK_COMMENT));
                }
                Ok(ScopeChoice::RequestChanges { revision, comment })
            }
        }
    }
}

/// Qué enlace guardado se quiere abrir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpenTarget {
    Branch,
    PullRequest,
}

#[cfg(test)]
type AfterWorkingHook = Arc<
    dyn Fn(&'static str) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
        + Send
        + Sync,
>;

struct Reservation {
    id: Option<String>,
    cancel: CancellationToken,
    working: bool,
    since: Option<String>,
}

struct DriftJob {
    cancel: CancellationToken,
    done: usize,
    total: usize,
}

struct PushJob {
    cancel: CancellationToken,
}

struct State {
    reservations: HashMap<PathBuf, Reservation>,
    last_errors: HashMap<String, String>,
    /// Comprobaciones de especificaciones en marcha, por proyecto.
    drifts: HashMap<String, DriftJob>,
    drift_errors: HashMap<String, String>,
    /// Subidas en marcha, por ejecución.
    pushes: HashMap<String, PushJob>,
    closing: bool,
}

impl State {
    fn last_error(&self, id: &str) -> Option<String> {
        self.last_errors.get(id).cloned()
    }
}

struct Inner {
    engine: Arc<Engine>,
    store: Store,
    projects: ProjectStore,
    home: PathBuf,
    secrets: SecretStores,
    state: Mutex<State>,
    done: Condvar,
    changes: tokio::sync::watch::Sender<u64>,
    #[cfg(test)]
    after_working_hook: Mutex<Option<AfterWorkingHook>>,
}

#[derive(Clone)]
pub struct RunManager {
    inner: Arc<Inner>,
}

struct ReservationGuard {
    inner: Arc<Inner>,
    key: PathBuf,
    token: CancellationToken,
    disarmed: bool,
}

impl ReservationGuard {
    fn mark_working(&mut self, id: &str) -> Result<(), AppError> {
        let since = now_rfc3339().map_err(AppError::from)?;
        let mut state = lock_state(&self.inner);
        let Some(slot) = state.reservations.get_mut(&self.key) else {
            return Ok(());
        };
        slot.id = Some(id.to_owned());
        slot.working = true;
        slot.since = Some(since);
        state.last_errors.remove(id);
        drop(state);
        bump_changes(&self.inner);
        Ok(())
    }

    fn finish(mut self, last_error: Option<String>) {
        self.release(last_error, None);
    }

    fn finish_clean(mut self, clear_id: Option<&str>) {
        self.release(None, clear_id);
    }

    fn release(&mut self, last_error: Option<String>, clear_id: Option<&str>) {
        if self.disarmed {
            return;
        }
        self.disarmed = true;
        let mut state = lock_state(&self.inner);
        let id = state
            .reservations
            .get(&self.key)
            .and_then(|reservation| reservation.id.clone());
        if let Some(error) = last_error {
            if let Some(id) = id {
                state.last_errors.insert(id, error);
            }
        }
        if let Some(clear_id) = clear_id {
            state.last_errors.remove(clear_id);
        }
        state.reservations.remove(&self.key);
        drop(state);
        self.inner.done.notify_all();
        bump_changes(&self.inner);
    }
}

impl Drop for ReservationGuard {
    fn drop(&mut self) {
        self.release(None, None);
    }
}

struct DriftGuard {
    inner: Arc<Inner>,
    project_id: String,
    token: CancellationToken,
}

impl DriftGuard {
    fn progress(&self, progress: DriftProgress) {
        let mut state = lock_state(&self.inner);
        if let Some(job) = state.drifts.get_mut(&self.project_id) {
            job.done = progress.done;
            job.total = progress.total;
        }
    }

    fn finish(self, last_error: Option<String>) {
        if let Some(error) = last_error {
            lock_state(&self.inner)
                .drift_errors
                .insert(self.project_id.clone(), error);
        }
    }
}

impl Drop for DriftGuard {
    fn drop(&mut self) {
        lock_state(&self.inner).drifts.remove(&self.project_id);
        self.inner.done.notify_all();
        bump_changes(&self.inner);
    }
}

struct PushGuard {
    inner: Arc<Inner>,
    id: String,
    token: CancellationToken,
}

impl Drop for PushGuard {
    fn drop(&mut self) {
        lock_state(&self.inner).pushes.remove(&self.id);
        self.inner.done.notify_all();
        bump_changes(&self.inner);
    }
}

fn insert_push(inner: &Arc<Inner>, state: &mut State, id: &str) -> Result<PushGuard, AppError> {
    if state.closing {
        return Err(AppError::busy(CLOSING));
    }
    if state.pushes.contains_key(id) {
        return Err(AppError::busy(PUSH_BUSY));
    }
    let token = CancellationToken::new();
    state.pushes.insert(
        id.to_owned(),
        PushJob {
            cancel: token.clone(),
        },
    );
    Ok(PushGuard {
        inner: inner.clone(),
        id: id.to_owned(),
        token,
    })
}

/// Texto propuesto y destino de la pull request, antes de crearla.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestDraft {
    pub title: String,
    pub body: String,
    pub repo: String,
    pub base: String,
    pub head: String,
    pub problem: Option<PullRequestProblem>,
}

/// Comentarios pendientes de la pull request y si se puede partir de su rama.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestComments {
    pub number: u64,
    pub repo: String,
    pub open: bool,
    pub up_to_date: bool,
    pub truncated: bool,
    pub comments: Vec<PullComment>,
    pub failed_checks: Vec<FailedCheck>,
    pub checks_pending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PullRequestProblem {
    NotInstalled,
}

const PULL_TITLE_MAX: usize = 256;
const PULL_BODY_MAX: usize = 60_000;
const PULL_NOT_PUSHED: &str = "Sube antes la rama para crear la pull request.";
const PULL_NOT_GITHUB: &str = "La rama no se ha subido a un repositorio de GitHub.";
const PULL_NOT_CREATED: &str = "Esta rama todavía no tiene una pull request.";
const PULL_CLOSED: &str = "La pull request ya no está abierta.";
const PULL_OTHER_COMMITS: &str = "La rama de la pull request tiene otros commits que la de tu repositorio. Si ya subiste una corrección, sigue desde ella.";
const PULL_MISSING: &str =
    "GitHub no encuentra la pull request de esta rama. Se conserva lo último que se supo.";

fn gh_cli(dirs: &SearchDirs) -> Option<GhCli> {
    Some(GhCli {
        program: locate("gh", dirs)?,
        search_path: std::env::join_paths(dirs.as_slice()).ok()?,
    })
}

fn required_gh(dirs: &SearchDirs, repo: &str) -> Result<GhCli, AppError> {
    gh_cli(dirs).ok_or_else(|| {
        gh_error(
            GhError {
                reason: GhReason::NotInstalled,
                detail: String::new(),
            },
            repo,
        )
    })
}

fn gh_error(error: GhError, repo: &str) -> AppError {
    let reason = match error.reason {
        GhReason::NotInstalled => {
            "No se encuentra la CLI de GitHub (gh). Instálala e inicia sesión con gh auth login."
                .to_owned()
        }
        GhReason::Auth => {
            "GitHub no reconoce tu sesión. Ejecuta gh auth login y vuelve a intentarlo.".to_owned()
        }
        GhReason::NoAccess => format!(
            "Tu cuenta de GitHub no tiene acceso a {repo} o no puede crear pull requests ahí."
        ),
        GhReason::NoChanges => {
            "La rama no tiene cambios respecto a la de destino, así que no hay nada que proponer."
                .to_owned()
        }
        GhReason::BaseMissing => {
            format!("La rama de destino no está en {repo}. Súbela y vuelve a intentarlo.")
        }
        GhReason::Network => {
            "No se ha podido conectar con GitHub. Comprueba la red y vuelve a intentarlo."
                .to_owned()
        }
        GhReason::TimedOut => "GitHub ha tardado demasiado en responder.".to_owned(),
        GhReason::Cancelled => "Se ha cancelado la consulta a GitHub.".to_owned(),
        GhReason::NameTaken => {
            format!("Ya tienes un repositorio «{repo}» en GitHub. Elige otro nombre.")
        }
        GhReason::Other => "GitHub ha rechazado la petición.".to_owned(),
    };
    let detail = error.detail.trim();
    if detail.is_empty() {
        AppError::other(reason)
    } else {
        AppError::other(format!("{reason}\n{detail}"))
    }
}

/// Enlace guardado en la ejecución para abrir la rama o la pull request.
pub fn pushed_link(run: &Run, target: OpenTarget) -> Result<String, AppError> {
    if let (OpenTarget::PullRequest, Some(info)) = (target, run.pull_request.as_ref()) {
        return checked_link(&info.pull.url);
    }
    let Some(pushed) = run.pushed.as_ref() else {
        return Err(AppError::other("Todavía no se ha subido la rama."));
    };
    let Some(links) = pushed.links.as_ref() else {
        return Err(AppError::other("Esta subida no tiene enlaces para abrir."));
    };
    let link = match target {
        OpenTarget::Branch => &links.branch,
        OpenTarget::PullRequest => &links.pull_request,
    };
    checked_link(link)
}

fn checked_link(link: &str) -> Result<String, AppError> {
    if !link.starts_with("https://") || link.chars().any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(AppError::other("El enlace guardado no es válido."));
    }
    Ok(link.to_owned())
}

fn push_reason_message(remote: &str, reason: PushReason) -> String {
    let remote = strip_credentials(remote);
    match reason {
        PushReason::Auth => format!(
            "Git no ha podido iniciar sesión en «{remote}». Comprueba tu sesión y vuelve a intentarlo."
        ),
        PushReason::Rejected => {
            format!("«{remote}» ya tiene esa rama con otro contenido. No se ha sobrescrito.")
        }
        PushReason::Refused => format!("«{remote}» no ha aceptado la rama."),
        PushReason::Network => format!("No se ha podido conectar con «{remote}»."),
        PushReason::Hook => "Un hook de tu repositorio ha impedido subir la rama.".to_owned(),
        PushReason::BranchMissing => "La rama ya no está en tu repositorio.".to_owned(),
        PushReason::TimedOut => "La subida ha tardado demasiado y se ha detenido.".to_owned(),
        PushReason::Cancelled => "La subida se ha cancelado.".to_owned(),
        PushReason::Other => "No se ha podido subir la rama.".to_owned(),
    }
}

/// Se llama con el estado bloqueado, para mirar y reservar de una vez.
fn insert_drift(
    inner: &Arc<Inner>,
    state: &mut State,
    project_id: &str,
    busy_message: &str,
) -> Result<DriftGuard, AppError> {
    if state.closing {
        return Err(AppError::busy(CLOSING));
    }
    if state.drifts.contains_key(project_id) {
        return Err(AppError::busy(busy_message));
    }
    let token = CancellationToken::new();
    state.drifts.insert(
        project_id.to_owned(),
        DriftJob {
            cancel: token.clone(),
            done: 0,
            total: 0,
        },
    );
    Ok(DriftGuard {
        inner: inner.clone(),
        project_id: project_id.to_owned(),
        token,
    })
}

/// Se llama con el estado bloqueado.
fn insert_reservation(
    inner: &Arc<Inner>,
    state: &mut State,
    repo: &Path,
    id: Option<String>,
    busy_message: &str,
) -> Result<ReservationGuard, AppError> {
    if state.closing {
        return Err(AppError::busy(CLOSING));
    }
    if state.reservations.contains_key(repo) {
        return Err(AppError::busy(busy_message));
    }
    let token = CancellationToken::new();
    state.reservations.insert(
        repo.to_path_buf(),
        Reservation {
            id,
            cancel: token.clone(),
            working: false,
            since: None,
        },
    );
    Ok(ReservationGuard {
        inner: inner.clone(),
        key: repo.to_path_buf(),
        token,
        disarmed: false,
    })
}

fn lock_state(inner: &Inner) -> MutexGuard<'_, State> {
    match inner.state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn bump_changes(inner: &Inner) {
    inner.changes.send_modify(|version| {
        *version = version.wrapping_add(1);
    });
}

/// Al entregar la primera versión de un proyecto nuevo, sus comandos pasan a la configuración.
fn finish_first_version(inner: &Inner, run: &Run) -> Result<(), AppError> {
    if run.kind == RunKind::Project && run.phase == Phase::Delivered {
        inner.projects.finish_first_version(&run.project)?;
    }
    Ok(())
}

fn is_working_phase(phase: &Phase) -> bool {
    matches!(
        phase,
        Phase::Preparing
            | Phase::Scoping
            | Phase::Drafting
            | Phase::ReviewingSpec
            | Phase::Implementing { .. }
            | Phase::ReviewingDiff
            | Phase::Delivering
    )
}

fn is_stopped(phase: &Phase, working: bool, has_last_error: bool) -> bool {
    !working && has_last_error && is_working_phase(phase)
}

type RetryChoices = (Option<Models>, Option<Vec<AgentOverride>>);

/// Valida juntos los modelos de cada función y los de los agentes propios.
fn validate_retry(
    mut models: Option<Models>,
    mut agents: Option<Vec<AgentOverride>>,
) -> Result<RetryChoices, AppError> {
    let mut fields = std::collections::BTreeMap::new();
    if let Some(models) = models.as_mut() {
        normalize_models(models, &mut fields);
    }
    if let Some(agents) = agents.as_mut() {
        crate::agents::normalize_overrides(agents, &mut fields);
    }
    if !fields.is_empty() {
        return Err(AppError::invalid("Revisa los modelos marcados.", fields));
    }
    Ok((models, agents))
}

impl RunManager {
    pub fn new(
        root: impl AsRef<Path>,
        runner: Arc<dyn AgentRunner>,
        dirs: SearchDirs,
    ) -> Result<Self, AppError> {
        let root = root.as_ref();
        let home = std::env::var_os("HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("no-home"));
        Self::with_home(root, runner, dirs, home, SecretStores::keychain())
    }

    pub fn with_home(
        root: impl AsRef<Path>,
        runner: Arc<dyn AgentRunner>,
        dirs: SearchDirs,
        home: impl Into<PathBuf>,
        secrets: SecretStores,
    ) -> Result<Self, AppError> {
        let root = root.as_ref();
        ensure_data_dir(root)?;
        let store = Store::new(root);
        let projects = ProjectStore::new(root);
        let engine = Arc::new(Engine::new(store.clone(), runner, dirs));
        let (changes, _) = tokio::sync::watch::channel(0);
        Ok(Self {
            inner: Arc::new(Inner {
                engine,
                store,
                projects,
                home: home.into(),
                secrets,
                state: Mutex::new(State {
                    reservations: HashMap::new(),
                    last_errors: HashMap::new(),
                    drifts: HashMap::new(),
                    drift_errors: HashMap::new(),
                    pushes: HashMap::new(),
                    closing: false,
                }),
                done: Condvar::new(),
                changes,
                #[cfg(test)]
                after_working_hook: Mutex::new(None),
            }),
        })
    }

    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    pub fn projects(&self) -> &ProjectStore {
        &self.inner.projects
    }

    pub fn home(&self) -> &Path {
        &self.inner.home
    }

    #[cfg(test)]
    pub(crate) fn set_after_working_hook(&self, hook: Option<AfterWorkingHook>) {
        let mut slot = match self.inner.after_working_hook.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *slot = hook;
    }

    #[cfg(test)]
    pub(crate) async fn wait_idle_for_test(&self, id: &str) {
        let mut changes = self.inner.changes.subscribe();
        loop {
            let idle = {
                let state = lock_state(&self.inner);
                !state
                    .reservations
                    .values()
                    .any(|reservation| reservation.id.as_deref() == Some(id))
            };
            if idle {
                return;
            }
            changes.changed().await.unwrap();
        }
    }

    async fn after_working(&self, label: &'static str) {
        #[cfg(test)]
        {
            let hook = {
                let slot = match self.inner.after_working_hook.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                slot.clone()
            };
            if let Some(hook) = hook {
                hook(label).await;
            }
        }
        #[cfg(not(test))]
        let _ = label;
    }

    fn reserve(
        &self,
        repo: &Path,
        id: Option<String>,
        busy_message: &str,
    ) -> Result<ReservationGuard, AppError> {
        let mut state = lock_state(&self.inner);
        insert_reservation(&self.inner, &mut state, repo, id, busy_message)
    }

    fn launch_advance(guard: ReservationGuard, id: String) {
        let cancel = guard.token.clone();
        let inner = guard.inner.clone();
        tokio::spawn(async move {
            let result = inner.engine.advance(&id, &cancel, &|_| {}).await;
            let error = match result {
                Ok(run) => finish_first_version(&inner, &run)
                    .err()
                    .map(|err| err.message),
                Err(CoreError::Cancelled) => None,
                Err(err) => Some(AppError::from(err).message),
            };
            guard.finish(error);
        });
    }

    // -----------------------------------------------------------------------
    // Proyectos
    // -----------------------------------------------------------------------

    pub async fn list_projects(&self) -> Result<Vec<Project>, AppError> {
        self.inner.projects.list()
    }

    pub async fn add_project(&self, path: &str) -> Result<AddProjectResult, AppError> {
        let result = self.inner.projects.add(path).await?;
        bump_changes(&self.inner);
        Ok(result)
    }

    pub async fn create_project(&self, parent: &str, name: &str) -> Result<Project, AppError> {
        let project = self.inner.projects.create(parent, name).await?;
        bump_changes(&self.inner);
        Ok(project)
    }

    pub async fn project_branches(&self, id: &str) -> Result<ProjectBranches, AppError> {
        self.inner.projects.branches(id).await
    }

    pub async fn suggest_commands(
        &self,
        id: &str,
    ) -> Result<crate::projects::CommandSuggestion, AppError> {
        self.inner.projects.suggest_commands(id).await
    }

    pub async fn update_project(&self, project: Project) -> Result<Project, AppError> {
        self.inner.projects.update(project).await
    }

    pub async fn check_documents(
        &self,
        documents: Vec<String>,
        exclusions: Vec<String>,
    ) -> Result<DocumentsReport, AppError> {
        self.inner
            .projects
            .check_documents(&documents, &exclusions)
            .await
    }

    pub async fn remove_project(&self, id: &str) -> Result<(), AppError> {
        let project = self.inner.projects.get(id)?;
        let (guard, drift) = {
            let mut state = lock_state(&self.inner);
            let drift = insert_drift(&self.inner, &mut state, id, REMOVE_DRIFT_BUSY)?;
            let repo = &project.config.repo;
            match insert_reservation(&self.inner, &mut state, repo, None, REMOVE_BUSY) {
                Ok(guard) => (guard, drift),
                Err(err) => {
                    // La reserva se suelta al caer, y para eso necesita el estado.
                    drop(state);
                    drop(drift);
                    return Err(err);
                }
            }
        };
        self.inner.projects.remove(id)?;
        // El proyecto ya no está; si algo queda, no se puede hacer nada con ello.
        let _ = self.inner.store.remove_drift(id);
        lock_state(&self.inner).drift_errors.remove(id);
        drop(drift);
        guard.finish_clean(None);
        crate::work_items::forget_project(&self.inner.secrets, &project).await;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Tareas externas
    // -----------------------------------------------------------------------

    pub async fn work_items_status(
        &self,
        project_id: &str,
        provider: harness_work_items::Provider,
    ) -> Result<crate::work_items::WorkItemsStatus, AppError> {
        crate::work_items::status(
            &self.inner.projects,
            &self.inner.secrets,
            project_id,
            provider,
        )
        .await
    }

    pub async fn connect_work_items(
        &self,
        project_id: &str,
        provider: harness_work_items::Provider,
        input: &crate::work_items::ConnectionInput,
    ) -> Result<crate::work_items::WorkItemsStatus, AppError> {
        crate::work_items::connect(
            &self.inner.projects,
            &self.inner.secrets,
            project_id,
            provider,
            input,
        )
        .await
    }

    pub async fn disconnect_work_items(
        &self,
        project_id: &str,
        provider: harness_work_items::Provider,
    ) -> Result<crate::work_items::WorkItemsStatus, AppError> {
        crate::work_items::disconnect(
            &self.inner.projects,
            &self.inner.secrets,
            project_id,
            provider,
        )
        .await
    }

    pub async fn search_work_items(
        &self,
        project_id: &str,
        provider: harness_work_items::Provider,
        query: &str,
        include_closed: bool,
    ) -> Result<Vec<harness_work_items::WorkItemSummary>, AppError> {
        crate::work_items::search(
            &self.inner.projects,
            &self.inner.secrets,
            project_id,
            provider,
            query,
            include_closed,
        )
        .await
    }

    pub async fn get_work_item(
        &self,
        project_id: &str,
        provider: harness_work_items::Provider,
        work_item_id: u64,
    ) -> Result<crate::work_items::ImportedWorkItem, AppError> {
        crate::work_items::read(
            &self.inner.projects,
            &self.inner.secrets,
            project_id,
            provider,
            work_item_id,
        )
        .await
    }

    // -----------------------------------------------------------------------
    // Agentes propios
    // -----------------------------------------------------------------------

    pub async fn agent_templates(
        &self,
        project_id: &str,
    ) -> Result<Vec<harness_core::AgentTemplate>, AppError> {
        crate::agents::agent_templates(
            &self.inner.projects,
            self.inner.projects.root().to_path_buf(),
            &self.inner.home,
            project_id,
        )
        .await
    }

    pub fn save_agent(
        &self,
        project_id: &str,
        agent: crate::agents::AgentInput,
    ) -> Result<Vec<crate::agents::ProjectAgent>, AppError> {
        crate::agents::save_agent(&self.inner.projects, project_id, agent)
    }

    pub fn delete_agent(
        &self,
        project_id: &str,
        id: &str,
    ) -> Result<Vec<crate::agents::ProjectAgent>, AppError> {
        crate::agents::delete_agent(&self.inner.projects, project_id, id)
    }

    // -----------------------------------------------------------------------
    // Skills
    // -----------------------------------------------------------------------

    pub async fn project_skills(
        &self,
        project_id: &str,
    ) -> Result<crate::skills::ProjectSkills, AppError> {
        crate::skills::project_skills(
            &self.inner.projects,
            self.inner.projects.root(),
            &self.inner.home,
            project_id,
        )
        .await
    }

    pub async fn read_skill(
        &self,
        project_id: &str,
        id: &str,
        version: crate::skills::SkillReadVersion,
    ) -> Result<harness_core::Snapshot, AppError> {
        crate::skills::read_skill(
            &self.inner.projects,
            self.inner.projects.root(),
            &self.inner.home,
            project_id,
            id,
            version,
        )
        .await
    }

    pub async fn activate_skill(
        &self,
        project_id: &str,
        id: &str,
        hash: &str,
        roles: Vec<harness_core::Role>,
        include_documents: bool,
    ) -> Result<Vec<crate::skills::ProjectSkill>, AppError> {
        crate::skills::activate_skill(
            &self.inner.projects,
            self.inner.projects.root(),
            &self.inner.home,
            project_id,
            id,
            hash,
            roles,
            include_documents,
        )
        .await
    }

    pub async fn deactivate_skill(
        &self,
        project_id: &str,
        id: &str,
    ) -> Result<Vec<crate::skills::ProjectSkill>, AppError> {
        crate::skills::deactivate_skill(
            &self.inner.projects,
            self.inner.projects.root(),
            &self.inner.home,
            project_id,
            id,
        )
        .await
    }

    pub async fn save_own_skill(
        &self,
        id: Option<String>,
        name: String,
        description: String,
        instructions: String,
    ) -> Result<String, AppError> {
        crate::skills::save_own_skill(
            self.inner.projects.root(),
            id,
            name,
            description,
            instructions,
        )
        .await
    }

    pub async fn import_skill(&self, path: &str) -> Result<String, AppError> {
        crate::skills::import_skill(self.inner.projects.root(), path).await
    }

    pub async fn delete_own_skill(&self, id: &str) -> Result<(), AppError> {
        crate::skills::delete_own_skill(self.inner.projects.root(), id).await
    }

    // -----------------------------------------------------------------------
    // Comprobación de especificaciones
    // -----------------------------------------------------------------------

    pub async fn start_drift(&self, id: &str) -> Result<(), AppError> {
        self.inner.projects.get(id)?;
        let guard = {
            let mut state = lock_state(&self.inner);
            let guard = insert_drift(&self.inner, &mut state, id, DRIFT_BUSY)?;
            state.drift_errors.remove(id);
            guard
        };
        // Se vuelve a leer: pudieron quitarlo o cambiarlo antes de reservar.
        let project = self.inner.projects.get(id)?;
        bump_changes(&self.inner);
        tokio::spawn(async move {
            let result = guard
                .inner
                .engine
                .check_drift(
                    &guard.project_id,
                    &project.config,
                    project.models.reviewer.clone(),
                    &guard.token,
                    &|progress| guard.progress(progress),
                )
                .await;
            let error = match result {
                Ok(_) | Err(CoreError::Cancelled) => None,
                Err(CoreError::NoSpecs) => Some(NO_SPECS.to_owned()),
                Err(err) => Some(AppError::from(err).message),
            };
            guard.finish(error);
        });
        Ok(())
    }

    /// Cancela la comprobación en marcha y espera a que termine.
    pub async fn cancel_drift(&self, id: &str) -> Result<(), AppError> {
        let mut changes = self.inner.changes.subscribe();
        loop {
            match lock_state(&self.inner).drifts.get(id) {
                Some(job) => job.cancel.cancel(),
                None => return Ok(()),
            }
            if changes.changed().await.is_err() {
                return Ok(());
            }
        }
    }

    pub async fn drift_state(&self, id: &str) -> Result<DriftState, AppError> {
        let project = self.inner.projects.get(id)?;
        let (job, mut last_error) = {
            let state = lock_state(&self.inner);
            let job = state.drifts.get(id).map(|job| (job.done, job.total));
            (job, state.drift_errors.get(id).cloned())
        };
        let working = job.is_some();
        let (done, total) = job.unwrap_or_default();
        let report = match self.inner.store.load_drift_report(id) {
            Ok(report) => report,
            Err(_) => {
                if !working {
                    last_error.get_or_insert_with(|| UNREADABLE_REPORT.to_owned());
                }
                None
            }
        };
        let mut stale = false;
        if let Some(report) = report.as_ref().filter(|_| !working) {
            let config = &project.config;
            if let Ok(commit) = branch_commit(&config.repo, &config.base_branch).await {
                stale = commit != report.commit || config.base_branch != report.branch;
            }
        }
        Ok(DriftState {
            working,
            done,
            total,
            report,
            stale,
            last_error,
        })
    }

    // -----------------------------------------------------------------------
    // Arranque y cierre
    // -----------------------------------------------------------------------

    /// Recorre las ejecuciones antes de aceptar comandos y devuelve las entregadas por limpiar.
    pub fn recover(&self) -> Vec<String> {
        let delivered = self.inner.engine.recover();
        // La app pudo cerrarse entre la entrega y el guardado de los comandos.
        if let Ok((runs, _)) = self.inner.store.list() {
            for run in &runs {
                let _ = finish_first_version(&self.inner, run);
            }
        }
        delivered
    }

    /// Canal que avisa de cada cambio de estado de las ejecuciones.
    pub fn subscribe_changes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.inner.changes.subscribe()
    }

    /// Limpia en segundo plano las entregadas devueltas por `recover`, con reserva.
    pub async fn clean_delivered(&self, ids: Vec<String>) {
        for id in ids {
            let _ = self.clean(&id).await;
        }
    }

    pub async fn clean(&self, id: &str) -> Result<(), AppError> {
        let snapshot = self.inner.store.load(id)?;
        let guard = self.reserve(&snapshot.project.repo, Some(id.to_owned()), CLEAN_BUSY)?;
        self.inner.engine.clean(id).await?;
        guard.finish_clean(Some(id));
        Ok(())
    }

    /// Cierra: rechaza reservas nuevas, cancela todo y espera como mucho `timeout`.
    pub fn shutdown(&self, timeout: Duration) {
        let mut state = lock_state(&self.inner);
        state.closing = true;
        let tokens: Vec<CancellationToken> = state
            .reservations
            .values()
            .map(|reservation| reservation.cancel.clone())
            .chain(state.drifts.values().map(|job| job.cancel.clone()))
            .chain(state.pushes.values().map(|job| job.cancel.clone()))
            .collect();
        for token in tokens {
            token.cancel();
        }
        let deadline = Instant::now() + timeout;
        let busy = |state: &State| {
            !state.reservations.is_empty() || !state.drifts.is_empty() || !state.pushes.is_empty()
        };
        while busy(&state) {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let remaining = deadline.saturating_duration_since(now);
            let (guard, outcome) = match self.inner.done.wait_timeout(state, remaining) {
                Ok(pair) => pair,
                Err(poisoned) => poisoned.into_inner(),
            };
            state = guard;
            if outcome.timed_out() && busy(&state) {
                break;
            }
        }
        drop(state);
        bump_changes(&self.inner);
    }

    // -----------------------------------------------------------------------
    // Consultas
    // -----------------------------------------------------------------------

    pub async fn list_runs(&self) -> Result<RunList, AppError> {
        let projects: HashMap<PathBuf, String> = self
            .inner
            .projects
            .list()?
            .into_iter()
            .map(|project| (project.config.repo, project.id))
            .collect();
        let (working_ids, last_errors) = {
            let state = lock_state(&self.inner);
            let working_ids: HashSet<String> = state
                .reservations
                .values()
                .filter(|reservation| reservation.working)
                .filter_map(|reservation| reservation.id.clone())
                .collect();
            (working_ids, state.last_errors.clone())
        };
        self.after_working("list_runs").await;
        let (runs, warnings) = self.inner.store.list()?;
        let mut items = Vec::new();
        for run in runs {
            let Some(project_id) = projects.get(&run.project.repo) else {
                continue;
            };
            let working = working_ids.contains(&run.id);
            let stopped = is_stopped(&run.phase, working, last_errors.contains_key(&run.id));
            let title = run.change.as_ref().map(|change| change.title.clone());
            let task_count = run
                .change
                .as_ref()
                .map(|change| change.tasks.len())
                .unwrap_or(0);
            items.push(RunSummary {
                id: run.id,
                project_id: project_id.clone(),
                created_at: run.created_at,
                request: run.request,
                title,
                kind: run.kind,
                depth: run.depth,
                phase: run.phase,
                working,
                task_count,
                stopped,
            });
        }
        Ok(RunList { items, warnings })
    }

    pub async fn project_usage(&self, id: &str) -> Result<ProjectUsage, AppError> {
        let repo = self.inner.projects.get(id)?.config.repo;
        let checks = self.inner.store.drift_calls(id)?;
        let (mut runs, warnings) = self.inner.store.list()?;
        runs.retain(|run| run.project.repo == repo);
        Ok(ProjectUsage {
            report: usage_report(&runs, &checks),
            warnings,
        })
    }

    pub async fn get_run(&self, id: &str) -> Result<RunDetails, AppError> {
        let (working, working_since, last_error, pushing) = {
            let state = lock_state(&self.inner);
            let mut working = false;
            let mut working_since = None;
            for reservation in state.reservations.values() {
                if reservation.id.as_deref() == Some(id) {
                    working = reservation.working;
                    if working {
                        working_since = reservation.since.clone();
                    }
                    break;
                }
            }
            (
                working,
                working_since,
                state.last_error(id),
                state.pushes.contains_key(id),
            )
        };
        self.after_working("get_run").await;
        let run = self.inner.store.load(id)?;
        Ok(RunDetails {
            run,
            working,
            working_since,
            last_error,
            pushing,
        })
    }

    pub async fn run_events(&self, id: &str, after: usize) -> Result<RunEvents, AppError> {
        self.inner.store.load(id)?;
        let all = self.inner.store.events(id)?;
        let total = all.len();
        let events = if after >= total {
            Vec::new()
        } else {
            all.into_iter().skip(after).collect()
        };
        Ok(RunEvents { events, total })
    }

    pub async fn approval_view(&self, id: &str) -> Result<ApprovalView, AppError> {
        self.inner
            .engine
            .approval_view(id)
            .await
            .map_err(AppError::from)
    }

    // -----------------------------------------------------------------------
    // Subida de la rama y enlaces
    // -----------------------------------------------------------------------

    pub async fn push_targets(&self, id: &str) -> Result<Vec<Remote>, AppError> {
        let run = self.inner.store.load(id)?;
        if run.phase != Phase::Delivered {
            return Err(AppError::wrong_phase(PUSH_WRONG_PHASE));
        }
        Ok(list_remotes(&run.project.repo).await)
    }

    pub async fn push_run(&self, id: &str, remote: &str) -> Result<(), AppError> {
        let run = self.inner.store.load(id)?;
        if run.phase != Phase::Delivered {
            return Err(AppError::wrong_phase(PUSH_WRONG_PHASE));
        }
        let guard = self.start_push(id)?;
        self.push_first(&run, remote, &guard).await
    }

    /// Sube la rama a su propio nombre. En un proyecto nuevo, antes sube la de partida si el
    /// remoto está vacío: sin ella no se podría crear la pull request.
    async fn push_first(&self, run: &Run, remote: &str, guard: &PushGuard) -> Result<(), AppError> {
        if run.kind == RunKind::Project {
            let base = &run.project.base_branch;
            let proc_dir = self.inner.store.procs_dir(&run.id).ok();
            let pushed = push_base_if_empty(
                &run.project.repo,
                remote,
                base,
                &guard.token,
                proc_dir.as_deref(),
            )
            .await
            .map_err(|error| self.push_failure(&run.id, remote, error))?;
            if pushed {
                let _ = self.inner.store.append_event(
                    &run.id,
                    EventKind::Info,
                    &format!("Rama {base} subida a {}", strip_credentials(remote)),
                );
            }
        }
        let target = format!("harness/{}", run.id);
        self.push_delivered(run, remote, &target, None, guard).await
    }

    /// Crea en GitHub el repositorio privado de un proyecto nuevo y sube sus dos ramas.
    pub async fn create_repository(
        &self,
        id: &str,
        name: &str,
        dirs: &SearchDirs,
    ) -> Result<(), AppError> {
        let run = self.inner.store.load(id)?;
        if run.phase != Phase::Delivered {
            return Err(AppError::wrong_phase(PUSH_WRONG_PHASE));
        }
        if run.kind != RunKind::Project {
            return Err(AppError::other(
                "Solo se puede crear el repositorio de un proyecto nuevo.",
            ));
        }
        let name = name.trim();
        let guard = self.start_push(id)?;
        if !list_remotes(&run.project.repo).await.is_empty() {
            return Err(AppError::other(
                "El proyecto ya tiene un remoto. Usa «Subir rama».",
            ));
        }
        let cli = required_gh(dirs, name)?;
        let proc_dir = self.inner.store.procs_dir(id).ok();
        if let Err(error) = create_github_repo(
            &cli,
            &run.project.repo,
            name,
            &guard.token,
            proc_dir.as_deref(),
        )
        .await
        {
            let error = gh_error(error, name);
            let reason = error.message.lines().next().unwrap_or_default().to_owned();
            let _ = self
                .inner
                .store
                .append_event(id, EventKind::Warning, &reason);
            return Err(error);
        }
        let _ = self.inner.store.append_event(
            id,
            EventKind::Info,
            &format!("Repositorio privado «{name}» creado en GitHub"),
        );
        self.push_first(&run, "origin", &guard).await
    }

    fn push_failure(&self, id: &str, remote: &str, error: PushError) -> AppError {
        let reason_message = push_reason_message(remote, error.reason);
        let _ = self
            .inner
            .store
            .append_event(id, EventKind::Warning, &reason_message);
        let detail = error.detail.trim();
        if detail.is_empty() {
            AppError::other(reason_message)
        } else {
            AppError::other(format!("{reason_message}\n{detail}"))
        }
    }

    /// Sube una corrección a la rama de su pull request o, con `separate`, a la suya.
    pub async fn push_correction(
        &self,
        id: &str,
        separate: bool,
        dirs: &SearchDirs,
    ) -> Result<(), AppError> {
        let run = self.inner.store.load(id)?;
        if run.phase != Phase::Delivered {
            return Err(AppError::wrong_phase(PUSH_WRONG_PHASE));
        }
        let Some(correction) = run.corrects.clone() else {
            return Err(AppError::other(
                "Esta petición no corrige una pull request.",
            ));
        };
        let guard = self.start_push(id)?;
        if separate {
            let target = format!("harness/{}", run.id);
            return self
                .push_delivered(&run, &correction.remote, &target, None, &guard)
                .await;
        }
        let repo = list_remotes(&run.project.repo)
            .await
            .into_iter()
            .find(|remote| remote.name == correction.remote)
            .and_then(|remote| github_repo(&remote.url))
            .filter(|repo| repo.slug().eq_ignore_ascii_case(&correction.repo))
            .ok_or_else(|| {
                AppError::other(format!(
                    "El remoto «{}» ya no apunta a {}.",
                    correction.remote, correction.repo
                ))
            })?;
        let slug = repo.slug();
        let cli = required_gh(dirs, &slug)?;
        let proc_dir = self.inner.store.procs_dir(id).ok();
        let pull = find_pull(
            &cli,
            &repo,
            &correction.branch,
            &guard.token,
            proc_dir.as_deref(),
        )
        .await
        .map_err(|error| gh_error(error, &slug))?
        .filter(|pull| pull.number == correction.number && pull.state == PullState::Open)
        .ok_or_else(|| {
            AppError::other(format!(
                "La pull request #{} ya no está abierta. Puedes subir la corrección como una rama aparte.",
                correction.number
            ))
        })?;
        self.push_delivered(
            &run,
            &correction.remote,
            &correction.branch,
            Some((pull, slug)),
            &guard,
        )
        .await
    }

    async fn push_delivered(
        &self,
        run: &Run,
        remote: &str,
        target: &str,
        pull: Option<(PullRequest, String)>,
        guard: &PushGuard,
    ) -> Result<(), AppError> {
        let id = run.id.as_str();
        let repo = run.project.repo.clone();
        let branch = format!("harness/{}", run.id);
        let proc_dir = self.inner.store.procs_dir(id).ok();
        let result = push_branch(
            &repo,
            remote,
            &branch,
            target,
            &guard.token,
            proc_dir.as_deref(),
        )
        .await;
        match result {
            Ok(commit) => {
                let url = list_remotes(&repo)
                    .await
                    .into_iter()
                    .find(|candidate| candidate.name == remote)
                    .map(|candidate| candidate.url);
                let links = url.and_then(|url| web_links(&url, target, &run.project.base_branch));
                let at = match now_rfc3339() {
                    Ok(at) => at,
                    Err(err) => {
                        self.warn_save_failure(id, remote, &err.to_string());
                        return Ok(());
                    }
                };
                self.save_pushed(id, remote, &commit, at, links, pull).await;
                Ok(())
            }
            Err(error) => Err(self.push_failure(id, remote, error)),
        }
    }

    async fn save_pushed(
        &self,
        id: &str,
        remote: &str,
        commit: &str,
        at: String,
        links: Option<WebLinks>,
        pull: Option<(PullRequest, String)>,
    ) {
        let remote = &strip_credentials(remote);
        let deadline = Instant::now() + PUSH_SAVE_WAIT;
        loop {
            match self.inner.store.lock(id) {
                Ok(lock) => {
                    let outcome: Result<(), CoreError> = (|| {
                        let mut run = self.inner.store.load(id)?;
                        run.pushed = Some(Pushed {
                            remote: remote.to_owned(),
                            commit: commit.to_owned(),
                            at: at.clone(),
                            links: links.clone(),
                        });
                        let message = match &pull {
                            Some((pull, repo)) => {
                                run.pull_request = Some(PullInfo {
                                    pull: pull.clone(),
                                    repo: repo.clone(),
                                    checked_at: at.clone(),
                                });
                                format!("Corrección subida a la pull request #{}", pull.number)
                            }
                            None => {
                                // Con rama propia deja de ser parte de la otra pull request.
                                run.corrects = None;
                                format!("Rama subida a {remote}")
                            }
                        };
                        self.inner.store.save(&run)?;
                        self.inner
                            .store
                            .append_event(id, EventKind::Info, &message)?;
                        Ok(())
                    })();
                    drop(lock);
                    if let Err(err) = outcome {
                        self.warn_save_failure(id, remote, &err.to_string());
                    }
                    return;
                }
                Err(CoreError::Busy) if Instant::now() < deadline => {
                    tokio::time::sleep(PUSH_SAVE_RETRY).await;
                }
                Err(CoreError::Busy) => {
                    self.warn_save_failure(id, remote, "el bloqueo sigue ocupado");
                    return;
                }
                Err(err) => {
                    self.warn_save_failure(id, remote, &err.to_string());
                    return;
                }
            }
        }
    }

    fn warn_save_failure(&self, id: &str, remote: &str, detail: &str) {
        let remote = strip_credentials(remote);
        let _ = self.inner.store.append_event(
            id,
            EventKind::Warning,
            &format!("La rama se ha subido a {remote}, pero no se pudo guardar: {detail}"),
        );
    }

    /// Ejecución entregada y repositorio de GitHub al que se subió su rama.
    async fn github_target(&self, id: &str) -> Result<(Run, GitHubRepo), AppError> {
        let run = self.inner.store.load(id)?;
        if run.phase != Phase::Delivered {
            return Err(AppError::wrong_phase(PULL_NOT_PUSHED));
        }
        let Some(pushed) = run.pushed.as_ref() else {
            return Err(AppError::other(PULL_NOT_PUSHED));
        };
        let repo = list_remotes(&run.project.repo)
            .await
            .into_iter()
            .find(|remote| remote.name == pushed.remote)
            .and_then(|remote| github_repo(&remote.url))
            .ok_or_else(|| AppError::other(PULL_NOT_GITHUB))?;
        Ok((run, repo))
    }

    pub async fn pull_request_draft(
        &self,
        id: &str,
        dirs: &SearchDirs,
    ) -> Result<PullRequestDraft, AppError> {
        let (run, repo) = self.github_target(id).await?;
        let (title, body) = pull_request_text(&run);
        Ok(PullRequestDraft {
            title,
            body,
            repo: repo.slug(),
            base: run.project.base_branch.clone(),
            head: format!("harness/{}", run.id),
            problem: gh_cli(dirs)
                .is_none()
                .then_some(PullRequestProblem::NotInstalled),
        })
    }

    pub async fn create_pull_request(
        &self,
        id: &str,
        title: &str,
        body: &str,
        draft: bool,
        dirs: &SearchDirs,
    ) -> Result<(), AppError> {
        let title = title.trim();
        if title.is_empty() || title.chars().any(char::is_control) {
            return Err(AppError::invalid_simple("Escribe el título en una línea."));
        }
        if title.chars().count() > PULL_TITLE_MAX || body.chars().count() > PULL_BODY_MAX {
            return Err(AppError::invalid_simple(
                "El título o la descripción son demasiado largos.",
            ));
        }
        let (run, repo) = self.github_target(id).await?;
        let slug = repo.slug();
        let guard = self.start_push(id)?;
        let result = match gh_cli(dirs) {
            Some(cli) => {
                let new = NewPull {
                    head: format!("harness/{}", run.id),
                    base: run.project.base_branch.clone(),
                    title: title.to_owned(),
                    body: body.to_owned(),
                    draft,
                };
                let proc_dir = self.inner.store.procs_dir(id).ok();
                create_pull(&cli, &repo, new, &guard.token, proc_dir.as_deref()).await
            }
            None => Err(GhError {
                reason: GhReason::NotInstalled,
                detail: String::new(),
            }),
        };
        match result {
            Ok(pull) => {
                let message = format!("Pull request #{} de {slug} creada o enlazada", pull.number);
                self.save_pull(id, pull, &slug, Some(&message)).await
            }
            Err(error) => {
                let error = gh_error(error, &slug);
                let reason = error.message.lines().next().unwrap_or_default().to_owned();
                let _ = self
                    .inner
                    .store
                    .append_event(id, EventKind::Warning, &reason);
                Err(error)
            }
        }
    }

    pub async fn refresh_pull_request(&self, id: &str, dirs: &SearchDirs) -> Result<(), AppError> {
        let (run, repo) = self.github_target(id).await?;
        let slug = repo.slug();
        let guard = self.start_push(id)?;
        let cli = required_gh(dirs, &slug)?;
        let proc_dir = self.inner.store.procs_dir(id).ok();
        let head = run.pull_branch();
        let found = find_pull(&cli, &repo, &head, &guard.token, proc_dir.as_deref())
            .await
            .map_err(|error| gh_error(error, &slug))?
            .ok_or_else(|| AppError::other(PULL_MISSING))?;
        self.save_pull(id, found, &slug, None).await
    }

    /// Consulta los comentarios pendientes y si la rama local sigue al día.
    async fn read_comments(
        &self,
        id: &str,
        dirs: &SearchDirs,
        with_logs: bool,
    ) -> Result<(Run, PullRequestComments), AppError> {
        let (run, repo) = self.github_target(id).await?;
        let Some(info) = run.pull_request.as_ref() else {
            return Err(AppError::other(PULL_NOT_CREATED));
        };
        let slug = repo.slug();
        let guard = self.start_push(id)?;
        let cli = required_gh(dirs, &slug)?;
        let proc_dir = self.inner.store.procs_dir(id).ok();
        let mut found = pull_comments(
            &cli,
            &repo,
            info.pull.number,
            &guard.token,
            proc_dir.as_deref(),
        )
        .await
        .map_err(|error| gh_error(error, &slug))?;
        if with_logs && found.state == PullState::Open {
            failed_check_logs(
                &cli,
                &repo,
                &mut found.failed_checks,
                &guard.token,
                proc_dir.as_deref(),
            )
            .await;
        }
        let local = branch_commit(&run.project.repo, &format!("harness/{}", run.id))
            .await
            .ok();
        let comments = PullRequestComments {
            number: found.number,
            repo: slug,
            open: found.state == PullState::Open,
            up_to_date: found.head_branch == run.pull_branch()
                && local.as_deref() == Some(found.head_commit.as_str()),
            truncated: found.truncated,
            comments: found.comments,
            failed_checks: found.failed_checks,
            checks_pending: found.checks_pending,
        };
        Ok((run, comments))
    }

    pub async fn pull_request_comments(
        &self,
        id: &str,
        dirs: &SearchDirs,
    ) -> Result<PullRequestComments, AppError> {
        self.read_comments(id, dirs, true)
            .await
            .map(|(_, comments)| comments)
    }

    /// Empieza una petición nueva que parte de la rama entregada y corrige su pull request.
    pub async fn start_correction(
        &self,
        id: &str,
        request: &str,
        dirs: &SearchDirs,
    ) -> Result<String, AppError> {
        if request.trim().is_empty() || request.chars().count() > PULL_BODY_MAX {
            return Err(AppError::invalid_simple(
                "La petición está vacía o es demasiado larga. Elige menos cosas que corregir.",
            ));
        }
        let (run, current) = self.read_comments(id, dirs, false).await?;
        if !current.open {
            return Err(AppError::other(PULL_CLOSED));
        }
        if !current.up_to_date {
            return Err(AppError::other(PULL_OTHER_COMMITS));
        }
        let (Some(info), Some(pushed)) = (run.pull_request.as_ref(), run.pushed.as_ref()) else {
            return Err(AppError::other(PULL_NOT_CREATED));
        };
        let project = self
            .inner
            .projects
            .find_by_repo(&run.project.repo)?
            .ok_or_else(|| AppError::other("El proyecto de esta petición ya no está en la app."))?;
        let corrects = Correction {
            run_id: run.id.clone(),
            remote: pushed.remote.clone(),
            repo: current.repo,
            number: current.number,
            url: info.pull.url.clone(),
            branch: run.pull_branch(),
        };
        self.start_from(
            &project.id,
            request,
            RunKind::Change,
            None,
            Some(format!("harness/{}", run.id)),
            None,
            None,
            Some(corrects),
        )
        .await
    }

    fn start_push(&self, id: &str) -> Result<PushGuard, AppError> {
        let guard = {
            let mut state = lock_state(&self.inner);
            insert_push(&self.inner, &mut state, id)?
        };
        bump_changes(&self.inner);
        Ok(guard)
    }

    async fn save_pull(
        &self,
        id: &str,
        pull: PullRequest,
        repo: &str,
        event: Option<&str>,
    ) -> Result<(), AppError> {
        let checked_at = now_rfc3339().map_err(AppError::from)?;
        let deadline = Instant::now() + PUSH_SAVE_WAIT;
        let lock = loop {
            match self.inner.store.lock(id) {
                Err(CoreError::Busy) if Instant::now() < deadline => {
                    tokio::time::sleep(PUSH_SAVE_RETRY).await;
                }
                other => break other,
            }
        };
        let url = pull.url.clone();
        let saved = lock.and_then(|_lock| {
            let mut run = self.inner.store.load(id)?;
            run.pull_request = Some(PullInfo {
                pull,
                repo: repo.to_owned(),
                checked_at,
            });
            self.inner.store.save(&run)?;
            if let Some(event) = event {
                self.inner.store.append_event(id, EventKind::Info, event)?;
            }
            Ok(())
        });
        saved.map_err(|err| {
            AppError::other(format!(
                "La pull request está en {url}, pero no se pudo guardar en la app.\n{err}"
            ))
        })
    }

    pub async fn resolve_pushed_link(
        &self,
        id: &str,
        target: OpenTarget,
    ) -> Result<String, AppError> {
        let run = self.inner.store.load(id)?;
        pushed_link(&run, target)
    }

    pub async fn open_pushed(&self, id: &str, target: OpenTarget) -> Result<(), AppError> {
        let link = self.resolve_pushed_link(id, target).await?;
        let status = std::process::Command::new("/usr/bin/open")
            .arg(&link)
            .status()
            .map_err(|err| AppError::other(format!("No se pudo abrir el navegador: {err}")))?;
        if !status.success() {
            return Err(AppError::other("No se pudo abrir el navegador."));
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Acciones sobre ejecuciones
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub async fn start_run(
        &self,
        project_id: &str,
        request: &str,
        kind: RunKind,
        depth: Option<Depth>,
        base_branch: Option<String>,
        skills: Option<Vec<String>>,
        agents: Option<Vec<String>>,
    ) -> Result<String, AppError> {
        self.start_from(
            project_id,
            request,
            kind,
            depth,
            base_branch,
            skills,
            agents,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_from(
        &self,
        project_id: &str,
        request: &str,
        kind: RunKind,
        depth: Option<Depth>,
        base_branch: Option<String>,
        skills: Option<Vec<String>>,
        agents: Option<Vec<String>>,
        corrects: Option<Correction>,
    ) -> Result<String, AppError> {
        if request.trim().is_empty() {
            return Err(AppError::invalid_simple(
                "Escribe una petición para empezar.",
            ));
        }
        let project = self.inner.projects.get(project_id)?;
        if project.fresh != (kind == RunKind::Project) {
            return Err(AppError::invalid_simple(if project.fresh {
                "Este proyecto es nuevo: cuenta primero qué quieres construir."
            } else {
                "Este proyecto ya tiene su primera versión: pide un cambio o un bug."
            }));
        }
        let base_branch = match base_branch {
            Some(branch) => {
                let branches = self.project_branches(project_id).await?;
                if !branches.branches.iter().any(|local| local == &branch) {
                    return Err(AppError::invalid_simple(format!(
                        "La rama «{branch}» ya no existe en el repositorio."
                    )));
                }
                branch
            }
            None => project.config.base_branch.clone(),
        };
        let run_agents = crate::agents::prepare_run_agents(&project, agents.as_deref())?;
        let run_skills = crate::skills::prepare_run_skills(
            self.inner.projects.root().to_path_buf(),
            project.clone(),
            skills,
        )
        .await?;
        let guard = self.reserve(&project.config.repo, None, START_BUSY)?;
        let mut config = project.config.clone();
        config.base_branch = base_branch;
        let run = self.inner.engine.start(NewRun {
            request: request.to_owned(),
            project: config,
            models: project.models.clone(),
            kind,
            depth: depth.unwrap_or_default(),
            skills: run_skills,
            agents: run_agents,
            corrects,
        })?;
        let id = run.id;
        let mut guard = guard;
        guard.mark_working(&id)?;
        Self::launch_advance(guard, id.clone());
        Ok(id)
    }

    pub async fn resume_run(&self, id: &str) -> Result<(), AppError> {
        let snapshot = self.inner.store.load(id)?;
        let guard = self.reserve(&snapshot.project.repo, Some(id.to_owned()), RESUME_BUSY)?;
        let run = self.inner.store.load(id)?;
        if !is_working_phase(&run.phase) {
            return Err(AppError::wrong_phase(
                "La ejecución no está en pausa en una fase de trabajo.",
            ));
        }
        let mut guard = guard;
        guard.mark_working(id)?;
        Self::launch_advance(guard, id.to_owned());
        Ok(())
    }

    pub async fn pause_run(&self, id: &str) -> Result<(), AppError> {
        let snapshot = self.inner.store.load(id)?;
        let repo = snapshot.project.repo;
        let mut changes = self.inner.changes.subscribe();
        loop {
            let working_here = {
                let state = lock_state(&self.inner);
                match state.reservations.get(&repo) {
                    Some(reservation)
                        if reservation.id.as_deref() == Some(id) && reservation.working =>
                    {
                        reservation.cancel.cancel();
                        true
                    }
                    _ => false,
                }
            };
            if !working_here {
                return Ok(());
            }
            if changes.changed().await.is_err() {
                return Ok(());
            }
        }
    }

    pub async fn decide_run(&self, id: &str, decision: DecisionInput) -> Result<(), AppError> {
        let decision = decision.into_core()?;
        let snapshot = self.inner.store.load(id)?;
        let guard = self.reserve(&snapshot.project.repo, Some(id.to_owned()), DECIDE_BUSY)?;
        self.inner.engine.decide(id, decision).await?;
        let mut guard = guard;
        guard.mark_working(id)?;
        Self::launch_advance(guard, id.to_owned());
        Ok(())
    }

    pub async fn decide_scope(
        &self,
        id: &str,
        decision: ScopeDecisionInput,
    ) -> Result<(), AppError> {
        let choice = decision.into_core()?;
        let snapshot = self.inner.store.load(id)?;
        self.run_and_continue(&snapshot, id, DECIDE_BUSY, || async {
            self.inner.engine.decide_scope(id, choice).await?;
            Ok(())
        })
        .await
    }

    async fn run_and_continue<F, Fut>(
        &self,
        snapshot: &Run,
        id: &str,
        busy_message: &str,
        action: F,
    ) -> Result<(), AppError>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<(), CoreError>>,
    {
        let guard = self.reserve(&snapshot.project.repo, Some(id.to_owned()), busy_message)?;
        action().await?;
        let mut guard = guard;
        guard.mark_working(id)?;
        Self::launch_advance(guard, id.to_owned());
        Ok(())
    }

    pub async fn retry_run(
        &self,
        id: &str,
        models: Option<Models>,
        agents: Option<Vec<AgentOverride>>,
    ) -> Result<(), AppError> {
        let (models, agents) = validate_retry(models, agents)?;
        let snapshot = self.inner.store.load(id)?;
        let resume_preparing = snapshot.phase == Phase::NeedsHelp
            && snapshot
                .help
                .as_ref()
                .is_some_and(|help| help.resume_phase == Phase::Preparing);
        // Desde la preparación el motor usa toda la configuración; en las demás fases,
        // solo las órdenes de arreglo.
        let project = match self.inner.projects.find_by_repo(&snapshot.project.repo)? {
            Some(project) => {
                let mut config = project.config;
                if resume_preparing {
                    let branches = self.inner.projects.branches(&project.id).await?;
                    if branches
                        .branches
                        .iter()
                        .any(|branch| branch == &snapshot.project.base_branch)
                    {
                        config.base_branch = snapshot.project.base_branch.clone();
                    }
                }
                Some(config)
            }
            None => None,
        };
        self.run_and_continue(&snapshot, id, RETRY_BUSY, || async {
            self.inner.engine.retry(id, models, project, agents).await?;
            Ok(())
        })
        .await
    }

    pub async fn revise_run(&self, id: &str, comment: &str) -> Result<(), AppError> {
        let snapshot = self.inner.store.load(id)?;
        self.run_and_continue(&snapshot, id, REVISE_BUSY, || async {
            self.inner.engine.revise(id, comment).await?;
            Ok(())
        })
        .await
    }

    /// Descarta o recupera hallazgos. No reserva el proyecto: no lanza trabajo, y otra ejecución
    /// del mismo repositorio puede seguir en marcha; el motor protege la ejecución con su cerrojo.
    pub async fn dismiss_findings(
        &self,
        id: &str,
        target: ReviewStage,
        findings: &[FindingRef],
        dismissed: bool,
    ) -> Result<(), AppError> {
        self.inner
            .engine
            .dismiss(id, target, findings, dismissed)
            .await?;
        bump_changes(&self.inner);
        Ok(())
    }

    pub async fn discard_run(&self, id: &str) -> Result<(), AppError> {
        let snapshot = self.inner.store.load(id)?;
        let guard = self.reserve(&snapshot.project.repo, Some(id.to_owned()), DISCARD_BUSY)?;
        self.inner.engine.discard(id).await?;
        guard.finish_clean(Some(id));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validate_models(models: Models) -> Result<Models, AppError> {
        validate_retry(Some(models), None).map(|(models, _)| models.unwrap())
    }
    use std::collections::BTreeSet;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;
    use std::sync::Arc;
    use std::time::Duration;

    use harness_agents::{AgentError, ExecCli};
    use harness_core::Models;
    use harness_workspace::{PushReason, WebLinks};
    use serde_json::json;
    use tempfile::tempdir;
    use tokio::sync::{Barrier, Notify};

    use crate::commands;
    use crate::error::ErrorCode;
    use crate::projects::Project;
    use crate::test_support::{
        agent_reply_json, commit_all, draft_json, draft_json_with_proposal, git_bin, git_ok,
        process_alive, register_proc, review_json, spawn_sleeper, task_json, write_file, FakeStep,
        TestEnv,
    };

    async fn add_project(manager: &RunManager, repo: &Path) -> Project {
        commands::add_project(manager, repo.to_str().unwrap())
            .await
            .unwrap()
            .project
    }

    async fn wait_until_idle(manager: &RunManager, id: &str) {
        let mut changes = manager.inner.changes.subscribe();
        loop {
            let idle = {
                let state = lock_state(&manager.inner);
                !state
                    .reservations
                    .values()
                    .any(|reservation| reservation.id.as_deref() == Some(id))
            };
            if idle {
                return;
            }
            changes.changed().await.unwrap();
        }
    }

    async fn wait_phase(manager: &RunManager, id: &str, target: Phase) -> Run {
        let mut changes = manager.inner.changes.subscribe();
        loop {
            let idle = {
                let state = lock_state(&manager.inner);
                !state
                    .reservations
                    .values()
                    .any(|reservation| reservation.id.as_deref() == Some(id))
            };
            if idle {
                let run = manager.store().load(id).unwrap();
                if run.phase == target {
                    return run;
                }
                if run.phase == Phase::NeedsHelp && target != Phase::NeedsHelp {
                    panic!("la ejecución pidió ayuda: {:?}", run.help);
                }
            }
            changes.changed().await.unwrap();
        }
    }

    fn assert_reservation_free(manager: &RunManager, repo: &Path) {
        let state = lock_state(&manager.inner);
        assert!(!state.reservations.contains_key(repo));
    }

    async fn run_hasta_ayuda_implementando(env: &TestEnv, project_id: &str) -> String {
        env.runner.reply_json(
            "drafter",
            draft_json(
                "mejora",
                "Mejora",
                vec![task_json("Aplicar", "Hazla.", &["src/app.js"])],
            ),
        );
        env.push_happy_reviews();
        let id = commands::start_run(
            &env.manager,
            project_id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        let reply = || FakeStep::Reply(Ok(agent_reply_json(json!({"ok": true}))));
        env.runner.push("implementer", reply());
        env.runner.push("implementer", reply());
        commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::Approve { tree: view.tree },
        )
        .await
        .unwrap();
        let failed = wait_phase(&env.manager, &id, Phase::NeedsHelp).await;
        assert!(matches!(
            failed.help.as_ref().unwrap().resume_phase,
            Phase::Implementing { .. }
        ));
        id
    }

    #[tokio::test]
    async fn peticion_vacia_y_proyecto_inexistente_se_rechazan_sin_crear_nada() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let err = commands::start_run(
            &env.manager,
            &project.id,
            "   \n ",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(err.message.contains("petición"));
        assert!(env.store.list().unwrap().0.is_empty());

        let err = commands::start_run(
            &env.manager,
            "20261224-101112-ffff",
            "Haz algo",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);
        assert!(env.store.list().unwrap().0.is_empty());
    }

    fn branch_with_commit(env: &TestEnv, name: &str, content: &str) -> String {
        git_ok(&env.repo, &["checkout", "-q", "-b", name]);
        write_file(&env.repo, "src/app.js", content);
        commit_all(&env.repo, &format!("commit en {name}"));
        let commit = git_ok(&env.repo, &["rev-parse", "HEAD"]).trim().to_owned();
        git_ok(&env.repo, &["checkout", "-q", "main"]);
        commit
    }

    #[tokio::test]
    async fn start_run_parte_de_otra_rama_sin_cambiar_el_proyecto() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let main_commit = git_ok(&env.repo, &["rev-parse", "HEAD"]).trim().to_owned();
        let otra_commit = branch_with_commit(&env, "otra", "export const total = 20;\n");
        assert_ne!(otra_commit, main_commit);

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            Some("otra".to_owned()),
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;

        let run = env.store.load(&id).unwrap();
        assert_eq!(run.project.base_branch, "otra");
        assert_eq!(run.base_commit.as_deref(), Some(otra_commit.as_str()));
        assert_eq!(env.manager.projects().get(&project.id).unwrap(), project);
        let base = harness_core::format_base("otra", Some(&otra_commit));
        let drafter = env
            .runner
            .requests()
            .into_iter()
            .find(|request| request.function == "drafter")
            .unwrap();
        assert!(drafter.prompt.contains(&base));

        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn start_run_con_rama_inexistente_es_invalid_y_no_crea_ni_reserva() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let err = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            Some("no-existe".to_owned()),
            None,
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(
            err.message,
            "La rama «no-existe» ya no existe en el repositorio."
        );
        assert!(env.store.list().unwrap().0.is_empty());
        assert!(env.runner.requests().is_empty());
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn reintento_en_preparacion_conserva_la_rama_elegida() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let otra_commit = branch_with_commit(&env, "otra", "export const total = 20;\n");

        let mut failing = project.clone();
        failing.config.setup = vec!["echo roto >&2; exit 2".to_owned()];
        let failing = commands::update_project(&env.manager, failing)
            .await
            .unwrap();
        let id = commands::start_run(
            &env.manager,
            &failing.id,
            "Petición",
            RunKind::Change,
            None,
            Some("otra".to_owned()),
            None,
            None,
        )
        .await
        .unwrap();
        let failed = wait_phase(&env.manager, &id, Phase::NeedsHelp).await;
        assert_eq!(failed.help.as_ref().unwrap().resume_phase, Phase::Preparing);
        assert_eq!(failed.project.base_branch, "otra");

        let mut updated = project.clone();
        updated.config.setup = vec!["echo preparacion-corregida >/dev/null".to_owned()];
        let updated = commands::update_project(&env.manager, updated)
            .await
            .unwrap();

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        commands::retry_run(&env.manager, &id, None, None)
            .await
            .unwrap();
        started.notified().await;
        let run = env.store.load(&id).unwrap();
        assert_eq!(run.project.base_branch, "otra");
        assert_eq!(run.project.setup, updated.config.setup);
        assert_eq!(run.base_commit.as_deref(), Some(otra_commit.as_str()));

        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn reintento_en_preparacion_usa_la_rama_del_proyecto_si_la_elegida_desaparece() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let main_commit = git_ok(&env.repo, &["rev-parse", "HEAD"]).trim().to_owned();
        branch_with_commit(&env, "otra", "export const total = 20;\n");

        let mut failing = project.clone();
        failing.config.setup = vec!["echo roto >&2; exit 2".to_owned()];
        let failing = commands::update_project(&env.manager, failing)
            .await
            .unwrap();
        let id = commands::start_run(
            &env.manager,
            &failing.id,
            "Petición",
            RunKind::Change,
            None,
            Some("otra".to_owned()),
            None,
            None,
        )
        .await
        .unwrap();
        let failed = wait_phase(&env.manager, &id, Phase::NeedsHelp).await;
        assert_eq!(failed.help.as_ref().unwrap().resume_phase, Phase::Preparing);

        let mut updated = project.clone();
        updated.config.setup = vec!["echo preparacion-corregida >/dev/null".to_owned()];
        commands::update_project(&env.manager, updated)
            .await
            .unwrap();
        git_ok(&env.repo, &["branch", "-D", "otra"]);

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        commands::retry_run(&env.manager, &id, None, None)
            .await
            .unwrap();
        started.notified().await;
        let run = env.store.load(&id).unwrap();
        assert_eq!(run.project.base_branch, "main");
        assert_eq!(run.base_commit.as_deref(), Some(main_commit.as_str()));

        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn progreso_working_since_sucesos_y_limite_de_after() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Añade algo",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;

        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(details.working);
        assert!(details.working_since.is_some());
        assert_eq!(details.last_error, None);
        assert_eq!(details.run.phase, Phase::Drafting);

        let list = commands::list_runs(&env.manager).await.unwrap();
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].id, id);
        assert_eq!(list.items[0].project_id, project.id);
        assert_eq!(list.items[0].task_count, 0);
        assert!(!list.items[0].stopped);
        assert_eq!(list.items[0].request, "Añade algo");
        assert_eq!(list.items[0].title, None);
        assert_eq!(list.items[0].phase, Phase::Drafting);
        assert!(list.items[0].working);
        assert!(list.warnings.is_empty());

        let events = commands::run_events(&env.manager, &id, 0).await.unwrap();
        assert!(events.total > 0);
        assert_eq!(events.events.len(), events.total);
        let text = events
            .events
            .iter()
            .map(|event| event.message.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("Redactor: inicio"), "{text}");
        assert!(text.contains("claude-opus-5-6"), "{text}");
        assert!(text.contains("Fase Redacción: inicio"), "{text}");

        let beyond = commands::run_events(&env.manager, &id, events.total + 7)
            .await
            .unwrap();
        assert!(beyond.events.is_empty());
        assert_eq!(beyond.total, events.total);

        commands::pause_run(&env.manager, &id).await.unwrap();
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(!details.working);
        assert_eq!(details.working_since, None);
        assert_eq!(details.last_error, None);
        assert_eq!(details.run.phase, Phase::Drafting);

        commands::discard_run(&env.manager, &id).await.unwrap();
        let discarded = commands::get_run(&env.manager, &id).await.unwrap();
        assert_eq!(discarded.run.phase, Phase::Discarded);
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn dos_start_run_simultaneas_solo_inician_una_ejecucion() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let barrier = Arc::new(Barrier::new(2));
        let manager = env.manager.clone();
        let project_id = project.id.clone();
        let barrier_a = barrier.clone();
        let manager_a = manager.clone();
        let project_a = project_id.clone();
        let first = tokio::spawn(async move {
            barrier_a.wait().await;
            commands::start_run(
                &manager_a,
                &project_a,
                "Primera",
                RunKind::Change,
                None,
                None,
                None,
                None,
            )
            .await
        });
        let manager_b = manager.clone();
        let project_b = project_id.clone();
        let second = tokio::spawn(async move {
            barrier.wait().await;
            commands::start_run(
                &manager_b,
                &project_b,
                "Segunda",
                RunKind::Change,
                None,
                None,
                None,
                None,
            )
            .await
        });
        let first = first.await.unwrap();
        let second = second.await.unwrap();
        let (winner, error) = match (first, second) {
            (Ok(id), Err(error)) | (Err(error), Ok(id)) => (id, error),
            (Ok(left), Ok(right)) => panic!("se iniciaron dos: {left}, {right}"),
            (Err(left), Err(right)) => panic!("no se inició ninguna: {left:?}, {right:?}"),
        };
        assert_eq!(error.code, ErrorCode::Busy);
        let (runs, _) = env.store.list().unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].id, winner);
        started.notified().await;
        commands::pause_run(&env.manager, &winner).await.unwrap();
        commands::discard_run(&env.manager, &winner).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn pausar_durante_un_agente_espera_a_que_termina_y_se_puede_continuar() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let started = Arc::new(Notify::new());
        let cancel_seen = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let finished = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancelGate {
                started: started.clone(),
                cancel_seen: cancel_seen.clone(),
                release: release.clone(),
                finished: finished.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;

        let manager = env.manager.clone();
        let pause_id = id.clone();
        let pause_task =
            tokio::spawn(async move { commands::pause_run(&manager, &pause_id).await });
        cancel_seen.notified().await;
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        assert!(
            !pause_task.is_finished(),
            "pausar volvió antes de que el agente terminara"
        );
        release.notify_one();
        pause_task.await.unwrap().unwrap();
        finished.notified().await;

        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(!details.working);
        assert_eq!(details.working_since, None);
        assert_eq!(details.last_error, None);
        assert_eq!(details.run.phase, Phase::Drafting);

        commands::pause_run(&env.manager, &id).await.unwrap();

        env.runner.reply_json(
            "drafter",
            draft_json(
                "mejora",
                "Mejora",
                vec![task_json("Tarea", "Hazla.", &["src/app.js"])],
            ),
        );
        env.push_happy_reviews();
        commands::resume_run(&env.manager, &id).await.unwrap();
        let run = wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        assert_eq!(run.phase, Phase::AwaitingSpec);

        let err = commands::resume_run(&env.manager, &id).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn get_run_y_list_runs_leen_working_antes_del_disco() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;

        // get_run: el trabajo termina entre leer working y leer run.json.
        let started = Arc::new(Notify::new());
        let cancel_seen = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let finished = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancelGate {
                started: started.clone(),
                cancel_seen: cancel_seen.clone(),
                release: release.clone(),
                finished: finished.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;

        let entered = Arc::new(Notify::new());
        let proceed = Arc::new(Notify::new());
        {
            let entered = entered.clone();
            let proceed = proceed.clone();
            let hook: AfterWorkingHook = Arc::new(move |label| {
                assert_eq!(label, "get_run");
                let entered = entered.clone();
                let proceed = proceed.clone();
                Box::pin(async move {
                    entered.notify_one();
                    proceed.notified().await;
                })
            });
            env.manager.set_after_working_hook(Some(hook));
        }
        let manager = env.manager.clone();
        let get_id = id.clone();
        let get_task = tokio::spawn(async move { commands::get_run(&manager, &get_id).await });
        entered.notified().await;

        let manager = env.manager.clone();
        let pause_id = id.clone();
        let pause_task =
            tokio::spawn(async move { commands::pause_run(&manager, &pause_id).await });
        cancel_seen.notified().await;
        release.notify_one();
        pause_task.await.unwrap().unwrap();
        finished.notified().await;
        wait_until_idle(&env.manager, &id).await;

        proceed.notify_one();
        let details = get_task.await.unwrap().unwrap();
        assert!(
            details.working,
            "get_run debió capturar working antes del disco"
        );
        assert!(details.working_since.is_some());
        assert_eq!(details.run.phase, Phase::Drafting);

        // list_runs: mismo orden, captura working antes de listar el disco.
        env.manager.set_after_working_hook(None);
        let started2 = Arc::new(Notify::new());
        let cancel_seen2 = Arc::new(Notify::new());
        let release2 = Arc::new(Notify::new());
        let finished2 = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancelGate {
                started: started2.clone(),
                cancel_seen: cancel_seen2.clone(),
                release: release2.clone(),
                finished: finished2.clone(),
            },
        );
        commands::resume_run(&env.manager, &id).await.unwrap();
        started2.notified().await;

        let entered2 = Arc::new(Notify::new());
        let proceed2 = Arc::new(Notify::new());
        {
            let entered = entered2.clone();
            let proceed = proceed2.clone();
            let hook: AfterWorkingHook = Arc::new(move |label| {
                assert_eq!(label, "list_runs");
                let entered = entered.clone();
                let proceed = proceed.clone();
                Box::pin(async move {
                    entered.notify_one();
                    proceed.notified().await;
                })
            });
            env.manager.set_after_working_hook(Some(hook));
        }
        let manager = env.manager.clone();
        let list_task = tokio::spawn(async move { commands::list_runs(&manager).await });
        entered2.notified().await;

        let manager = env.manager.clone();
        let pause_id = id.clone();
        let pause_task =
            tokio::spawn(async move { commands::pause_run(&manager, &pause_id).await });
        cancel_seen2.notified().await;
        release2.notify_one();
        pause_task.await.unwrap().unwrap();
        finished2.notified().await;
        wait_until_idle(&env.manager, &id).await;

        proceed2.notify_one();
        let list = list_task.await.unwrap().unwrap();
        assert_eq!(list.items.len(), 1);
        assert!(
            list.items[0].working,
            "list_runs debió capturar working antes del disco"
        );
        assert_eq!(list.items[0].phase, Phase::Drafting);
        env.manager.set_after_working_hook(None);
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn recorrido_completo_hasta_la_entrega_con_la_capa_de_comandos() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let before_head = git_ok(&env.repo, &["rev-parse", "HEAD"]).trim().to_owned();

        let response = "Añade una mejora con <img src=x onerror=alert(1)>";
        env.runner.reply_json(
            "drafter",
            draft_json_with_proposal(
                "mejora",
                "Mejora",
                "## Why\n\n<img src=x onerror=alert(1)> y una mejora.\n",
                vec![task_json(
                    "Aplicar mejora",
                    "Modifica la app.",
                    &["src/app.js"],
                )],
            ),
        );
        env.push_happy_reviews();

        let id = commands::start_run(
            &env.manager,
            &project.id,
            response,
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let awaiting_spec = wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        assert_eq!(awaiting_spec.change.as_ref().unwrap().title, "Mejora");
        assert_eq!(awaiting_spec.request, response);

        let list = commands::list_runs(&env.manager).await.unwrap();
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].title.as_deref(), Some("Mejora"));
        assert_eq!(list.items[0].request, response);
        assert_eq!(list.items[0].phase, Phase::AwaitingSpec);
        assert_eq!(list.items[0].task_count, 1);
        assert!(!list.items[0].working);
        assert!(!list.items[0].stopped);

        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(!details.working);
        assert_eq!(details.working_since, None);
        assert_eq!(details.last_error, None);

        let events = commands::run_events(&env.manager, &id, 0).await.unwrap();
        assert!(events
            .events
            .iter()
            .any(|event| event.message.contains("Redactor: inicio")));
        let beyond = commands::run_events(&env.manager, &id, events.total + 1)
            .await
            .unwrap();
        assert!(beyond.events.is_empty());

        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        assert_eq!(view.run.phase, Phase::AwaitingSpec);
        assert_eq!(view.patch, None);
        let paths: Vec<&str> = view.documents.iter().map(|doc| doc.path.as_str()).collect();
        assert_eq!(paths.first(), Some(&"proposal.md"));
        let position = |wanted: &str| {
            paths
                .iter()
                .position(|path| *path == wanted)
                .unwrap_or_else(|| panic!("falta {wanted} en {paths:?}"))
        };
        assert!(position("proposal.md") < position("specs/mejora/spec.md"));
        assert!(position("specs/mejora/spec.md") < position("tasks.md"));
        assert!(position("tasks.md") < position(".openspec.yaml"));
        let proposal = view
            .documents
            .iter()
            .find(|doc| doc.path == "proposal.md")
            .unwrap();
        assert!(proposal.content.contains("<img src=x onerror=alert(1)>"));
        assert_eq!(view.run.id, id);

        let stale = commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::Approve {
                tree: "arbol-que-no-es".to_owned(),
            },
        )
        .await
        .unwrap_err();
        assert_eq!(stale.code, ErrorCode::Stale);
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::AwaitingSpec);

        let blank = commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::RequestChanges {
                tree: view.tree.clone(),
                comment: "   ".to_owned(),
                scope: ScopeInput::Spec,
                skip_review: false,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(blank.code, ErrorCode::Invalid);
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::AwaitingSpec);

        env.runner.push(
            "implementer",
            FakeStep::Act {
                action: Arc::new(|req| {
                    fs::write(req.cwd.join("src/app.js"), "export const total = 12;\n").unwrap();
                    fs::write(req.cwd.join("tests/app.test.js"), "// prueba\n// añadido\n")
                        .unwrap();
                    fs::write(req.cwd.join("logo.bin"), [0u8, 1, 2, 3, 0, 255]).unwrap();
                }),
                reply: Ok(agent_reply_json(json!({"ok": true}))),
            },
        );
        env.runner
            .reply_json("diff", review_json("Se puede entregar.", vec![]));

        commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::Approve { tree: view.tree },
        )
        .await
        .unwrap();
        let awaiting_result = wait_phase(&env.manager, &id, Phase::AwaitingResult).await;
        let summary = awaiting_result.result.as_ref().unwrap();
        assert!(summary.checks.is_empty());
        assert_eq!(summary.modified_tests, Vec::<String>::new());
        assert!(
            summary
                .extended_tests
                .contains(&"tests/app.test.js".to_owned()),
            "{:?}",
            summary.extended_tests
        );
        let binary = summary
            .files
            .iter()
            .find(|file| file.path == "logo.bin")
            .expect("archivo binario");
        assert!(binary.binary);

        let result_view = commands::approval_view(&env.manager, &id).await.unwrap();
        assert_eq!(result_view.run.phase, Phase::AwaitingResult);
        let patch = result_view.patch.as_ref().expect("patch del resultado");
        assert!(patch.contains("src/app.js"), "{patch}");
        assert!(patch.contains("tests/app.test.js"), "{patch}");

        commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::Approve {
                tree: result_view.tree,
            },
        )
        .await
        .unwrap();
        let delivered = wait_phase(&env.manager, &id, Phase::Delivered).await;
        assert_eq!(delivered.phase, Phase::Delivered);
        assert!(delivered.archived);
        assert!(delivered.result.is_some());

        let branch = format!("harness/{id}");
        let branch_head = git_ok(&env.repo, &["rev-parse", &branch]).trim().to_owned();
        assert_eq!(delivered.head.as_deref(), Some(branch_head.as_str()));
        assert_eq!(
            git_ok(&env.repo, &["rev-parse", "HEAD"]).trim(),
            before_head
        );
        assert_eq!(
            git_ok(&env.repo, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
            "main"
        );
        assert_eq!(
            git_ok(
                &env.repo,
                &["status", "--porcelain", "--untracked-files=all"]
            ),
            ""
        );
        assert_eq!(
            fs::read_to_string(env.repo.join("src/app.js")).unwrap(),
            "export const total = 10;\n"
        );
        assert!(!env.store.workspace_dir(&id).unwrap().exists());
        assert!(!env.store.reviews_dir(&id).unwrap().exists());
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::Delivered);

        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(!details.working);
        assert_eq!(details.last_error, None);
        let list = commands::list_runs(&env.manager).await.unwrap();
        assert_eq!(list.items[0].title.as_deref(), Some("Mejora"));
        assert_eq!(list.items[0].phase, Phase::Delivered);
        assert_eq!(list.items[0].task_count, 1);
        assert!(!list.items[0].stopped);

        let err = commands::approval_view(&env.manager, &id)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        let err = commands::discard_run(&env.manager, &id).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn retry_en_preparacion_usa_configuracion_actual_y_valida_modelos() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let mut failing = project.clone();
        failing.config.setup = vec!["echo roto >&2; exit 2".to_owned()];
        let failing = commands::update_project(&env.manager, failing)
            .await
            .unwrap();
        let id = commands::start_run(
            &env.manager,
            &failing.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let failed = wait_phase(&env.manager, &id, Phase::NeedsHelp).await;
        let help = failed.help.clone().unwrap();
        assert_eq!(help.resume_phase, Phase::Preparing);

        let mut updated = project.clone();
        updated.config.setup = vec!["echo preparacion-corregida >/dev/null".to_owned()];
        updated.config.check_timeout_secs = 60;
        let updated = commands::update_project(&env.manager, updated)
            .await
            .unwrap();

        let mut bad_models = Models::default();
        bad_models.drafter.model = "  ".to_owned();
        bad_models.reviewer.model = String::new();
        bad_models.implementer.model = " ".to_owned();
        let err = commands::retry_run(&env.manager, &id, Some(bad_models), None)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        let fields = err.fields.unwrap();
        let keys: BTreeSet<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            ["models.drafter", "models.implementer", "models.reviewer"]
                .into_iter()
                .collect()
        );
        assert!(fields.values().all(|message| message == "Elige un modelo."));
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::NeedsHelp);

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let mut models = Models::default();
        models.drafter.model = "  nuevo-d  ".to_owned();
        models.reviewer.model = "nuevo-r".to_owned();
        models.implementer.cli = ExecCli::Claude;
        models.implementer.model = "nuevo-i".to_owned();
        commands::retry_run(&env.manager, &id, Some(models.clone()), None)
            .await
            .unwrap();
        started.notified().await;
        let run = env.store.load(&id).unwrap();
        assert_eq!(run.phase, Phase::Drafting);
        assert_eq!(run.project.setup, updated.config.setup);
        assert_eq!(run.project.check_timeout_secs, 60);
        assert_eq!(run.project.repo, project.config.repo);
        assert_eq!(run.models.drafter.model, "nuevo-d");
        assert_eq!(run.models.implementer.cli, ExecCli::Claude);
        assert_eq!(run.models.implementer.model, "nuevo-i");

        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn reintentar_con_la_orden_de_arreglo_recien_guardada_termina_sin_agente() {
        let env = TestEnv::new();
        let mut project = add_project(&env.manager, &env.repo).await;
        project.config.checks = vec![harness_core::Check {
            name: "formato".to_owned(),
            command: "! grep -q MAL src/app.js".to_owned(),
            fix: None,
        }];
        let project = commands::update_project(&env.manager, project)
            .await
            .unwrap();
        env.runner.reply_json(
            "drafter",
            draft_json(
                "mejora",
                "Mejora",
                vec![task_json("Aplicar", "Hazla.", &["src/app.js"])],
            ),
        );
        env.push_happy_reviews();
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        for _ in 0..2 {
            env.runner.push(
                "implementer",
                FakeStep::Act {
                    action: Arc::new(|req| {
                        write_file(&req.cwd, "src/app.js", "export const total = 11; // MAL\n");
                    }),
                    reply: Ok(agent_reply_json(json!({"ok": true}))),
                },
            );
        }
        commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::Approve { tree: view.tree },
        )
        .await
        .unwrap();
        wait_phase(&env.manager, &id, Phase::NeedsHelp).await;
        let implementers = || {
            env.runner
                .requests()
                .iter()
                .filter(|request| request.function == "implementer")
                .count()
        };
        assert_eq!(implementers(), 2);

        let mut updated = project.clone();
        updated.config.checks[0].fix =
            Some("sed 's| // MAL||' src/app.js > nuevo && mv nuevo src/app.js".to_owned());
        updated.config.check_timeout_secs = 99;
        commands::update_project(&env.manager, updated.clone())
            .await
            .unwrap();
        env.runner
            .reply_json("diff", review_json("Se puede entregar.", vec![]));
        commands::retry_run(&env.manager, &id, None, None)
            .await
            .unwrap();
        let run = wait_phase(&env.manager, &id, Phase::AwaitingResult).await;
        assert_eq!(implementers(), 2, "el reintento no llama al agente");
        assert_eq!(run.project.checks, updated.config.checks);
        assert_eq!(
            run.project.check_timeout_secs,
            project.config.check_timeout_secs
        );
        assert!(!run.retry_edits);
        assert_eq!(
            fs::read_to_string(
                env.store
                    .workspace_dir(&id)
                    .unwrap()
                    .join("work/src/app.js")
            )
            .unwrap(),
            "export const total = 11;\n"
        );
    }

    #[tokio::test]
    async fn retry_en_otra_fase_no_cambia_la_configuracion_del_proyecto() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        env.runner
            .reply_error("drafter", AgentError::InvalidReply("primera".to_owned()));
        env.runner
            .reply_error("drafter", AgentError::InvalidReply("segunda".to_owned()));
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let failed = wait_phase(&env.manager, &id, Phase::NeedsHelp).await;
        assert_eq!(failed.help.as_ref().unwrap().resume_phase, Phase::Drafting);
        let original_project = failed.project.clone();

        let mut updated = project.clone();
        updated.config.setup = vec!["echo no-se-debe-usar".to_owned()];
        updated.config.check_timeout_secs = 99;
        commands::update_project(&env.manager, updated)
            .await
            .unwrap();

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let mut models = Models::default();
        models.drafter.model = "otro-d".to_owned();
        commands::retry_run(&env.manager, &id, Some(models), None)
            .await
            .unwrap();
        started.notified().await;
        let run = env.store.load(&id).unwrap();
        assert_eq!(run.project, original_project);
        assert_eq!(run.models.drafter.model, "otro-d");

        commands::pause_run(&env.manager, &id).await.unwrap();
        let err = commands::retry_run(&env.manager, &id, None, None)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn reserva_se_libera_tras_un_error_y_tras_un_panico() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Roce",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        commands::pause_run(&env.manager, &id).await.unwrap();
        let events_path = env.store.run_dir(&id).unwrap().join("events.jsonl");
        let _ = fs::remove_file(&events_path);
        fs::create_dir(&events_path).unwrap();

        commands::resume_run(&env.manager, &id).await.unwrap();
        wait_until_idle(&env.manager, &id).await;
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(!details.working);
        assert_eq!(details.working_since, None);
        let last_error = details.last_error.expect("último error guardado");
        assert!(!last_error.trim().is_empty());
        assert_eq!(details.run.phase, Phase::Drafting);
        let list = commands::list_runs(&env.manager).await.unwrap();
        let stopped = list.items.iter().find(|item| item.id == id).unwrap();
        assert!(stopped.stopped);
        assert!(!stopped.working);
        assert_reservation_free(&env.manager, &env.repo);
        let guard = env
            .manager
            .reserve(&project.config.repo, None, "ocupado")
            .expect("la reserva debe estar libre tras el error");
        drop(guard);

        let env2 = TestEnv::new();
        let project2 = add_project(&env2.manager, &env2.repo).await;
        let started2 = Arc::new(Notify::new());
        env2.runner.push(
            "drafter",
            FakeStep::Panic {
                started: started2.clone(),
            },
        );
        let id2 = commands::start_run(
            &env2.manager,
            &project2.id,
            "Pánico",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started2.notified().await;
        wait_until_idle(&env2.manager, &id2).await;
        let details = commands::get_run(&env2.manager, &id2).await.unwrap();
        assert!(!details.working);
        assert_reservation_free(&env2.manager, &env2.repo);
        let guard = env2
            .manager
            .reserve(&project2.config.repo, None, "ocupado")
            .expect("la reserva debe liberarse tras el pánico");
        drop(guard);
        commands::discard_run(&env2.manager, &id2).await.unwrap();
    }

    #[tokio::test]
    async fn descartar_y_quitar_proyecto_con_ejecucion_en_marcha_piden_pausa() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "En marcha",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;

        let err = commands::discard_run(&env.manager, &id).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Busy);
        assert!(
            err.message.to_lowercase().contains("pausa"),
            "{}",
            err.message
        );

        let err = commands::remove_project(&env.manager, &project.id)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Busy);
        assert!(
            err.message.to_lowercase().contains("pausa"),
            "{}",
            err.message
        );
        assert_eq!(
            commands::list_projects(&env.manager).await.unwrap().len(),
            1
        );
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::Drafting);

        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::Discarded);
        commands::remove_project(&env.manager, &project.id)
            .await
            .unwrap();
        assert!(commands::list_projects(&env.manager)
            .await
            .unwrap()
            .is_empty());
        assert!(env.repo.is_dir());
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::Discarded);

        let again = add_project(&env.manager, &env.repo).await;
        assert_ne!(again.id, project.id);
        let list = commands::list_runs(&env.manager).await.unwrap();
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].id, id);
        assert_eq!(list.items[0].phase, Phase::Discarded);
    }

    #[tokio::test]
    async fn decidir_y_descartar_a_la_vez_no_se_pisan() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        env.runner.reply_json(
            "drafter",
            draft_json(
                "mejora",
                "Mejora",
                vec![task_json("Aplicar", "Hazla.", &["src/app.js"])],
            ),
        );
        env.push_happy_reviews();
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        let started = Arc::new(Notify::new());
        env.runner.push(
            "implementer",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );

        let barrier = Arc::new(Barrier::new(2));
        let manager = env.manager.clone();
        let decide_id = id.clone();
        let tree = view.tree.clone();
        let barrier_decide = barrier.clone();
        let decide = tokio::spawn(async move {
            barrier_decide.wait().await;
            commands::decide_run(&manager, &decide_id, DecisionInput::Approve { tree }).await
        });
        let manager = env.manager.clone();
        let discard_id = id.clone();
        let discard = tokio::spawn(async move {
            barrier.wait().await;
            commands::discard_run(&manager, &discard_id).await
        });
        let decide_result = decide.await.unwrap();
        let discard_result = discard.await.unwrap();
        assert!(
            !(decide_result.is_ok() && discard_result.is_ok()),
            "no pueden tener éxito las dos"
        );
        if decide_result.is_ok() {
            assert_eq!(discard_result.unwrap_err().code, ErrorCode::Busy);
            started.notified().await;
            commands::pause_run(&env.manager, &id).await.unwrap();
            let run = env.store.load(&id).unwrap();
            assert_eq!(
                run.phase,
                Phase::Implementing {
                    task: 0,
                    attempt: 1
                }
            );
            commands::discard_run(&env.manager, &id).await.unwrap();
        } else {
            let err = decide_result.unwrap_err();
            assert!(
                matches!(err.code, ErrorCode::Busy | ErrorCode::WrongPhase),
                "{err:?}"
            );
            assert!(discard_result.is_ok());
            assert_eq!(env.store.load(&id).unwrap().phase, Phase::Discarded);
        }
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn recover_termina_huerfanos_antes_de_arrancar_y_limpia_entregadas() {
        let env = TestEnv::new();
        let engine =
            harness_core::Engine::new(env.store.clone(), env.runner.clone(), env.dirs.clone());
        let project = env.project_config();
        let run1 = engine
            .start(harness_core::NewRun {
                agents: Vec::new(),
                corrects: None,
                request: "Uno".to_owned(),
                project: project.clone(),
                models: Models::default(),
                kind: harness_core::RunKind::Change,
                depth: harness_core::Depth::Quick,
                skills: Vec::new(),
            })
            .unwrap();
        let id1 = run1.id.clone();
        let mut child1 = spawn_sleeper();
        let proc1 = register_proc(&child1, &env.store.procs_dir(&id1).unwrap());

        let run2 = engine
            .start(harness_core::NewRun {
                agents: Vec::new(),
                corrects: None,
                request: "Dos".to_owned(),
                project,
                models: Models::default(),
                kind: harness_core::RunKind::Change,
                depth: harness_core::Depth::Quick,
                skills: Vec::new(),
            })
            .unwrap();
        let id2 = run2.id.clone();
        let mut delivered = env.store.load(&id2).unwrap();
        delivered.phase = Phase::Delivered;
        env.store.save(&delivered).unwrap();

        let pending = env.manager.recover();
        assert_eq!(pending, vec![id2.clone()]);
        child1.wait().unwrap();
        assert!(!process_alive(child1.id()));
        assert!(!proc1.exists());
        assert_eq!(env.store.load(&id1).unwrap().phase, Phase::Preparing);
        assert!(env.runner.requests().is_empty());
        assert!(env.store.workspace_dir(&id2).unwrap().exists());
        assert!(env.store.reviews_dir(&id2).unwrap().exists());

        env.manager.clean_delivered(pending).await;
        assert!(!env.store.workspace_dir(&id2).unwrap().exists());
        assert!(!env.store.reviews_dir(&id2).unwrap().exists());
        assert_eq!(env.store.load(&id2).unwrap().phase, Phase::Delivered);
        assert_eq!(env.store.events(&id2).unwrap().len(), 0);
    }

    #[tokio::test]
    async fn cierre_con_dos_proyectos_trabajando_cancela_y_rechaza_trabajo_nuevo() {
        let env = TestEnv::new();
        let repo2 = env.new_repo("otro");
        let project1 = add_project(&env.manager, &env.repo).await;
        let project2 = add_project(&env.manager, &repo2).await;
        let started1 = Arc::new(Notify::new());
        let started2 = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started1.clone(),
            },
        );
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started2.clone(),
            },
        );
        let id1 = commands::start_run(
            &env.manager,
            &project1.id,
            "Uno",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let id2 = commands::start_run(
            &env.manager,
            &project2.id,
            "Dos",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started1.notified().await;
        started2.notified().await;
        assert!(commands::get_run(&env.manager, &id1).await.unwrap().working);
        assert!(commands::get_run(&env.manager, &id2).await.unwrap().working);

        let manager = env.manager.clone();
        let shutdown = tokio::task::spawn_blocking(move || {
            manager.shutdown(Duration::from_secs(5));
        });
        tokio::time::timeout(Duration::from_secs(5), shutdown)
            .await
            .expect("el cierre no debe bloquearse")
            .unwrap();

        for id in [&id1, &id2] {
            let details = commands::get_run(&env.manager, id).await.unwrap();
            assert!(!details.working);
            assert_eq!(details.working_since, None);
            assert_eq!(details.last_error, None);
            assert_eq!(details.run.phase, Phase::Drafting);
        }
        assert!(lock_state(&env.manager.inner).reservations.is_empty());

        let before = env.store.list().unwrap().0.len();
        let err = commands::start_run(
            &env.manager,
            &project1.id,
            "Tarde",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Busy);
        assert_eq!(env.store.list().unwrap().0.len(), before);
        let err = commands::resume_run(&env.manager, &id1).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Busy);
        let err = commands::remove_project(&env.manager, &project1.id)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Busy);
        let err = commands::retry_run(&env.manager, &id1, None, None)
            .await
            .unwrap_err();
        assert!(matches!(err.code, ErrorCode::Busy | ErrorCode::WrongPhase));
        assert_reservation_free(&env.manager, &project1.config.repo);
        assert_reservation_free(&env.manager, &project2.config.repo);
    }

    #[tokio::test]
    async fn list_runs_devuelve_todos_los_proyectos_en_orden_y_avisa_de_danadas() {
        let env = TestEnv::new();
        let project1 = add_project(&env.manager, &env.repo).await;
        let repo2 = env.new_repo("otro");
        let project2 = add_project(&env.manager, &repo2).await;

        let started1 = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started1.clone(),
            },
        );
        let id1 = commands::start_run(
            &env.manager,
            &project1.id,
            "Una",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started1.notified().await;
        commands::pause_run(&env.manager, &id1).await.unwrap();

        let started2 = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started2.clone(),
            },
        );
        let id2 = commands::start_run(
            &env.manager,
            &project2.id,
            "Otra",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started2.notified().await;
        commands::pause_run(&env.manager, &id2).await.unwrap();

        let broken_id = "20261224-101112-ffff";
        let broken_dir = env.store.run_dir(broken_id).unwrap();
        fs::create_dir_all(&broken_dir).unwrap();
        fs::write(broken_dir.join("run.json"), b"{roto").unwrap();

        let list = commands::list_runs(&env.manager).await.unwrap();
        assert_eq!(list.items.len(), 2);
        assert_eq!(list.warnings.len(), 1);
        assert!(list.warnings[0].contains(broken_id));
        let expected_order: Vec<String> = env
            .store
            .list()
            .unwrap()
            .0
            .into_iter()
            .filter(|run| run.id == id1 || run.id == id2)
            .map(|run| run.id)
            .collect();
        let actual_order: Vec<String> = list.items.iter().map(|item| item.id.clone()).collect();
        assert_eq!(actual_order, expected_order);
        let item1 = list.items.iter().find(|item| item.id == id1).unwrap();
        assert_eq!(item1.project_id, project1.id);
        let item2 = list.items.iter().find(|item| item.id == id2).unwrap();
        assert_eq!(item2.project_id, project2.id);
        assert_eq!(item2.task_count, 0);
        assert!(!item2.stopped);

        commands::remove_project(&env.manager, &project2.id)
            .await
            .unwrap();
        let list = commands::list_runs(&env.manager).await.unwrap();
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].id, id1);
        assert_eq!(list.warnings.len(), 1);

        commands::discard_run(&env.manager, &id1).await.unwrap();
    }

    #[tokio::test]
    async fn aprobaciones_aceptan_los_dos_alcances_de_cambios() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        env.runner.reply_json(
            "drafter",
            draft_json(
                "mejora",
                "Mejora",
                vec![task_json("Aplicar", "Hazla.", &["src/app.js"])],
            ),
        );
        env.push_happy_reviews();
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        let view = commands::approval_view(&env.manager, &id).await.unwrap();

        env.runner.reply_json(
            "drafter",
            draft_json(
                "mejora-dos",
                "Mejora dos",
                vec![task_json("Aplicar dos", "Hazla.", &["src/app.js"])],
            ),
        );
        env.push_happy_reviews();
        commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::RequestChanges {
                tree: view.tree,
                comment: "Cambia el alcance".to_owned(),
                scope: ScopeInput::Spec,
                skip_review: false,
            },
        )
        .await
        .unwrap();
        let run = wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        assert_eq!(
            run.change.as_ref().map(|change| change.title.as_str()),
            Some("Mejora dos")
        );
        assert!(
            env.runner
                .requests()
                .iter()
                .any(|request| request.prompt.contains("Cambia el alcance")),
            "el borrador reintentado debe recibir el comentario"
        );

        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::Approve { tree: view.tree },
        )
        .await
        .unwrap();
        let started = Arc::new(Notify::new());
        env.runner.push(
            "implementer",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        started.notified().await;
        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn pausar_no_duplica_trabajo_ni_deja_reserva() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::pause_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(!details.working);
        assert_eq!(details.last_error, None);
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn tipo_de_ejecucion_se_guarda_y_aparece_en_la_lista() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;

        for (kind, expected) in [(RunKind::Bug, "bug"), (RunKind::Change, "change")] {
            let started = Arc::new(Notify::new());
            env.runner.push(
                "drafter",
                FakeStep::WaitCancel {
                    started: started.clone(),
                },
            );
            let id = commands::start_run(
                &env.manager,
                &project.id,
                "Petición",
                kind,
                None,
                None,
                None,
                None,
            )
            .await
            .unwrap();
            started.notified().await;
            assert_eq!(env.store.load(&id).unwrap().kind, kind);
            let list = commands::list_runs(&env.manager).await.unwrap();
            let item = list.items.iter().find(|item| item.id == id).unwrap();
            assert_eq!(item.kind, kind);
            assert_eq!(serde_json::to_value(item).unwrap()["kind"], expected);
            commands::pause_run(&env.manager, &id).await.unwrap();
            commands::discard_run(&env.manager, &id).await.unwrap();
        }
    }

    #[tokio::test]
    async fn ejecucion_guardada_sin_kind_se_trata_como_cambio() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Antigua",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        commands::pause_run(&env.manager, &id).await.unwrap();
        let path = env.store.run_dir(&id).unwrap().join("run.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(value.as_object_mut().unwrap().remove("kind").is_some());
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();

        let loaded = env.store.load(&id).unwrap();
        assert_eq!(loaded.kind, RunKind::Change);
        let list = commands::list_runs(&env.manager).await.unwrap();
        assert_eq!(list.items[0].kind, RunKind::Change);
        assert_eq!(
            serde_json::to_value(&list.items[0]).unwrap()["kind"],
            "change"
        );
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn revise_run_redacta_de_nuevo_y_avanza_en_segundo_plano() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let id = run_hasta_ayuda_implementando(&env, &project.id).await;

        env.runner.reply_json(
            "drafter",
            draft_json(
                "mejora-dos",
                "Mejora corregida",
                vec![task_json("Aplicar dos", "Hazla.", &["src/app.js"])],
            ),
        );
        env.push_happy_reviews();
        commands::revise_run(&env.manager, &id, "El diagnóstico no es correcto")
            .await
            .unwrap();
        let run = wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        assert_eq!(
            run.change.as_ref().map(|change| change.title.as_str()),
            Some("Mejora corregida")
        );
        assert_eq!(run.spec_feedback, None);
        let prompts: Vec<String> = env
            .runner
            .requests()
            .into_iter()
            .filter(|request| request.function == "drafter")
            .map(|request| request.prompt)
            .collect();
        assert_eq!(prompts.len(), 2);
        assert!(
            prompts[1].contains("El diagnóstico no es correcto"),
            "{}",
            prompts[1]
        );
        assert!(
            prompts[1].contains("La implementación se detuvo:"),
            "{}",
            prompts[1]
        );
        let events = commands::run_events(&env.manager, &id, 0).await.unwrap();
        assert!(events
            .events
            .iter()
            .any(|event| event.message == "Corrección de la propuesta solicitada"));
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn revise_run_acepta_comentario_vacio() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let id = run_hasta_ayuda_implementando(&env, &project.id).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        commands::revise_run(&env.manager, &id, "   ")
            .await
            .unwrap();
        started.notified().await;
        let run = env.store.load(&id).unwrap();
        assert_eq!(run.phase, Phase::Drafting);
        assert_eq!(run.help, None);
        assert!(!run.redrafted);
        let feedback = run.spec_feedback.as_ref().unwrap();
        assert!(
            feedback.comment.starts_with("La implementación se detuvo:"),
            "{}",
            feedback.comment
        );
        assert!(!feedback.after_code);
        let requests = env.runner.requests();
        let last = requests
            .iter()
            .rev()
            .find(|request| request.function == "drafter")
            .unwrap();
        assert!(
            last.prompt.contains("La implementación se detuvo:"),
            "{}",
            last.prompt
        );
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(details.working);
        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn revise_run_en_otra_fase_falla_sin_cambiar_disco() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        env.runner
            .reply_error("drafter", AgentError::InvalidReply("primera".to_owned()));
        env.runner
            .reply_error("drafter", AgentError::InvalidReply("segunda".to_owned()));
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let failed = wait_phase(&env.manager, &id, Phase::NeedsHelp).await;
        assert_eq!(failed.help.as_ref().unwrap().resume_phase, Phase::Drafting);
        let run_dir = env.store.run_dir(&id).unwrap();
        let run_path = run_dir.join("run.json");
        let events_path = run_dir.join("events.jsonl");
        let before_run = fs::read(&run_path).unwrap();
        let before_events = fs::read(&events_path).unwrap();
        let err = commands::revise_run(&env.manager, &id, "comentario")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        assert_eq!(fs::read(&run_path).unwrap(), before_run);
        assert_eq!(fs::read(&events_path).unwrap(), before_events);
        assert_reservation_free(&env.manager, &env.repo);
        commands::discard_run(&env.manager, &id).await.unwrap();

        let env2 = TestEnv::new();
        let project2 = add_project(&env2.manager, &env2.repo).await;
        let started = Arc::new(Notify::new());
        env2.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id2 = commands::start_run(
            &env2.manager,
            &project2.id,
            "Pausa",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        commands::pause_run(&env2.manager, &id2).await.unwrap();
        let run_path2 = env2.store.run_dir(&id2).unwrap().join("run.json");
        let before_run2 = fs::read(&run_path2).unwrap();
        let err = commands::revise_run(&env2.manager, &id2, "")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        assert_eq!(fs::read(&run_path2).unwrap(), before_run2);
        assert_reservation_free(&env2.manager, &env2.repo);
        commands::discard_run(&env2.manager, &id2).await.unwrap();
    }

    #[tokio::test]
    async fn revise_run_con_ejecucion_en_marcha_falla_ocupado() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "En marcha",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        let run_path = env.store.run_dir(&id).unwrap().join("run.json");
        let before = fs::read(&run_path).unwrap();
        let retry_err = commands::retry_run(&env.manager, &id, None, None)
            .await
            .unwrap_err();
        let revise_err = commands::revise_run(&env.manager, &id, "")
            .await
            .unwrap_err();
        assert_eq!(revise_err.code, ErrorCode::Busy);
        assert_eq!(revise_err.code, retry_err.code);
        assert_eq!(fs::read(&run_path).unwrap(), before);
        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn dos_revise_run_simultaneas_solo_una_arranca_trabajo() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let id = run_hasta_ayuda_implementando(&env, &project.id).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let before_drafters = env
            .runner
            .requests()
            .iter()
            .filter(|request| request.function == "drafter")
            .count();
        let barrier = Arc::new(Barrier::new(2));
        let manager = env.manager.clone();
        let id_a = id.clone();
        let barrier_a = barrier.clone();
        let first = tokio::spawn(async move {
            barrier_a.wait().await;
            commands::revise_run(&manager, &id_a, "Uno").await
        });
        let manager = env.manager.clone();
        let id_b = id.clone();
        let barrier_b = barrier.clone();
        let second = tokio::spawn(async move {
            barrier_b.wait().await;
            commands::revise_run(&manager, &id_b, "Dos").await
        });
        let first = first.await.unwrap();
        let second = second.await.unwrap();
        match (first, second) {
            (Ok(()), Err(err)) | (Err(err), Ok(())) => {
                assert_eq!(err.code, ErrorCode::Busy);
            }
            (Ok(()), Ok(())) => panic!("se ejecutaron dos correcciones"),
            (Err(left), Err(right)) => {
                panic!("no se ejecutó ninguna: {left:?}, {right:?}")
            }
        }
        started.notified().await;
        let after_drafters = env
            .runner
            .requests()
            .iter()
            .filter(|request| request.function == "drafter")
            .count();
        assert_eq!(after_drafters, before_drafters + 1);
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::Drafting);
        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
        assert_reservation_free(&env.manager, &env.repo);
    }

    #[tokio::test]
    async fn add_project_emite_cambio_despues_de_guardar() {
        let env = TestEnv::new();
        let mut changes = env.manager.subscribe_changes();
        let manager = env.manager.clone();
        let path = env.repo.to_str().unwrap().to_owned();
        let task = tokio::spawn(async move { commands::add_project(&manager, &path).await });
        changes.changed().await.unwrap();
        let projects = commands::list_projects(&env.manager).await.unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].config.repo,
            fs::canonicalize(&env.repo).unwrap()
        );
        let result = task.await.unwrap().unwrap();
        assert_eq!(result.project.id, projects[0].id);
    }

    #[tokio::test]
    async fn remove_project_emite_cambio_despues_de_guardar() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let mut changes = env.manager.subscribe_changes();
        let manager = env.manager.clone();
        let id = project.id.clone();
        let task = tokio::spawn(async move { commands::remove_project(&manager, &id).await });
        changes.changed().await.unwrap();
        assert!(commands::list_projects(&env.manager)
            .await
            .unwrap()
            .is_empty());
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn decide_run_emite_cambio_despues_de_guardar() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        env.runner.reply_json(
            "drafter",
            draft_json(
                "mejora",
                "Mejora",
                vec![task_json("Aplicar", "Hazla.", &["src/app.js"])],
            ),
        );
        env.push_happy_reviews();
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        let started = Arc::new(Notify::new());
        env.runner.push(
            "implementer",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );

        let mut changes = env.manager.subscribe_changes();
        let manager = env.manager.clone();
        let decide_id = id.clone();
        let tree = view.tree.clone();
        let task = tokio::spawn(async move {
            commands::decide_run(&manager, &decide_id, DecisionInput::Approve { tree }).await
        });
        changes.changed().await.unwrap();
        assert_eq!(
            env.store.load(&id).unwrap().phase,
            Phase::Implementing {
                task: 0,
                attempt: 1
            }
        );
        task.await.unwrap().unwrap();
        started.notified().await;
        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn retry_run_emite_cambio_despues_de_guardar() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        env.runner
            .reply_error("drafter", AgentError::InvalidReply("primera".to_owned()));
        env.runner
            .reply_error("drafter", AgentError::InvalidReply("segunda".to_owned()));
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let failed = wait_phase(&env.manager, &id, Phase::NeedsHelp).await;
        assert_eq!(failed.help.as_ref().unwrap().resume_phase, Phase::Drafting);

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let mut changes = env.manager.subscribe_changes();
        let manager = env.manager.clone();
        let retry_id = id.clone();
        let task =
            tokio::spawn(async move { commands::retry_run(&manager, &retry_id, None, None).await });
        changes.changed().await.unwrap();
        let run = env.store.load(&id).unwrap();
        assert_eq!(run.phase, Phase::Drafting);
        assert_eq!(run.help, None);
        task.await.unwrap().unwrap();
        started.notified().await;
        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn decide_run_salta_la_revision_y_la_pide_despues() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let draft = |title: &str| {
            draft_json(
                "mejora",
                title,
                vec![task_json("Aplicar", "Hazla.", &["src/app.js"])],
            )
        };
        env.runner.reply_json("drafter", draft("Mejora"));
        env.push_happy_reviews();
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;

        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        let err =
            commands::decide_run(&env.manager, &id, DecisionInput::Review { tree: view.tree })
                .await
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        assert_reservation_free(&env.manager, &env.repo);

        env.runner.reply_json("drafter", draft("Mejora retocada"));
        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::RequestChanges {
                tree: view.tree,
                comment: "Cambia el título".to_owned(),
                scope: ScopeInput::Spec,
                skip_review: true,
            },
        )
        .await
        .unwrap();
        let run = wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        assert_eq!(run.change.as_ref().unwrap().title, "Mejora retocada");
        assert!(run.spec_unreviewed);
        assert_eq!(run.spec_reviews.len(), 2);

        env.push_happy_reviews();
        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        commands::decide_run(&env.manager, &id, DecisionInput::Review { tree: view.tree })
            .await
            .unwrap();
        let run = wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        assert!(!run.spec_unreviewed);
        assert_eq!(run.spec_reviews.len(), 4);
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn dismiss_findings_avisa_y_funciona_con_otra_ejecucion_en_marcha() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        env.runner.reply_json(
            "drafter",
            draft_json(
                "mejora",
                "Mejora",
                vec![task_json("Aplicar", "Hazla.", &["src/app.js"])],
            ),
        );
        env.runner
            .reply_json("comprehension", review_json("Se entiende.", vec![]));
        env.runner.reply_json(
            "design",
            review_json(
                "Falta algo.",
                vec![json!({
                    "blocking": false,
                    "quote": "src/app.js",
                    "problem": "Falta un caso",
                    "suggestion": "Añádelo"
                })],
            ),
        );
        let start = |request: &'static str| {
            commands::start_run(
                &env.manager,
                &project.id,
                request,
                RunKind::Change,
                None,
                None,
                None,
                None,
            )
        };
        let id = start("Primera").await.unwrap();
        let run = wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        let finding = run
            .spec_reviews
            .iter()
            .flat_map(|review| &review.findings)
            .next()
            .expect("la revisión deja un hallazgo");
        let refs = [FindingRef {
            quote: finding.quote.clone(),
            problem: finding.problem.clone(),
        }];

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let other = start("Segunda").await.unwrap();
        started.notified().await;

        let is_dismissed = || {
            env.store
                .load(&id)
                .unwrap()
                .spec_reviews
                .iter()
                .flat_map(|review| &review.findings)
                .any(|finding| finding.dismissed)
        };
        for dismissed in [true, false] {
            let mut changes = env.manager.subscribe_changes();
            commands::dismiss_findings(&env.manager, &id, ReviewStage::Spec, &refs, dismissed)
                .await
                .unwrap();
            assert!(changes.has_changed().unwrap());
            changes.mark_unchanged();
            assert_eq!(is_dismissed(), dismissed);
        }

        let path = env.store.run_dir(&id).unwrap().join("run.json");
        let before = fs::read(&path).unwrap();
        let changes = env.manager.subscribe_changes();
        let err = commands::dismiss_findings(&env.manager, &id, ReviewStage::Diff, &refs, true)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        assert!(!changes.has_changed().unwrap());
        assert_eq!(fs::read(&path).unwrap(), before);

        commands::pause_run(&env.manager, &other).await.unwrap();
        commands::discard_run(&env.manager, &other).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn revise_run_emite_cambio_despues_de_guardar() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let id = run_hasta_ayuda_implementando(&env, &project.id).await;

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let mut changes = env.manager.subscribe_changes();
        let manager = env.manager.clone();
        let revise_id = id.clone();
        let task = tokio::spawn(async move {
            commands::revise_run(&manager, &revise_id, "Corrige la propuesta").await
        });
        changes.changed().await.unwrap();
        let run = env.store.load(&id).unwrap();
        assert_eq!(run.phase, Phase::Drafting);
        assert_eq!(run.help, None);
        task.await.unwrap().unwrap();
        started.notified().await;
        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn discard_run_emite_cambio_despues_de_guardar() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        commands::pause_run(&env.manager, &id).await.unwrap();

        let mut changes = env.manager.subscribe_changes();
        let manager = env.manager.clone();
        let discard_id = id.clone();
        let task = tokio::spawn(async move { commands::discard_run(&manager, &discard_id).await });
        changes.changed().await.unwrap();
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::Discarded);
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn fin_del_trabajo_emite_cambio_despues_de_guardar() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let started = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitReply {
                started: started.clone(),
                release: release.clone(),
                reply: Ok(agent_reply_json(draft_json(
                    "mejora",
                    "Mejora",
                    vec![task_json("Aplicar", "Hazla.", &["src/app.js"])],
                ))),
            },
        );
        env.push_happy_reviews();
        let id = commands::start_run(
            &env.manager,
            &project.id,
            "Petición",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;

        let mut changes = env.manager.subscribe_changes();
        release.notify_one();
        changes.changed().await.unwrap();
        assert_eq!(env.store.load(&id).unwrap().phase, Phase::AwaitingSpec);
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(!details.working);
        assert_eq!(details.last_error, None);
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[tokio::test]
    async fn project_usage_solo_cuenta_las_ejecuciones_del_proyecto() {
        let env = TestEnv::new();
        let mine = env.manager.add_project(env.repo.to_str().unwrap()).await;
        let mine = mine.unwrap().project;
        let other = env.new_repo("otro");
        let other = env.manager.add_project(other.to_str().unwrap()).await;
        let other = other.unwrap().project;
        for project in [&mine, &other] {
            env.runner.reply_error(
                "drafter",
                AgentError::ModelUnavailable("sin cupo".to_owned()),
            );
            let id = env
                .manager
                .start_run(
                    &project.id,
                    "Petición",
                    RunKind::Change,
                    None,
                    None,
                    None,
                    None,
                )
                .await
                .unwrap();
            env.manager.wait_idle_for_test(&id).await;
        }

        let usage = env.manager.project_usage(&mine.id).await.unwrap();

        assert_eq!(usage.report.runs, 1);
        assert_eq!(usage.report.models.len(), 1);
        assert_eq!(usage.report.models[0].calls, 1);
        assert_eq!(usage.report.models[0].failed, 1);
        assert!(usage.warnings.is_empty());
    }

    fn write_spec(repo: &Path) {
        fs::create_dir_all(repo.join("openspec/specs/pagos")).unwrap();
        fs::write(
            repo.join("openspec/specs/pagos/spec.md"),
            "## Requirements\n\n### Requirement: Total\n\nEl sistema SHALL sumar.\n",
        )
        .unwrap();
        git_ok(repo, &["add", "-A"]);
        git_ok(repo, &["commit", "-q", "-m", "especificaciones"]);
    }

    async fn wait_drift(manager: &RunManager, id: &str) -> DriftState {
        let mut changes = manager.inner.changes.subscribe();
        loop {
            let state = manager.drift_state(id).await.unwrap();
            if !state.working {
                return state;
            }
            changes.changed().await.unwrap();
        }
    }

    fn park_drift(env: &TestEnv) -> Arc<Notify> {
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drift:pagos",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        started
    }

    #[tokio::test]
    async fn la_comprobacion_informa_su_estado_cuenta_en_uso_y_se_puede_cancelar() {
        let env = TestEnv::new();
        let project = add_project(&env.manager, &env.repo).await;
        let id = project.id.as_str();

        let state = commands::drift_state(&env.manager, id).await.unwrap();
        assert_eq!(
            serde_json::to_value(&state).unwrap(),
            json!({"working": false, "done": 0, "total": 0, "report": null,
                   "stale": false, "lastError": null})
        );

        commands::start_drift(&env.manager, id).await.unwrap();
        let state = wait_drift(&env.manager, id).await;
        assert_eq!(
            state.last_error.as_deref(),
            Some("Este proyecto todavía no tiene especificaciones. Se crean al entregar cambios.")
        );

        write_spec(&env.repo);
        let difference = json!({
            "requirement": "Total", "kind": "deviation", "priority": "high",
            "summary": "Resta en vez de sumar.",
            "evidence": [{"path": "src/app.js", "quote": "export const total = 10;"}],
            "action": "code"
        });
        env.runner
            .reply_json("drift:pagos", json!({"differences": [difference]}));
        commands::start_drift(&env.manager, id).await.unwrap();
        let state = wait_drift(&env.manager, id).await;
        assert_eq!(state.last_error, None);
        assert!(!state.stale);
        let report = state.report.unwrap();
        let value = serde_json::to_value(&report).unwrap();
        let keys: BTreeSet<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            BTreeSet::from([
                "branch",
                "calls",
                "capabilities",
                "choice",
                "commit",
                "createdAt"
            ])
        );
        assert_eq!(
            value["capabilities"],
            json!([{"name": "pagos", "requirements": 1, "error": null, "differences": [difference]}])
        );

        git_ok(&env.repo, &["commit", "-q", "--allow-empty", "-m", "otro"]);
        assert!(commands::drift_state(&env.manager, id).await.unwrap().stale);

        let started = park_drift(&env);
        commands::start_drift(&env.manager, id).await.unwrap();
        started.notified().await;
        let state = commands::drift_state(&env.manager, id).await.unwrap();
        assert!(state.working);
        assert!(!state.stale);
        assert_eq!((state.done, state.total), (0, 1));
        let err = commands::start_drift(&env.manager, id).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Busy);
        assert_eq!(
            err.message,
            "Ya se están comprobando las especificaciones de este proyecto."
        );
        let err = commands::remove_project(&env.manager, id)
            .await
            .unwrap_err();
        assert_eq!(
            err.message,
            "Se están comprobando las especificaciones de este proyecto. Cancela la comprobación antes de quitarlo."
        );

        commands::cancel_drift(&env.manager, id).await.unwrap();
        let state = commands::drift_state(&env.manager, id).await.unwrap();
        assert!(!state.working);
        assert_eq!(state.last_error, None);
        assert_eq!(state.report, Some(report));
        commands::cancel_drift(&env.manager, id).await.unwrap();

        let usage = commands::project_usage(&env.manager, id).await.unwrap();
        assert_eq!(usage.report.runs, 0);
        assert_eq!(usage.report.models.len(), 1);
        assert_eq!(usage.report.models[0].calls, 2);
        assert_eq!(usage.report.models[0].failed, 1);

        let dir = env.store.drift_dir(id).unwrap();
        fs::write(dir.join("report.json"), "{roto").unwrap();
        let state = commands::drift_state(&env.manager, id).await.unwrap();
        assert_eq!(state.report, None);
        assert_eq!(
            state.last_error.as_deref(),
            Some("No se pudo leer el último informe. Vuelve a comprobar.")
        );

        commands::remove_project(&env.manager, id).await.unwrap();
        assert!(!dir.exists());
    }

    #[tokio::test]
    async fn el_cierre_cancela_las_comprobaciones_y_no_admite_nuevas() {
        let env = TestEnv::new();
        write_spec(&env.repo);
        let project = add_project(&env.manager, &env.repo).await;
        let started = park_drift(&env);
        commands::start_drift(&env.manager, &project.id)
            .await
            .unwrap();
        started.notified().await;

        let manager = env.manager.clone();
        tokio::task::spawn_blocking(move || manager.shutdown(Duration::from_secs(5)))
            .await
            .unwrap();

        assert!(lock_state(&env.manager.inner).drifts.is_empty());
        let state = commands::drift_state(&env.manager, &project.id)
            .await
            .unwrap();
        assert_eq!(state.report, None);
        assert_eq!(state.last_error, None);
        assert!(!env
            .store
            .drift_dir(&project.id)
            .unwrap()
            .join("work")
            .exists());
        let err = commands::start_drift(&env.manager, &project.id)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Busy);
    }
    #[test]
    fn mensajes_de_error_y_enlaces_de_subida() {
        assert_eq!(
            push_reason_message("origin", PushReason::Auth),
            "Git no ha podido iniciar sesión en «origin». Comprueba tu sesión y vuelve a intentarlo."
        );
        assert_eq!(
            push_reason_message("origin", PushReason::Rejected),
            "«origin» ya tiene esa rama con otro contenido. No se ha sobrescrito."
        );
        assert_eq!(
            push_reason_message("origin", PushReason::Network),
            "No se ha podido conectar con «origin»."
        );
        assert_eq!(
            push_reason_message("origin", PushReason::Hook),
            "Un hook de tu repositorio ha impedido subir la rama."
        );
        assert_eq!(
            push_reason_message("origin", PushReason::BranchMissing),
            "La rama ya no está en tu repositorio."
        );
        assert_eq!(
            push_reason_message("origin", PushReason::TimedOut),
            "La subida ha tardado demasiado y se ha detenido."
        );
        assert_eq!(
            push_reason_message("origin", PushReason::Other),
            "No se ha podido subir la rama."
        );
        assert_eq!(
            push_reason_message("https://usuario:token@host/r", PushReason::Network),
            "No se ha podido conectar con «https://host/r»."
        );

        let branch: OpenTarget = serde_json::from_value(json!("branch")).unwrap();
        let pr: OpenTarget = serde_json::from_value(json!("pullRequest")).unwrap();
        assert_eq!(branch, OpenTarget::Branch);
        assert_eq!(pr, OpenTarget::PullRequest);

        let mut run: Run = serde_json::from_value(json!({
            "id": "20261224-101112-a1b2",
            "createdAt": "2026-12-24T10:11:12Z",
            "request": "Petición",
            "project": {"repo": "/tmp/proyecto", "baseBranch": "main"},
            "models": Models::default(),
            "phase": {"name": "delivered"}
        }))
        .unwrap();
        assert!(pushed_link(&run, OpenTarget::Branch).is_err());
        run.pushed = Some(Pushed {
            remote: "origin".to_owned(),
            commit: "abc".to_owned(),
            at: "2026-12-24T10:12:00Z".to_owned(),
            links: None,
        });
        assert!(pushed_link(&run, OpenTarget::PullRequest).is_err());
        run.pushed.as_mut().unwrap().links = Some(WebLinks {
            branch: "https://github.com/O/R/tree/harness/1".to_owned(),
            pull_request: "https://github.com/O/R/compare/main...harness/1?expand=1".to_owned(),
        });
        assert_eq!(
            pushed_link(&run, OpenTarget::Branch).unwrap(),
            "https://github.com/O/R/tree/harness/1"
        );
        assert_eq!(
            pushed_link(&run, OpenTarget::PullRequest).unwrap(),
            "https://github.com/O/R/compare/main...harness/1?expand=1"
        );
        run.pushed.as_mut().unwrap().links.as_mut().unwrap().branch =
            "http://github.com/O/R/tree/harness/1".to_owned();
        assert!(pushed_link(&run, OpenTarget::Branch).is_err());
        run.pushed.as_mut().unwrap().links.as_mut().unwrap().branch =
            "https://github.com/O/R/tree/harness/1\nmal".to_owned();
        assert!(pushed_link(&run, OpenTarget::Branch).is_err());
    }

    fn shell_quote(value: &str) -> String {
        format!("'{}'", value.replace('\'', "'\\''"))
    }

    async fn delivered_run(env: &TestEnv) -> (Project, String, String) {
        let project = add_project(&env.manager, &env.repo).await;
        let engine =
            harness_core::Engine::new(env.store.clone(), env.runner.clone(), env.dirs.clone());
        let run = engine
            .start(harness_core::NewRun {
                agents: Vec::new(),
                corrects: None,
                request: "Petición".to_owned(),
                project: project.config.clone(),
                models: Models::default(),
                kind: RunKind::Change,
                depth: harness_core::Depth::Quick,
                skills: Vec::new(),
            })
            .unwrap();
        let id = run.id.clone();
        let head = git_ok(&env.repo, &["rev-parse", "HEAD"]).trim().to_owned();
        let tree = git_ok(&env.repo, &["rev-parse", "HEAD^{tree}"])
            .trim()
            .to_owned();
        let commit = git_ok(
            &env.repo,
            &[
                "-c",
                "user.name=Prueba",
                "-c",
                "user.email=prueba@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit-tree",
                &tree,
                "-p",
                &head,
                "-m",
                "rama",
            ],
        )
        .trim()
        .to_owned();
        let branch = format!("harness/{id}");
        git_ok(
            &env.repo,
            &["update-ref", &format!("refs/heads/{branch}"), &commit],
        );
        let mut stored = env.store.load(&id).unwrap();
        stored.phase = Phase::Delivered;
        stored.archived = true;
        stored.head = Some(commit.clone());
        env.store.save(&stored).unwrap();
        (project, id, commit)
    }

    fn init_bare(env: &TestEnv, name: &str) -> String {
        let bare = env.tmp_path().join(name);
        fs::create_dir_all(&bare).unwrap();
        git_ok(&bare, &["init", "-q", "--bare"]);
        bare.to_string_lossy().into_owned()
    }

    async fn wait_file(path: &Path) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while fs::read_to_string(path)
            .map(|text| text.trim().is_empty())
            .unwrap_or(true)
        {
            assert!(Instant::now() < deadline, "no apareció {}", path.display());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    #[test]
    fn subida_del_puente_aislada_de_la_configuracion_global() {
        if std::env::var("HARNESS_APP_PUSH_CHILD").is_ok() {
            return;
        }
        let tmp = tempdir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let output = Command::new(exe)
            .arg("runs::tests::push_bridge_child")
            .arg("--exact")
            .arg("--nocapture")
            .env("HARNESS_APP_PUSH_CHILD", "1")
            .env("HOME", tmp.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "el hijo falló:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[tokio::test]
    async fn push_bridge_child() {
        if std::env::var("HARNESS_APP_PUSH_CHILD").is_err() {
            return;
        }
        puente_objetivos_y_fase().await;
        puente_subida_correcta().await;
        puente_rechazo_hook_y_reintento().await;
        puente_credenciales_y_enlaces().await;
        puente_subida_con_otra_ejecucion().await;
        puente_dos_subidas_bloqueo_y_pushing().await;
        puente_cierre_cancela_y_reinicia().await;
        puente_open_pushed_sin_enlaces().await;
        puente_proyecto_nuevo_hasta_el_repositorio().await;
    }

    async fn puente_proyecto_nuevo_hasta_el_repositorio() {
        let env = TestEnv::new();
        let parent = env.tmp_path().join("proyectos");
        fs::create_dir_all(&parent).unwrap();
        let parent = parent.to_string_lossy().into_owned();
        let project = commands::create_project(&env.manager, &parent, "Mi tienda")
            .await
            .unwrap();
        assert!(project.fresh);
        assert_eq!(project.name, "Mi tienda");
        assert_eq!(project.config.base_branch, "main");
        let repo = project.config.repo.clone();
        let first = git_ok(&repo, &["rev-parse", "main"]).trim().to_owned();
        let err = commands::create_project(&env.manager, &parent, "Mi tienda")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(
            commands::list_projects(&env.manager).await.unwrap().len(),
            1
        );

        // Hasta tener la primera versión solo admite ese tipo de petición.
        let start = |kind| {
            commands::start_run(
                &env.manager,
                &project.id,
                "Una tienda",
                kind,
                None,
                None,
                None,
                None,
            )
        };
        for kind in [RunKind::Change, RunKind::Bug] {
            assert_eq!(start(kind).await.unwrap_err().code, ErrorCode::Invalid);
        }

        let mut draft = draft_json(
            "primera-version",
            "Primera versión",
            vec![task_json("Esqueleto", "Créalo.", &["app.js"])],
        );
        draft["commands"] = json!({
            "setup": ["echo 1 > versiones.lock"],
            "checks": [{"name": "tests", "command": "test -f app.js", "fix": null}]
        });
        env.runner.reply_json("drafter", draft);
        env.push_happy_reviews();
        let id = start(RunKind::Project).await.unwrap();
        wait_phase(&env.manager, &id, Phase::AwaitingSpec).await;
        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        assert_eq!(view.run.project.checks[0].name, "tests");
        let saved = env.manager.projects().get(&project.id).unwrap();
        assert!(saved.fresh && saved.config.checks.is_empty());

        env.runner.push(
            "implementer",
            FakeStep::Act {
                action: Arc::new(|req| {
                    fs::write(req.cwd.join("app.js"), "export const total = 1;\n").unwrap();
                }),
                reply: Ok(agent_reply_json(json!({"ok": true}))),
            },
        );
        env.runner
            .reply_json("diff", review_json("Se puede entregar.", vec![]));
        commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::Approve { tree: view.tree },
        )
        .await
        .unwrap();
        wait_phase(&env.manager, &id, Phase::AwaitingResult).await;
        let gh = FakeGh::new(&env, "gh-falso", "exit 1");
        let err = commands::create_repository(&env.manager, &id, "mi-tienda", &gh.dirs)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        let view = commands::approval_view(&env.manager, &id).await.unwrap();
        commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::Approve { tree: view.tree },
        )
        .await
        .unwrap();
        wait_phase(&env.manager, &id, Phase::Delivered).await;
        wait_until_idle(&env.manager, &id).await;

        let saved = env.manager.projects().get(&project.id).unwrap();
        assert!(!saved.fresh);
        assert_eq!(saved.config.setup, vec!["echo 1 > versiones.lock"]);
        assert_eq!(saved.config.checks[0].command, "test -f app.js");
        assert_eq!(
            start(RunKind::Project).await.unwrap_err().code,
            ErrorCode::Invalid
        );
        assert_eq!(git_ok(&repo, &["rev-parse", "main"]).trim(), first);
        let branch = format!("harness/{id}");
        assert_eq!(
            git_ok(&repo, &["show", &format!("{branch}:versiones.lock")]).trim(),
            "1"
        );

        // Si la app se cerró antes de guardar los comandos, se guardan al arrancar.
        env.manager
            .projects()
            .modify(&project.id, |project| {
                project.fresh = true;
                project.config.checks.clear();
                Ok(())
            })
            .unwrap();
        env.manager.recover();
        let saved = env.manager.projects().get(&project.id).unwrap();
        assert!(!saved.fresh && saved.config.checks.len() == 1);

        // Un nombre ocupado no deja remoto ni sube nada.
        gh.script("echo 'Name already exists on this account' >&2; exit 1");
        let err = commands::create_repository(&env.manager, &id, "mi-tienda", &gh.dirs)
            .await
            .unwrap_err();
        assert!(err.message.contains("Ya tienes un repositorio «mi-tienda»"));
        assert!(git_ok(&repo, &["remote"]).trim().is_empty());

        // El repositorio se crea y la subida falla: «Subir rama» completa las dos.
        let bare = init_bare(&env, "github.git");
        let missing = env.tmp_path().join("no-existe.git");
        gh.script(&format!(
            "git -C '{}' remote add origin '{}'",
            repo.display(),
            missing.display()
        ));
        commands::create_repository(&env.manager, &id, "mi-tienda", &gh.dirs)
            .await
            .unwrap_err();
        assert!(env.store.load(&id).unwrap().pushed.is_none());
        git_ok(&repo, &["remote", "set-url", "origin", &bare]);
        commands::push_run(&env.manager, &id, "origin")
            .await
            .unwrap();
        let heads = git_ok(&repo, &["ls-remote", "--heads", &bare]);
        assert_eq!(heads.lines().count(), 2, "{heads}");
        assert!(heads.contains(&format!("{first}\trefs/heads/main")));
        assert!(heads.contains(&format!("refs/heads/{branch}")));
        assert!(env.store.load(&id).unwrap().pushed.is_some());

        let err = commands::create_repository(&env.manager, &id, "otro", &gh.dirs)
            .await
            .unwrap_err();
        assert!(err.message.contains("ya tiene un remoto"));
    }

    async fn puente_objetivos_y_fase() {
        let env = TestEnv::new();
        let (_, id, _) = delivered_run(&env).await;
        assert!(commands::push_targets(&env.manager, &id)
            .await
            .unwrap()
            .is_empty());
        let bare = init_bare(&env, "remoto.git");
        git_ok(&env.repo, &["remote", "add", "origin", &bare]);
        git_ok(
            &env.repo,
            &[
                "remote",
                "add",
                "alfa",
                "https://usuario:token@github.com/O/A.git",
            ],
        );
        let targets = commands::push_targets(&env.manager, &id).await.unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].name, "origin");
        assert_eq!(targets[1].name, "alfa");
        let json = serde_json::to_value(&targets).unwrap();
        assert_eq!(
            json,
            json!([
                {"name": "origin", "url": bare},
                {"name": "alfa", "url": "https://github.com/O/A.git"}
            ])
        );
        assert!(!json.to_string().contains("token"));

        let engine =
            harness_core::Engine::new(env.store.clone(), env.runner.clone(), env.dirs.clone());
        let pending = engine
            .start(harness_core::NewRun {
                agents: Vec::new(),
                corrects: None,
                request: "Sin entregar".to_owned(),
                project: env.project_config(),
                models: Models::default(),
                kind: RunKind::Change,
                depth: harness_core::Depth::Quick,
                skills: Vec::new(),
            })
            .unwrap();
        let err = commands::push_targets(&env.manager, &pending.id)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        let err = commands::push_run(&env.manager, &pending.id, "origin")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::WrongPhase);
        assert!(env.store.events(&pending.id).unwrap().is_empty());
    }

    async fn puente_subida_correcta() {
        let env = TestEnv::new();
        let (_, id, commit) = delivered_run(&env).await;
        let bare = init_bare(&env, "remoto.git");
        git_ok(&env.repo, &["remote", "add", "origin", &bare]);
        commands::push_run(&env.manager, &id, "origin")
            .await
            .unwrap();
        let branch = format!("harness/{id}");
        assert_eq!(git_ok(&env.repo, &["rev-parse", &branch]).trim(), commit);
        let run = env.store.load(&id).unwrap();
        let pushed = run.pushed.clone().unwrap();
        assert_eq!(pushed.remote, "origin");
        assert_eq!(pushed.commit, commit);
        assert!(!pushed.at.is_empty());
        assert_eq!(pushed.links, None);
        assert_eq!(
            git_ok(&env.repo, &["ls-remote", "--heads", &bare]).trim(),
            format!("{commit}\trefs/heads/{branch}")
        );
        let events = env.store.events(&id).unwrap();
        assert!(events.iter().any(|event| {
            event.kind == EventKind::Info && event.message == "Rama subida a origin"
        }));
        assert!(!env.repo.join(".git/hooks/pre-push").exists());
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(!details.pushing);

        commands::push_run(&env.manager, &id, "origin")
            .await
            .unwrap();
        assert_eq!(env.store.load(&id).unwrap().pushed.unwrap().commit, commit);
        assert_eq!(
            git_ok(&env.repo, &["ls-remote", "--heads", &bare]).trim(),
            format!("{commit}\trefs/heads/{branch}")
        );
    }

    async fn puente_rechazo_hook_y_reintento() {
        let env = TestEnv::new();
        let (_, id, _) = delivered_run(&env).await;
        let bare = init_bare(&env, "remoto.git");
        git_ok(&env.repo, &["remote", "add", "origin", &bare]);
        let branch = format!("harness/{id}");
        let hook = env.repo.join(".git/hooks/pre-push");
        fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        let err = commands::push_run(&env.manager, &id, "origin")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Other);
        assert_eq!(
            err.message.lines().next().unwrap(),
            "Un hook de tu repositorio ha impedido subir la rama."
        );
        assert!(env.store.load(&id).unwrap().pushed.is_none());
        let events = env.store.events(&id).unwrap();
        assert!(events.iter().any(|event| {
            event.kind == EventKind::Warning
                && event.message == "Un hook de tu repositorio ha impedido subir la rama."
        }));
        assert_eq!(
            git_ok(&env.repo, &["ls-remote", "--heads", &bare]).trim(),
            ""
        );
        fs::remove_file(&hook).unwrap();
        commands::push_run(&env.manager, &id, "origin")
            .await
            .unwrap();
        let pushed = env.store.load(&id).unwrap().pushed.unwrap();
        assert_eq!(pushed.remote, "origin");
        assert_eq!(
            git_ok(&env.repo, &["ls-remote", "--heads", &bare])
                .trim()
                .split('\t')
                .nth(1),
            Some(format!("refs/heads/{branch}").as_str())
        );
    }

    async fn puente_credenciales_y_enlaces() {
        let env = TestEnv::new();
        let (_, id, commit) = delivered_run(&env).await;
        git_ok(
            &env.repo,
            &[
                "remote",
                "add",
                "origin",
                "https://usuario:token@github.com/O/R.git",
            ],
        );
        let targets = commands::push_targets(&env.manager, &id).await.unwrap();
        assert_eq!(
            targets,
            vec![Remote {
                name: "origin".to_owned(),
                url: "https://github.com/O/R.git".to_owned()
            }]
        );
        assert!(!serde_json::to_string(&targets).unwrap().contains("token"));

        let real_git = git_bin();
        let wrapper_dir = env.tmp_path().join("bin-push");
        fs::create_dir_all(&wrapper_dir).unwrap();
        let wrapper = wrapper_dir.join("git");
        let original_path = std::env::var_os("PATH").unwrap_or_default();
        let set_wrapper_path = || {
            let mut dirs = vec![wrapper_dir.clone()];
            dirs.extend(std::env::split_paths(&original_path));
            std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());
        };
        let write_wrapper = |script: &str| {
            fs::write(&wrapper, script).unwrap();
            fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let success_script = format!(
            "#!/bin/sh\nfor arg in \"$@\"; do\n  if [ \"$arg\" = \"push\" ]; then\n    printf '\\trefs/heads/x:refs/heads/x\\t[new branch]\\nDone\\n'\n    exit 0\n  fi\ndone\nexec {} \"$@\"\n",
            shell_quote(&real_git.to_string_lossy())
        );
        write_wrapper(&success_script);
        set_wrapper_path();
        commands::push_run(&env.manager, &id, "origin")
            .await
            .unwrap();
        let branch = format!("harness/{id}");
        let run_file = env.store.run_dir(&id).unwrap().join("run.json");
        let raw = fs::read_to_string(&run_file).unwrap();
        assert!(!raw.contains("usuario"));
        assert!(!raw.contains(":token@"));
        assert!(!raw.contains("https://usuario"));
        let pushed = env.store.load(&id).unwrap().pushed.unwrap();
        assert_eq!(pushed.commit, commit);
        let links = pushed.links.unwrap();
        assert_eq!(
            links.branch,
            format!("https://github.com/O/R/tree/{branch}")
        );
        assert_eq!(
            links.pull_request,
            format!("https://github.com/O/R/compare/main...{branch}?expand=1")
        );
        let events = env.store.events(&id).unwrap();
        assert!(events
            .iter()
            .all(|event| !event.message.contains("usuario") && !event.message.contains("token")));

        let (_, id2, _) = delivered_run(&env).await;
        git_ok(
            &env.repo,
            &[
                "remote",
                "set-url",
                "origin",
                "https://usuario:token@github.com/O/R.git",
            ],
        );
        let failure_script = format!(
            "#!/bin/sh\nfor arg in \"$@\"; do\n  if [ \"$arg\" = \"push\" ]; then\n    printf '%s\\n' \"fatal: Authentication failed for 'https://usuario:token@github.com/O/R.git/'\" >&2\n    exit 1\n  fi\ndone\nexec {} \"$@\"\n",
            shell_quote(&real_git.to_string_lossy())
        );
        write_wrapper(&failure_script);
        let err = commands::push_run(&env.manager, &id2, "origin")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Other);
        let mut lines = err.message.lines();
        assert_eq!(
            lines.next().unwrap(),
            "Git no ha podido iniciar sesión en «origin». Comprueba tu sesión y vuelve a intentarlo."
        );
        let detail = lines.collect::<Vec<_>>().join("\n");
        assert!(!detail.contains("usuario"));
        assert!(!detail.contains("token"));
        assert!(detail.contains("https://github.com/O/R.git/"));
        assert!(!detail.contains("--porcelain"));
        let raw2 = fs::read_to_string(env.store.run_dir(&id2).unwrap().join("run.json")).unwrap();
        assert!(!raw2.contains("usuario"));
        assert!(!raw2.contains(":token@"));
        let events2 = env.store.events(&id2).unwrap();
        assert!(events2.iter().any(|event| {
            event.kind == EventKind::Warning
                && event.message == "Git no ha podido iniciar sesión en «origin». Comprueba tu sesión y vuelve a intentarlo."
        }));
        assert!(events2
            .iter()
            .all(|event| !event.message.contains("usuario") && !event.message.contains("token")));
        std::env::set_var("PATH", original_path);
    }

    struct FakeGh {
        dir: PathBuf,
        dirs: SearchDirs,
    }

    impl FakeGh {
        fn new(env: &TestEnv, name: &str, script: &str) -> Self {
            let dir = env.tmp_path().join(name);
            fs::create_dir_all(&dir).unwrap();
            let gh = Self {
                dirs: SearchDirs::new(vec![
                    dir.clone(),
                    PathBuf::from("/bin"),
                    PathBuf::from("/usr/bin"),
                ]),
                dir,
            };
            gh.script(script);
            gh
        }

        fn script(&self, script: &str) {
            let path = self.dir.join("gh");
            fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn pull_json(state: &str, conclusion: &str) -> String {
        json!([{
            "number": 7,
            "url": "https://github.com/O/R/pull/7",
            "state": state,
            "isDraft": false,
            "isCrossRepository": false,
            "statusCheckRollup": [
                {"name": "lint", "status": "COMPLETED", "conclusion": conclusion}
            ]
        }])
        .to_string()
    }

    async fn pushed_to(env: &TestEnv, url: &str) -> String {
        let (_, id, commit) = delivered_run(env).await;
        git_ok(&env.repo, &["remote", "add", "origin", url]);
        let mut run = env.store.load(&id).unwrap();
        run.pushed = Some(Pushed {
            remote: "origin".to_owned(),
            commit,
            at: now_rfc3339().unwrap(),
            links: web_links(url, &format!("harness/{id}"), "main"),
        });
        env.store.save(&run).unwrap();
        id
    }

    #[tokio::test]
    async fn pull_request_se_crea_se_guarda_y_se_actualiza() {
        let env = TestEnv::new();
        let id = pushed_to(&env, "https://usuario:token@github.com/O/R.git").await;
        let gh = FakeGh::new(&env, "gh-falso", "exit 0");

        let draft = commands::pull_request_draft(&env.manager, &id, &gh.dirs)
            .await
            .unwrap();
        assert_eq!(draft.repo, "O/R");
        assert_eq!(draft.base, "main");
        assert_eq!(draft.head, format!("harness/{id}"));
        assert_eq!(draft.problem, None);
        let missing = SearchDirs::new(vec![env.tmp_path().join("vacia")]);
        let draft = commands::pull_request_draft(&env.manager, &id, &missing)
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(&draft).unwrap()["problem"],
            json!("notInstalled")
        );

        // La lista solo la encuentra después de crearla.
        gh.script(&format!(
            "if [ \"$2\" = create ]; then\n  printf '%s\\n' \"$@\" > {0}/args; cat > {0}/body\n  echo https://github.com/O/R/pull/7\nelif [ -f {0}/args ]; then\n  echo {1}\nelse\n  echo '[]'\nfi",
            shell_quote(&gh.dir.to_string_lossy()),
            shell_quote(&pull_json("OPEN", "SUCCESS"))
        ));
        let changes = env.manager.subscribe_changes();
        commands::create_pull_request(
            &env.manager,
            &id,
            " Título ",
            "Cuerpo\ncon líneas",
            true,
            &gh.dirs,
        )
        .await
        .unwrap();
        assert!(changes.has_changed().unwrap());
        let args = fs::read_to_string(gh.dir.join("args")).unwrap();
        assert!(args.lines().any(|line| line == "--title=Título"));
        assert!(args.lines().any(|line| line == "--draft"));
        assert_eq!(
            fs::read_to_string(gh.dir.join("body")).unwrap(),
            "Cuerpo\ncon líneas"
        );
        let info = env.store.load(&id).unwrap().pull_request.unwrap();
        assert_eq!(
            (
                info.pull.number,
                info.pull.checks.passed,
                info.repo.as_str()
            ),
            (7, 1, "O/R")
        );
        assert_eq!(
            env.manager
                .resolve_pushed_link(&id, OpenTarget::PullRequest)
                .await
                .unwrap(),
            "https://github.com/O/R/pull/7"
        );

        gh.script(&format!(
            "echo {}",
            shell_quote(&pull_json("MERGED", "FAILURE"))
        ));
        let events = env.store.events(&id).unwrap().len();
        commands::refresh_pull_request(&env.manager, &id, &gh.dirs)
            .await
            .unwrap();
        let info = env.store.load(&id).unwrap().pull_request.unwrap();
        assert_eq!(info.pull.state, harness_workspace::PullState::Merged);
        assert_eq!(info.pull.checks.failed, ["lint"]);
        assert_eq!(env.store.events(&id).unwrap().len(), events);

        gh.script("echo '[]'");
        let err = commands::refresh_pull_request(&env.manager, &id, &gh.dirs)
            .await
            .unwrap_err();
        assert_eq!(err.message, PULL_MISSING);
        assert_eq!(
            env.store.load(&id).unwrap().pull_request.unwrap(),
            info,
            "se conserva lo último"
        );
    }

    #[tokio::test]
    async fn pull_request_explica_los_fallos_y_no_guarda_nada() {
        let env = TestEnv::new();
        let id = pushed_to(&env, "git@github.com:O/R.git").await;
        let gh = FakeGh::new(
            &env,
            "gh-falso",
            "echo 'To get started, please run: gh auth login' >&2; exit 4",
        );
        for (title, body) in [
            ("  ", String::new()),
            ("dos\nlíneas", String::new()),
            ("largo", "x".repeat(60_001)),
        ] {
            let err =
                commands::create_pull_request(&env.manager, &id, title, &body, false, &gh.dirs)
                    .await
                    .unwrap_err();
            assert_eq!(err.code, ErrorCode::Invalid);
        }
        let err = commands::create_pull_request(&env.manager, &id, "T", "", false, &gh.dirs)
            .await
            .unwrap_err();
        assert_eq!(
            err.message.lines().next().unwrap(),
            "GitHub no reconoce tu sesión. Ejecuta gh auth login y vuelve a intentarlo."
        );
        assert!(err.message.lines().count() > 1);
        assert!(env.store.load(&id).unwrap().pull_request.is_none());
        let last = env.store.events(&id).unwrap().pop().unwrap();
        assert_eq!(last.kind, EventKind::Warning);
        assert!(!last.message.contains('\n'));

        let started = gh.dir.join("empezado");
        gh.script(&format!(
            "touch {}; exec sleep 30",
            shell_quote(&started.to_string_lossy())
        ));
        let manager = env.manager.clone();
        let (task_id, dirs) = (id.clone(), gh.dirs.clone());
        let task = tokio::spawn(async move {
            commands::create_pull_request(&manager, &task_id, "T", "", false, &dirs).await
        });
        tokio::time::timeout(Duration::from_secs(10), async {
            while !started.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("gh debe arrancar");
        let busy = commands::create_pull_request(&env.manager, &id, "T", "", false, &gh.dirs)
            .await
            .unwrap_err();
        assert_eq!(busy.code, ErrorCode::Busy);
        let manager = env.manager.clone();
        tokio::task::spawn_blocking(move || manager.shutdown(Duration::from_secs(5)))
            .await
            .unwrap();
        assert!(task.await.unwrap().is_err());
    }

    #[tokio::test]
    async fn pull_request_solo_con_la_rama_en_github() {
        let env = TestEnv::new();
        let id = pushed_to(&env, "git@gitlab.com:O/R.git").await;
        let gh = FakeGh::new(&env, "gh-falso", "exit 0");
        let err = commands::pull_request_draft(&env.manager, &id, &gh.dirs)
            .await
            .unwrap_err();
        assert_eq!(err.message, PULL_NOT_GITHUB);
        let mut run = env.store.load(&id).unwrap();
        run.pushed = None;
        env.store.save(&run).unwrap();
        let err = commands::pull_request_draft(&env.manager, &id, &gh.dirs)
            .await
            .unwrap_err();
        assert_eq!(err.message, PULL_NOT_PUSHED);
    }

    fn comments_json(state: &str, branch: &str, commit: &str) -> String {
        json!({"data": {"repository": {"pullRequest": {
            "number": 7, "url": "https://github.com/O/R/pull/7", "state": state,
            "isDraft": false, "headRefName": branch, "headRefOid": commit,
            "isCrossRepository": false,
            "reviewThreads": {"totalCount": 1, "nodes": [{
                "id": "T1", "isResolved": false, "isOutdated": false, "path": "src/app.js",
                "line": 1, "originalLine": 1,
                "comments": {"totalCount": 1, "nodes": [{
                    "author": {"login": "ana"}, "body": "Falta el IVA",
                    "url": "https://github.com/O/R/pull/7#discussion_r1",
                    "createdAt": "2026-12-25T10:00:00Z", "isMinimized": false
                }]}
            }]},
            "reviews": {"totalCount": 0, "nodes": []},
            "comments": {"totalCount": 0, "nodes": []},
            "commits": {"nodes": [{"commit": {"oid": commit, "statusCheckRollup": {
                "contexts": {"totalCount": 1, "nodes": [{
                    "__typename": "CheckRun", "databaseId": 55, "name": "verify",
                    "status": "COMPLETED", "conclusion": "FAILURE",
                    "detailsUrl": "https://github.com/O/R/actions/runs/1/job/55",
                    "title": null, "summary": null,
                    "checkSuite": {
                        "app": {"slug": "github-actions"},
                        "workflowRun": {"workflow": {"name": "CI"}}
                    }
                }]}
            }}}]}
        }}}})
        .to_string()
    }

    /// `gh` falso que responde a la lista de pull requests, a los comentarios y a los
    /// registros, y apunta cada registro que se le pide.
    fn gh_answers(state: &str, branch: &str, commit: &str) -> String {
        format!(
            "case \"$*\" in *jobs/55/logs*) echo x >> \"$0.logs\"; echo '2026-12-25T10:00:00.0000000Z ##[group]Run npm test'; echo '2026-12-25T10:00:00.0000000Z ##[endgroup]'; echo '2026-12-25T10:00:01.0000000Z total mal'; echo '2026-12-25T10:00:02.0000000Z ##[error]Process completed with exit code 1.'; exit 0;; esac\nif [ \"$1\" = api ]; then echo {}; else echo {}; fi",
            shell_quote(&comments_json(state, branch, commit)),
            shell_quote(&pull_json(state, "SUCCESS"))
        )
    }

    async fn with_pull(env: &TestEnv, gh: &FakeGh) -> (String, String) {
        let id = pushed_to(env, "https://github.com/O/R.git").await;
        let commit = env.store.load(&id).unwrap().pushed.unwrap().commit;
        gh.script(&gh_answers("OPEN", &format!("harness/{id}"), &commit));
        commands::refresh_pull_request(&env.manager, &id, &gh.dirs)
            .await
            .unwrap();
        (id, commit)
    }

    #[tokio::test]
    async fn comentarios_y_correccion_parten_de_la_rama_entregada() {
        let env = TestEnv::new();
        let gh = FakeGh::new(&env, "gh-falso", "exit 0");
        let (id, commit) = with_pull(&env, &gh).await;
        let before = env.store.load(&id).unwrap();

        let found = commands::pull_request_comments(&env.manager, &id, &gh.dirs)
            .await
            .unwrap();
        assert!(found.open && found.up_to_date && !found.truncated);
        assert_eq!(found.comments[0].body, "Falta el IVA");
        let value = serde_json::to_value(&found).unwrap();
        assert_eq!(value["upToDate"], json!(true));
        assert_eq!(value["comments"][0]["kind"], json!("thread"));
        assert_eq!(
            value["failedChecks"],
            json!([{
                "id": "check:CI/verify", "name": "verify", "workflow": "CI", "summary": null,
                "log": "Run npm test\ntotal mal\nError: Process completed with exit code 1.",
                "logError": false, "url": "https://github.com/O/R/actions/runs/1/job/55"
            }])
        );
        assert_eq!(value["checksPending"], json!(false));

        for request in [" ".to_owned(), "x".repeat(60_001)] {
            let err = commands::start_correction(&env.manager, &id, &request, &gh.dirs)
                .await
                .unwrap_err();
            assert_eq!(err.code, ErrorCode::Invalid);
        }
        let runs = env.store.list().unwrap().0.len();
        let branch = format!("harness/{id}");
        for (state, head, message) in [
            ("MERGED", commit.as_str(), PULL_CLOSED),
            ("OPEN", "0123456789abcdef", PULL_OTHER_COMMITS),
        ] {
            gh.script(&gh_answers(state, &branch, head));
            let err = commands::start_correction(&env.manager, &id, "Corrige", &gh.dirs)
                .await
                .unwrap_err();
            assert_eq!(err.message, message);
        }
        assert_eq!(env.store.list().unwrap().0.len(), runs);

        gh.script(&gh_answers("OPEN", &branch, &commit));
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let new = commands::start_correction(&env.manager, &id, "Corrige el IVA", &gh.dirs)
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(10), started.notified())
            .await
            .expect("la corrección debe redactarse");
        commands::pause_run(&env.manager, &new).await.unwrap();
        let run = env.store.load(&new).unwrap();
        assert_eq!(run.request, "Corrige el IVA");
        assert_eq!(run.project.base_branch, branch);
        assert_eq!(run.base_commit.as_deref(), Some(commit.as_str()));
        assert_eq!(
            run.corrects,
            Some(Correction {
                run_id: id.clone(),
                remote: "origin".to_owned(),
                repo: "O/R".to_owned(),
                number: 7,
                url: "https://github.com/O/R/pull/7".to_owned(),
                branch,
            })
        );
        assert_eq!(env.store.load(&id).unwrap(), before);
        let logs = fs::read_to_string(gh.dir.join("gh.logs")).unwrap();
        assert_eq!(
            logs.lines().count(),
            1,
            "empezar no vuelve a leer registros"
        );
    }

    /// Ejecución entregada que corrige una pull request de `branch`, con la rama ya en `url`.
    async fn delivered_correction(env: &TestEnv, url: &str, branch: &str) -> (String, String) {
        let (_, id, commit) = delivered_run(env).await;
        git_ok(&env.repo, &["remote", "add", "origin", url]);
        let mut run = env.store.load(&id).unwrap();
        run.corrects = Some(Correction {
            run_id: "20261224-101112-a1b2".to_owned(),
            remote: "origin".to_owned(),
            repo: "o/r".to_owned(),
            number: 7,
            url: "https://github.com/O/R/pull/7".to_owned(),
            branch: branch.to_owned(),
        });
        env.store.save(&run).unwrap();
        (id, commit)
    }

    fn remote_commit(bare: &str, branch: &str) -> String {
        git_ok(
            Path::new(bare),
            &[
                "for-each-ref",
                "--format=%(objectname)",
                &format!("refs/heads/{branch}"),
            ],
        )
        .trim()
        .to_owned()
    }

    #[tokio::test]
    async fn la_correccion_no_se_sube_si_la_pull_request_ya_no_esta_abierta() {
        let branch = "harness/20261224-101112-a1b2";
        let env = TestEnv::new();
        let (id, commit) = delivered_correction(&env, "https://github.com/O/R.git", branch).await;
        let gh = FakeGh::new(&env, "gh-falso", &gh_answers("CLOSED", branch, &commit));
        for script in [
            gh_answers("CLOSED", branch, &commit),
            "echo '[]'".to_owned(),
        ] {
            gh.script(&script);
            let err = commands::push_correction(&env.manager, &id, false, &gh.dirs)
                .await
                .unwrap_err();
            assert!(
                err.message.contains("#7 ya no está abierta"),
                "{}",
                err.message
            );
        }
        git_ok(
            &env.repo,
            &[
                "remote",
                "set-url",
                "origin",
                "https://github.com/O/otro.git",
            ],
        );
        let err = commands::push_correction(&env.manager, &id, false, &gh.dirs)
            .await
            .unwrap_err();
        assert!(
            err.message.contains("ya no apunta a o/r"),
            "{}",
            err.message
        );
        let run = env.store.load(&id).unwrap();
        assert!(run.pushed.is_none() && run.corrects.is_some());
    }

    #[tokio::test]
    async fn la_correccion_hace_avanzar_la_rama_de_la_pull_request_o_va_aparte() {
        let branch = "harness/20261224-101112-a1b2";
        for separate in [false, true] {
            let env = TestEnv::new();
            let bare = init_bare(&env, "remoto.git");
            let (id, commit) = delivered_correction(&env, &bare, branch).await;
            git_ok(
                &env.repo,
                &["push", "-q", &bare, &format!("main:refs/heads/{branch}")],
            );
            let original = remote_commit(&bare, branch);
            assert_ne!(original, commit);
            let own = format!("harness/{id}");
            if separate {
                let none = SearchDirs::new(Vec::new());
                commands::push_correction(&env.manager, &id, true, &none)
                    .await
                    .unwrap();
                assert_eq!(remote_commit(&bare, branch), original);
                assert_eq!(remote_commit(&bare, &own), commit);
                let run = env.store.load(&id).unwrap();
                assert_eq!((run.corrects, run.pull_request), (None, None));
                assert!(run.pushed.is_some());
                continue;
            }
            let run = env.store.load(&id).unwrap();
            let pull = PullRequest {
                number: 7,
                url: "https://github.com/O/R/pull/7".to_owned(),
                state: PullState::Open,
                draft: false,
                review: None,
                checks: Default::default(),
            };
            let guard = env.manager.start_push(&id).unwrap();
            env.manager
                .push_delivered(
                    &run,
                    "origin",
                    branch,
                    Some((pull, "O/R".to_owned())),
                    &guard,
                )
                .await
                .unwrap();
            assert_eq!(remote_commit(&bare, branch), commit);
            assert_eq!(remote_commit(&bare, &own), "");
            let run = env.store.load(&id).unwrap();
            assert_eq!(run.pushed.unwrap().commit, commit);
            assert_eq!(run.pull_request.unwrap().pull.number, 7);
            assert!(run.corrects.is_some());
        }
    }

    async fn puente_subida_con_otra_ejecucion() {
        let env = TestEnv::new();
        let (project, id, _) = delivered_run(&env).await;
        let bare = init_bare(&env, "remoto.git");
        git_ok(&env.repo, &["remote", "add", "origin", &bare]);
        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let other = commands::start_run(
            &env.manager,
            &project.id,
            "Otra",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        started.notified().await;
        assert!(lock_state(&env.manager.inner)
            .reservations
            .contains_key(&project.config.repo));
        commands::push_run(&env.manager, &id, "origin")
            .await
            .unwrap();
        assert!(env.store.load(&id).unwrap().pushed.is_some());
        commands::pause_run(&env.manager, &other).await.unwrap();
    }

    async fn puente_dos_subidas_bloqueo_y_pushing() {
        let env = TestEnv::new();
        let (_, id, _) = delivered_run(&env).await;
        let bare = init_bare(&env, "remoto.git");
        git_ok(&env.repo, &["remote", "add", "origin", &bare]);
        let marker = env.tmp_path().join("hook-pid");
        let release = env.tmp_path().join("release");
        let hook = env.repo.join(".git/hooks/pre-push");
        fs::write(
            &hook,
            format!(
                "#!/bin/sh\necho $$ > {}\nwhile [ ! -f {} ]; do sleep 0.05; done\nexit 0\n",
                shell_quote(&marker.to_string_lossy()),
                shell_quote(&release.to_string_lossy())
            ),
        )
        .unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        let manager = env.manager.clone();
        let id_clone = id.clone();
        let handle =
            tokio::spawn(async move { commands::push_run(&manager, &id_clone, "origin").await });
        wait_file(&marker).await;
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(details.pushing);
        let err = commands::push_run(&env.manager, &id, "origin")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Busy);
        assert_eq!(err.message, PUSH_BUSY);
        let lock = env.store.lock(&id).unwrap();
        fs::write(&release, "ya").unwrap();
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert!(
            !handle.is_finished(),
            "la subida no debe rendirse al primer intento"
        );
        drop(lock);
        tokio::time::timeout(Duration::from_secs(10), handle)
            .await
            .expect("la subida no terminó")
            .unwrap()
            .unwrap();
        assert!(!commands::get_run(&env.manager, &id).await.unwrap().pushing);
        assert!(env.store.load(&id).unwrap().pushed.is_some());
        let pid: u32 = fs::read_to_string(&marker).unwrap().trim().parse().unwrap();
        let mut alive = process_alive(pid);
        for _ in 0..50 {
            if !alive {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            alive = process_alive(pid);
        }
        assert!(!alive);
    }

    async fn puente_cierre_cancela_y_reinicia() {
        let env = TestEnv::new();
        let (_, id, _) = delivered_run(&env).await;
        let bare = init_bare(&env, "remoto.git");
        git_ok(&env.repo, &["remote", "add", "origin", &bare]);
        let marker = env.tmp_path().join("hook-pid");
        let hook = env.repo.join(".git/hooks/pre-push");
        fs::write(
            &hook,
            format!(
                "#!/bin/sh\necho $$ > {}\nsleep 60\n",
                shell_quote(&marker.to_string_lossy())
            ),
        )
        .unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        let manager = env.manager.clone();
        let id_clone = id.clone();
        let handle =
            tokio::spawn(async move { commands::push_run(&manager, &id_clone, "origin").await });
        wait_file(&marker).await;
        let pid: u32 = fs::read_to_string(&marker).unwrap().trim().parse().unwrap();
        let manager = env.manager.clone();
        let started = Instant::now();
        tokio::task::spawn_blocking(move || manager.shutdown(Duration::from_secs(5)))
            .await
            .unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        let _ = tokio::time::timeout(Duration::from_secs(5), handle).await;
        let mut alive = process_alive(pid);
        for _ in 0..50 {
            if !alive {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            alive = process_alive(pid);
        }
        assert!(!alive, "el hook sigue vivo");
        assert!(lock_state(&env.manager.inner).pushes.is_empty());
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert!(!details.pushing);
        assert!(env.store.load(&id).unwrap().pushed.is_none());

        fs::write(&hook, "#!/bin/sh\nexit 0\n").unwrap();
        let store = env.store.clone();
        let mut restarted = false;
        for _ in 0..100 {
            if !store.lock(&id).is_err() {
                restarted = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(restarted, "el bloqueo de la ejecución no se liberó");
        let manager = RunManager::with_home(
            &env.root,
            env.runner.clone(),
            env.dirs.clone(),
            env.tmp_path().join("home-otra"),
            env.stores(),
        )
        .unwrap();
        manager.push_run(&id, "origin").await.unwrap();
        assert!(env.store.load(&id).unwrap().pushed.is_some());
    }

    async fn puente_open_pushed_sin_enlaces() {
        let env = TestEnv::new();
        let (_, id, _) = delivered_run(&env).await;
        let err = commands::open_pushed(&env.manager, &id, OpenTarget::Branch)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Other);
        assert_eq!(err.message, "Todavía no se ha subido la rama.");
        let mut run = env.store.load(&id).unwrap();
        run.pushed = Some(Pushed {
            remote: "origin".to_owned(),
            commit: "abc".to_owned(),
            at: "2026-12-24T10:12:00Z".to_owned(),
            links: None,
        });
        env.store.save(&run).unwrap();
        let err = commands::open_pushed(&env.manager, &id, OpenTarget::PullRequest)
            .await
            .unwrap_err();
        assert_eq!(err.message, "Esta subida no tiene enlaces para abrir.");
        run.pushed.as_mut().unwrap().links = Some(WebLinks {
            branch: "https://github.com/O/R/tree/harness/1".to_owned(),
            pull_request: "https://github.com/O/R/compare/main...harness/1?expand=1".to_owned(),
        });
        env.store.save(&run).unwrap();
        assert_eq!(
            env.manager
                .resolve_pushed_link(&id, OpenTarget::Branch)
                .await
                .unwrap(),
            "https://github.com/O/R/tree/harness/1"
        );
        assert_eq!(
            env.manager
                .resolve_pushed_link(&id, OpenTarget::PullRequest)
                .await
                .unwrap(),
            "https://github.com/O/R/compare/main...harness/1?expand=1"
        );
        run.pushed.as_mut().unwrap().links.as_mut().unwrap().branch =
            "file:///etc/passwd".to_owned();
        env.store.save(&run).unwrap();
        let err = commands::open_pushed(&env.manager, &id, OpenTarget::Branch)
            .await
            .unwrap_err();
        assert_eq!(err.message, "El enlace guardado no es válido.");
    }

    #[test]
    fn validacion_de_modelos_rechaza_esfuerzo_invalido_y_admite_mismo_modelo_con_otro() {
        let mut models = Models::default();
        models.drafter.effort = Some("--malo".to_owned());
        let err = validate_models(models).unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(
            err.fields.unwrap()["models.drafter"],
            "Elige otro esfuerzo."
        );

        let mut models = Models::default();
        models.implementer.effort = Some("low".to_owned());
        models.escalation = Some(models.implementer.clone());
        let err = validate_models(models).unwrap_err();
        assert_eq!(
            err.fields.unwrap()["models.escalation"],
            "Elige un modelo distinto del que implementa, o el mismo con otro esfuerzo."
        );

        let mut models = Models::default();
        models.implementer.effort = Some("low".to_owned());
        let mut escalation = models.implementer.clone();
        escalation.effort = Some("high".to_owned());
        models.escalation = Some(escalation);
        let valid = validate_models(models).unwrap();
        assert_eq!(valid.implementer.effort.as_deref(), Some("low"));
        assert_eq!(
            valid
                .escalation
                .as_ref()
                .and_then(|choice| choice.effort.as_deref()),
            Some("high")
        );
    }
}
