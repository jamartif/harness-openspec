//! Tipos de estado del motor y errores comunes.

use std::io;
use std::path::PathBuf;

use harness_agents::{AgentError, ExecCli, ModelChoice, Usage};
use harness_knowledge::{Fragment, Unreadable};
use harness_skills::Origin;
use harness_workspace::{ChangedFile, PullRequest, WebLinks, WorkspaceError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::spec_changes::SpecChange;

/// Tiempo límite por omisión de cada comprobación o comando de preparación.
pub const DEFAULT_CHECK_TIMEOUT_SECS: u64 = 1800;

/// Tipo de petición.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RunKind {
    #[default]
    Change,
    Bug,
    Project,
}

/// Revisión elegida al pedir un cambio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Depth {
    #[default]
    Quick,
    Full,
}

/// Alcance propuesto antes de redactar y lo que se decidió sobre él.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Scoping {
    /// 1 en la primera; sube con cada propuesta.
    pub revision: u32,
    pub proposal: ScopeProposal,
    /// `None` hasta que se aprueba.
    pub decision: Option<ScopeDecision>,
    /// Comentario con el que se pidió otro alcance.
    pub feedback: Option<String>,
    /// Cambios pedidos después de aprobarlo.
    pub amendments: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ScopeProposal {
    pub goal: String,
    pub included: Vec<String>,
    pub excluded: Vec<String>,
    pub alternatives: Vec<Alternative>,
    /// Índice en `alternatives`.
    pub recommended: usize,
    pub questions: Vec<ScopeQuestion>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Alternative {
    pub name: String,
    pub description: String,
    pub tradeoffs: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ScopeQuestion {
    pub question: String,
    pub assumption: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ScopeDecision {
    pub alternative: usize,
    /// Una por pregunta; vacía significa que vale la suposición.
    pub answers: Vec<String>,
    pub comment: String,
}

/// Ejecución completa, tal como se guarda en `run.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub created_at: String,
    pub request: String,
    pub project: ProjectConfig,
    pub models: Models,
    #[serde(default)]
    pub kind: RunKind,
    pub phase: Phase,
    #[serde(default)]
    pub base_commit: Option<String>,
    #[serde(default)]
    pub head: Option<String>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub baseline: Vec<CheckResult>,
    /// Las comprobaciones de partida siguen en marcha mientras se redacta o se prepara el alcance.
    #[serde(default, skip_serializing_if = "is_false")]
    pub baseline_pending: bool,
    #[serde(default)]
    pub change: Option<Change>,
    #[serde(default)]
    pub spec_reviews: Vec<Review>,
    #[serde(default)]
    pub diff_reviews: Vec<Review>,
    #[serde(default)]
    pub spec_feedback: Option<Feedback>,
    #[serde(default)]
    pub redrafted: bool,
    /// En `Drafting`, no revisar la propuesta al terminar; después, que la
    /// propuesta actual no se ha revisado.
    #[serde(default, skip_serializing_if = "is_false")]
    pub spec_unreviewed: bool,
    #[serde(default)]
    pub diff_fixed: bool,
    /// El reintento conserva lo editado y prueba primero a arreglarlo y comprobarlo.
    #[serde(default, skip_serializing_if = "is_false")]
    pub retry_edits: bool,
    #[serde(default)]
    pub reproduction: Option<Reproduction>,
    #[serde(default)]
    pub result: Option<ResultSummary>,
    #[serde(default)]
    pub knowledge: Option<Knowledge>,
    #[serde(default)]
    pub skills: Vec<RunSkill>,
    #[serde(default)]
    pub agents: Vec<RunAgent>,
    #[serde(default)]
    pub calls: Vec<CallRecord>,
    #[serde(default)]
    pub help: Option<Help>,
    #[serde(default)]
    pub attempts: Vec<AttemptRecord>,
    /// `false` en las ejecuciones guardadas antes de registrar los intentos.
    #[serde(default)]
    pub attempts_complete: bool,
    /// Tokens gastados cuando el usuario decidió seguir por última vez.
    #[serde(default)]
    pub tokens_accepted: u64,
    #[serde(default)]
    pub depth: Depth,
    #[serde(default)]
    pub scoping: Option<Scoping>,
    /// Última subida de la rama entregada, si la hay.
    #[serde(default)]
    pub pushed: Option<Pushed>,
    /// Última información conocida de la pull request, si la hay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullInfo>,
    /// Pull request que corrige esta ejecución, si es una corrección.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corrects: Option<Correction>,
}

/// Pull request que corrige una ejecución.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Correction {
    pub run_id: String,
    pub remote: String,
    pub repo: String,
    pub number: u64,
    pub url: String,
    pub branch: String,
}

/// Skill usada por una ejecución, con su contenido guardado en `skills.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSkill {
    pub id: String,
    pub name: String,
    pub origin: Origin,
    pub hash: String,
    pub roles: Vec<Role>,
    pub include_documents: bool,
}

/// Agente propio de una ejecución, congelado al empezar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunAgent {
    pub id: String,
    pub name: String,
    pub kind: AgentKind,
    pub paths: Vec<String>,
    pub stages: Vec<ReviewStage>,
    pub choice: Option<ModelChoice>,
    pub skills: Vec<String>,
    pub hash: String,
}

/// Uso de un agente propio en la ejecución.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Implementer,
    Reviewer,
}

/// Revisión en la que participa un agente propio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewStage {
    Spec,
    Diff,
}

/// Cambio de modelo o retiro de un agente al reintentar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentOverride {
    pub id: String,
    pub choice: Option<ModelChoice>,
}

/// Rama subida a un remoto, con el commit que tenía al subirla y sus enlaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pushed {
    pub remote: String,
    pub commit: String,
    pub at: String,
    #[serde(default)]
    pub links: Option<WebLinks>,
}

/// Última información conocida de la pull request de la rama entregada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullInfo {
    #[serde(flatten)]
    pub pull: PullRequest,
    pub repo: String,
    pub checked_at: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Run {
    /// Rama de la pull request que se corrige o, si no es una corrección, `harness/<id>`.
    pub fn pull_branch(&self) -> String {
        self.corrects
            .as_ref()
            .map(|correction| correction.branch.clone())
            .unwrap_or_else(|| format!("harness/{}", self.id))
    }

    /// Entrada y salida de todas las llamadas; lo no informado cuenta como cero.
    pub fn tokens_used(&self) -> u64 {
        self.calls
            .iter()
            .flat_map(|call| [call.usage.input_tokens, call.usage.output_tokens])
            .fold(0, |total, tokens| total.saturating_add(tokens.unwrap_or(0)))
    }
}

/// Intento verificado de una tarea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptRecord {
    /// Modelo que hizo el intento.
    pub choice: ModelChoice,
    /// Modelo que implementaba la ejecución en ese momento.
    pub implementer: ModelChoice,
    pub attempt: u8,
    pub escalated: bool,
    pub passed: bool,
}

/// Diagnóstico de un bug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnosis {
    #[serde(default)]
    pub expected: String,
    #[serde(default)]
    pub observed: String,
    #[serde(default)]
    pub cause: String,
}

/// Evidencia de la reproducción de un bug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reproduction {
    #[serde(default)]
    pub checks: Vec<CheckResult>,
    #[serde(default)]
    pub commit: String,
    #[serde(default)]
    pub test_files: Vec<String>,
    #[serde(default)]
    pub files: Vec<String>,
}

/// Configuración del proyecto sobre el que se ejecuta el cambio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectConfig {
    pub repo: PathBuf,
    pub base_branch: String,
    #[serde(default)]
    pub setup: Vec<String>,
    #[serde(default)]
    pub checks: Vec<Check>,
    #[serde(default = "default_check_timeout_secs")]
    pub check_timeout_secs: u64,
    #[serde(default)]
    pub documents: Vec<PathBuf>,
    #[serde(default)]
    pub document_exclusions: Vec<String>,
    /// Tokens que puede gastar una ejecución antes de parar.
    #[serde(default)]
    pub token_limit: Option<u64>,
}

const fn default_check_timeout_secs() -> u64 {
    DEFAULT_CHECK_TIMEOUT_SECS
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            repo: PathBuf::new(),
            base_branch: String::new(),
            setup: Vec::new(),
            checks: Vec::new(),
            check_timeout_secs: DEFAULT_CHECK_TIMEOUT_SECS,
            documents: Vec::new(),
            document_exclusions: Vec::new(),
            token_limit: None,
        }
    }
}

/// Comprobación automática del proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub command: String,
    /// Orden opcional que arregla lo que esta comprobación detecta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// Modelos elegidos para cada función.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Models {
    pub drafter: ModelChoice,
    pub reviewer: ModelChoice,
    pub implementer: ModelChoice,
    /// Hace un tercer intento si una tarea falla dos veces la verificación.
    #[serde(default)]
    pub escalation: Option<ModelChoice>,
}

impl Models {
    /// El refuerzo, si hay uno distinto del modelo que hace la tarea.
    pub fn effective_escalation(&self, implementer: &ModelChoice) -> Option<&ModelChoice> {
        self.escalation
            .as_ref()
            .filter(|choice| *choice != implementer)
    }
}

impl Default for Models {
    fn default() -> Self {
        Self {
            drafter: ModelChoice {
                cli: ExecCli::Claude,
                model: "claude-opus-5-6".to_owned(),
                effort: None,
            },
            reviewer: ModelChoice {
                cli: ExecCli::Claude,
                model: "claude-opus-5-6".to_owned(),
                effort: None,
            },
            implementer: ModelChoice {
                cli: ExecCli::OpenCode,
                model: "opencode-go/deepseek-v4.1-flash".to_owned(),
                effort: None,
            },
            escalation: None,
        }
    }
}

/// Fase del flujo. Se serializa como objeto con `name` y, en su caso, sus datos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "name", rename_all = "camelCase")]
pub enum Phase {
    Preparing,
    Scoping,
    AwaitingScope,
    Drafting,
    ReviewingSpec,
    AwaitingSpec,
    Implementing { task: usize, attempt: u8 },
    ReviewingDiff,
    AwaitingResult,
    Delivering,
    Delivered,
    Discarded,
    NeedsHelp,
}

/// Resumen en lenguaje llano del cambio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub why: String,
    pub what: String,
}

/// Lee `overview` de forma tolerante: ausente, `null`, incompleto, de otro tipo
/// o con algún texto en blanco se guarda como `None`.
pub fn deserialize_overview<'de, D>(deserializer: D) -> Result<Option<Overview>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(overview_from_value))
}

fn overview_from_value(value: serde_json::Value) -> Option<Overview> {
    let object = value.as_object()?;
    if object.len() != 2 {
        return None;
    }
    let why = object.get("why")?.as_str()?;
    let what = object.get("what")?.as_str()?;
    if why.trim().is_empty() || what.trim().is_empty() {
        return None;
    }
    Some(Overview {
        why: why.to_owned(),
        what: what.to_owned(),
    })
}

/// Cambio de OpenSpec redactado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub skip_specs: bool,
    #[serde(default)]
    pub open_questions: Vec<String>,
    #[serde(default)]
    pub unverified: Vec<String>,
    #[serde(default)]
    pub diagnosis: Option<Diagnosis>,
    #[serde(default)]
    pub overview: Option<Overview>,
    #[serde(default)]
    pub no_reproduction_reason: Option<String>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub sources: Vec<SourceUse>,
    #[serde(default)]
    pub conflicts: Vec<String>,
}

/// Fuente en la que se apoya la propuesta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceUse {
    pub id: String,
    #[serde(rename = "use")]
    pub purpose: String,
}

/// Resultado de buscar en los documentos del proyecto durante la redacción.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Knowledge {
    #[serde(default)]
    pub feedback: Option<String>,
    #[serde(default)]
    pub files: usize,
    #[serde(default)]
    pub unreadable: Vec<Unreadable>,
    #[serde(default)]
    pub queries: Vec<String>,
    #[serde(default)]
    pub fragments: Vec<KnowledgeFragment>,
}

/// Fragmento de documento con el identificador que usa el redactor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnowledgeFragment {
    pub id: String,
    #[serde(flatten)]
    pub fragment: Fragment,
}

/// Tarea de implementación del cambio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub title: String,
    pub instructions: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub last_failure: Option<String>,
    #[serde(default)]
    pub reproduces: Vec<String>,
    #[serde(default)]
    pub may_edit_reproduction: bool,
}

/// Resultado de una comprobación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub name: String,
    pub passed: bool,
    pub failed_before: bool,
    #[serde(default)]
    pub timed_out: bool,
    pub output_tail: String,
    pub duration_ms: u64,
}

/// Revisión hecha por un revisor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub kind: ReviewKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub round: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    pub summary: String,
    #[serde(default)]
    pub findings: Vec<Finding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resolved: Vec<ResolvedFinding>,
}

/// Hallazgo anterior que el revisor de seguimiento dio por resuelto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedFinding {
    pub problem: String,
    pub blocking: bool,
    pub since: u8,
    pub note: String,
}

/// Tipo de revisión.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewKind {
    Comprehension,
    Design,
    Diff,
    Simplicity,
    Readiness,
    Custom,
}

/// Hallazgo de una revisión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub blocking: bool,
    pub quote: String,
    pub problem: String,
    pub suggestion: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u8>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub dismissed: bool,
}

/// Referencia exacta a un hallazgo de la última revisión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindingRef {
    pub quote: String,
    pub problem: String,
}

/// Resumen de lo que produce la implementación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultSummary {
    #[serde(default)]
    pub files: Vec<ChangedFile>,
    #[serde(default)]
    pub modified_tests: Vec<String>,
    #[serde(default)]
    pub extended_tests: Vec<String>,
    #[serde(default)]
    pub reproduction_changed: bool,
    #[serde(default)]
    pub checks: Vec<CheckResult>,
}

/// Vista completa para una aprobación, leída del commit de la ejecución.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalView {
    pub run: Run,
    pub tree: String,
    pub documents: Vec<Document>,
    pub patch: Option<String>,
    pub spec_changes: Vec<SpecChange>,
}

/// Documento del cambio que se muestra en una aprobación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub path: String,
    pub content: String,
}

/// Registro de una llamada a un agente.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallRecord {
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub choice: ModelChoice,
    pub usage: Usage,
    pub duration_ms: u64,
    pub ok: bool,
}

/// Función que cumple el agente en una llamada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Drafter,
    Reviewer,
    Implementer,
}

/// Motivo por el que la ejecución necesita ayuda humana.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Help {
    pub reason: String,
    pub detail: String,
    pub resume_phase: Phase,
    /// La detuvo el límite de tokens, no un fallo.
    #[serde(default)]
    pub token_limit: bool,
}

/// Comentario del usuario sobre la propuesta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feedback {
    pub comment: String,
    #[serde(default)]
    pub after_code: bool,
}

/// Evento del registro de una ejecución.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub at: String,
    pub kind: EventKind,
    pub message: String,
}

/// Gravedad de un evento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    Info,
    Warning,
    Error,
}

/// Error del motor.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("la operación se canceló")]
    Cancelled,
    #[error("la ejecución está ocupada por otro proceso")]
    Busy,
    #[error("la aprobación no corresponde al contenido actual")]
    StaleApproval,
    #[error("la operación no es válida en la fase actual")]
    WrongPhase,
    #[error("no se encontró: {0}")]
    NotFound(String),
    #[error("error de la copia privada: {0}")]
    Workspace(#[from] WorkspaceError),
    #[error("error del agente: {0}")]
    Agent(#[from] AgentError),
    #[error("error de OpenSpec: {0}")]
    OpenSpec(String),
    #[error("error de archivos: {0}")]
    Io(#[from] io::Error),
    #[error("error de JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("el proyecto no tiene especificaciones")]
    NoSpecs,
    /// No se pudo comprobar ninguna capacidad; el texto se muestra tal cual.
    #[error("{0}")]
    DriftFailed(String),
}

/// Comprueba que un identificador tiene la forma `AAAAMMDD-HHMMSS-xxxx`.
pub fn is_valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 20 {
        return false;
    }
    let shape = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    shape(0..8)
        && bytes[8] == b'-'
        && shape(9..15)
        && bytes[15] == b'-'
        && bytes[16..20]
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Genera un identificador nuevo con la hora UTC y cuatro caracteres aleatorios.
pub fn new_id() -> Result<String, CoreError> {
    let now = time::OffsetDateTime::now_utc();
    let mut random = [0u8; 2];
    getrandom::fill(&mut random)
        .map_err(|err| io::Error::other(format!("no se pudo obtener aleatoriedad: {err}")))?;
    let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{}",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
        suffix
    ))
}

/// Fecha y hora actuales en formato RFC 3339 (UTC).
pub fn now_rfc3339() -> Result<String, CoreError> {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|err| io::Error::other(format!("no se pudo formatear la fecha: {err}")).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_run() -> Run {
        Run {
            id: "20261224-101112-a1b2".to_owned(),
            created_at: "2026-12-24T10:11:12Z".to_owned(),
            request: "Añade envío gratis".to_owned(),
            project: ProjectConfig {
                repo: PathBuf::from("/tmp/proyecto"),
                base_branch: "main".to_owned(),
                setup: vec!["npm ci".to_owned()],
                checks: vec![Check {
                    name: "tests".to_owned(),
                    command: "node --test".to_owned(),
                    fix: None,
                }],
                check_timeout_secs: 900,
                documents: Vec::new(),
                document_exclusions: Vec::new(),
                token_limit: None,
            },
            models: Models::default(),
            kind: RunKind::Bug,
            phase: Phase::Implementing {
                task: 1,
                attempt: 2,
            },
            base_commit: Some("abc123".to_owned()),
            head: Some("def456".to_owned()),
            archived: true,
            baseline: vec![CheckResult {
                name: "tests".to_owned(),
                passed: true,
                failed_before: false,
                timed_out: false,
                output_tail: "ok".to_owned(),
                duration_ms: 120,
            }],
            baseline_pending: false,
            change: Some(Change {
                id: "envio-gratis".to_owned(),
                title: "Envío gratis".to_owned(),
                skip_specs: false,
                open_questions: vec!["¿Umbral?".to_owned()],
                unverified: Vec::new(),
                diagnosis: Some(Diagnosis {
                    expected: "Envío gratis".to_owned(),
                    observed: "Cobra envío".to_owned(),
                    cause: "Falta la regla".to_owned(),
                }),
                overview: Some(Overview {
                    why: "El envío debe ser gratis desde el umbral.".to_owned(),
                    what: "Se aplica envío gratis a los pedidos grandes y el resto sigue igual."
                        .to_owned(),
                }),
                no_reproduction_reason: None,
                tasks: vec![Task {
                    title: "Implementar".to_owned(),
                    instructions: "Hazlo.".to_owned(),
                    files: vec!["src/carrito.js".to_owned()],
                    agent: None,
                    commit: Some("aaa111".to_owned()),
                    last_failure: Some("falló".to_owned()),
                    reproduces: vec!["tests".to_owned()],
                    may_edit_reproduction: true,
                }],
                sources: Vec::new(),
                conflicts: Vec::new(),
            }),
            spec_reviews: vec![Review {
                kind: ReviewKind::Comprehension,
                agent: None,
                round: 1,
                commit: None,
                summary: "Se entiende".to_owned(),
                findings: vec![Finding {
                    blocking: true,
                    quote: "total negativo".to_owned(),
                    problem: "Falla".to_owned(),
                    suggestion: "Corrígelo".to_owned(),
                    since: None,
                    dismissed: false,
                }],
                resolved: Vec::new(),
            }],
            diff_reviews: vec![Review {
                kind: ReviewKind::Diff,
                agent: None,
                round: 2,
                commit: None,
                summary: "Bien".to_owned(),
                findings: vec![],
                resolved: Vec::new(),
            }],
            spec_feedback: Some(Feedback {
                comment: "Más simple".to_owned(),
                after_code: true,
            }),
            redrafted: true,
            spec_unreviewed: false,
            diff_fixed: false,
            retry_edits: false,
            reproduction: Some(Reproduction {
                checks: vec![CheckResult {
                    name: "tests".to_owned(),
                    passed: false,
                    failed_before: false,
                    timed_out: false,
                    output_tail: "falla".to_owned(),
                    duration_ms: 80,
                }],
                commit: "bbb222".to_owned(),
                test_files: vec!["tests/carrito.test.js".to_owned()],
                files: vec![
                    "tests/carrito.test.js".to_owned(),
                    "openspec/changes/envio-gratis/tasks.md".to_owned(),
                ],
            }),
            result: Some(ResultSummary {
                files: vec![ChangedFile {
                    path: "src/carrito.js".to_owned(),
                    status: harness_workspace::ChangeStatus::Modified,
                    old_path: None,
                    only_additions: false,
                    binary: false,
                }],
                modified_tests: vec!["test/carrito.test.js".to_owned()],
                extended_tests: vec!["test/nuevo.test.js".to_owned()],
                reproduction_changed: true,
                checks: vec![CheckResult {
                    name: "tests".to_owned(),
                    passed: true,
                    failed_before: false,
                    timed_out: false,
                    output_tail: "ok".to_owned(),
                    duration_ms: 100,
                }],
            }),
            knowledge: None,
            skills: Vec::new(),
            agents: Vec::new(),
            calls: vec![CallRecord {
                role: Role::Implementer,
                agent: None,
                choice: ModelChoice {
                    cli: ExecCli::OpenCode,
                    model: "opencode-go/deepseek-v4.1-flash".to_owned(),
                    effort: None,
                },
                usage: Usage {
                    cost_usd: Some(0.01),
                    input_tokens: Some(100),
                    output_tokens: Some(20),
                    model: None,
                },
                duration_ms: 1234,
                ok: true,
            }],
            help: Some(Help {
                reason: "Falló".to_owned(),
                detail: "Salida".to_owned(),
                resume_phase: Phase::Implementing {
                    task: 1,
                    attempt: 2,
                },
                token_limit: false,
            }),
            attempts: vec![AttemptRecord {
                choice: Models::default().implementer,
                implementer: Models::default().implementer,
                attempt: 1,
                escalated: false,
                passed: true,
            }],
            attempts_complete: true,
            tokens_accepted: 120,
            depth: Depth::Full,
            scoping: Some(Scoping {
                revision: 2,
                proposal: ScopeProposal {
                    goal: "Cobrar bien".to_owned(),
                    included: vec!["Envío".to_owned()],
                    excluded: Vec::new(),
                    alternatives: vec![Alternative {
                        name: "Regla".to_owned(),
                        description: "Una regla".to_owned(),
                        tradeoffs: "Simple".to_owned(),
                    }],
                    recommended: 0,
                    questions: vec![ScopeQuestion {
                        question: "¿Umbral?".to_owned(),
                        assumption: "50".to_owned(),
                    }],
                },
                decision: Some(ScopeDecision {
                    alternative: 0,
                    answers: vec![String::new()],
                    comment: String::new(),
                }),
                feedback: None,
                amendments: vec!["Sin cupones".to_owned()],
            }),
            pushed: None,
            pull_request: None,
            corrects: None,
        }
    }

    #[test]
    fn run_completo_se_serializa_con_literal_json() {
        let value = serde_json::to_string(&sample_run()).unwrap();
        let expected = concat!(
            r#"{"id":"20261224-101112-a1b2","createdAt":"2026-12-24T10:11:12Z","#,
            r#""request":"Añade envío gratis","#,
            r#""project":{"repo":"/tmp/proyecto","baseBranch":"main","#,
            r#""setup":["npm ci"],"checks":[{"name":"tests","command":"node --test"}],"#,
            r#""checkTimeoutSecs":900,"documents":[],"documentExclusions":[],"tokenLimit":null},"#,
            r#""models":{"drafter":{"cli":"claude","model":"claude-opus-5-6"},"#,
            r#""reviewer":{"cli":"claude","model":"claude-opus-5-6"},"#,
            r#""implementer":{"cli":"opencode","model":"opencode-go/deepseek-v4.1-flash"},"#,
            r#""escalation":null},"#,
            r#""kind":"bug","#,
            r#""phase":{"name":"implementing","task":1,"attempt":2},"#,
            r#""baseCommit":"abc123","head":"def456","archived":true,"#,
            r#""baseline":[{"name":"tests","passed":true,"failedBefore":false,"#,
            r#""timedOut":false,"outputTail":"ok","durationMs":120}],"#,
            r#""change":{"id":"envio-gratis","title":"Envío gratis","skipSpecs":false,"#,
            r#""openQuestions":["¿Umbral?"],"unverified":[],"#,
            r#""diagnosis":{"expected":"Envío gratis","#,
            r#""observed":"Cobra envío","cause":"Falta la regla"},"#,
            r#""overview":{"why":"El envío debe ser gratis desde el umbral.","#,
            r#""what":"Se aplica envío gratis a los pedidos grandes y el resto sigue igual."},"#,
            r#""noReproductionReason":null,"#,
            r#""tasks":[{"title":"Implementar","#,
            r#""instructions":"Hazlo.","files":["src/carrito.js"],"commit":"aaa111","#,
            r#""lastFailure":"falló","reproduces":["tests"],"#,
            r#""mayEditReproduction":true}],"sources":[],"conflicts":[]},"#,
            r#""specReviews":[{"kind":"comprehension","round":1,"summary":"Se entiende","#,
            r#""findings":[{"blocking":true,"quote":"total negativo","problem":"Falla","#,
            r#""suggestion":"Corrígelo"}]}],"#,
            r#""diffReviews":[{"kind":"diff","round":2,"summary":"Bien","findings":[]}],"#,
            r#""specFeedback":{"comment":"Más simple","afterCode":true},"#,
            r#""redrafted":true,"diffFixed":false,"#,
            r#""reproduction":{"checks":[{"name":"tests","passed":false,"#,
            r#""failedBefore":false,"timedOut":false,"outputTail":"falla","#,
            r#""durationMs":80}],"commit":"bbb222","#,
            r#""testFiles":["tests/carrito.test.js"],"#,
            r#""files":["tests/carrito.test.js","#,
            r#""openspec/changes/envio-gratis/tasks.md"]},"#,
            r#""result":{"files":[{"path":"src/carrito.js","status":"modified","#,
            r#""oldPath":null,"onlyAdditions":false,"binary":false}],"#,
            r#""modifiedTests":["test/carrito.test.js"],"#,
            r#""extendedTests":["test/nuevo.test.js"],"#,
            r#""reproductionChanged":true,"#,
            r#""checks":[{"name":"tests","passed":true,"failedBefore":false,"#,
            r#""timedOut":false,"outputTail":"ok","durationMs":100}]},"#,
            r#""knowledge":null,"skills":[],"agents":[],"#,
            r#""calls":[{"role":"implementer","choice":{"cli":"opencode","#,
            r#""model":"opencode-go/deepseek-v4.1-flash"},"#,
            r#""usage":{"costUsd":0.01,"inputTokens":100,"outputTokens":20,"model":null},"#,
            r#""durationMs":1234,"ok":true}],"#,
            r#""help":{"reason":"Falló","detail":"Salida","#,
            r#""resumePhase":{"name":"implementing","task":1,"attempt":2},"tokenLimit":false},"#,
            r#""attempts":[{"choice":{"cli":"opencode","model":"opencode-go/deepseek-v4.1-flash"},"#,
            r#""implementer":{"cli":"opencode","model":"opencode-go/deepseek-v4.1-flash"},"#,
            r#""attempt":1,"escalated":false,"passed":true}],"#,
            r#""attemptsComplete":true,"tokensAccepted":120,"depth":"full","#,
            r#""scoping":{"revision":2,"proposal":{"goal":"Cobrar bien","included":["Envío"],"#,
            r#""excluded":[],"alternatives":[{"name":"Regla","description":"Una regla","#,
            r#""tradeoffs":"Simple"}],"recommended":0,"#,
            r#""questions":[{"question":"¿Umbral?","assumption":"50"}]},"#,
            r#""decision":{"alternative":0,"answers":[""],"comment":""},"#,
            r#""feedback":null,"amendments":["Sin cupones"]},"pushed":null}"#
        );
        assert_eq!(value, expected);

        let parsed: Run = serde_json::from_str(&value).unwrap();
        assert_eq!(parsed, sample_run());
    }

    #[test]
    fn baseline_pending_se_omite_si_es_falso_y_se_lee_si_falta() {
        let mut run = sample_run();
        assert!(!run.baseline_pending);
        let value = serde_json::to_value(&run).unwrap();
        assert!(value.get("baselinePending").is_none());

        run.baseline_pending = true;
        let value = serde_json::to_value(&run).unwrap();
        assert_eq!(value["baselinePending"], json!(true));
        let parsed: Run = serde_json::from_value(value).unwrap();
        assert!(parsed.baseline_pending);
    }

    #[test]
    fn check_fix_y_retry_edits_se_omiten_si_faltan_y_se_leen() {
        let mut run = sample_run();
        let value = serde_json::to_value(&run).unwrap();
        assert!(value["project"]["checks"][0].get("fix").is_none());
        assert!(value.get("retryEdits").is_none());

        run.project.checks[0].fix = Some("cargo fmt --all".to_owned());
        run.retry_edits = true;
        let value = serde_json::to_value(&run).unwrap();
        assert_eq!(
            value["project"]["checks"][0]["fix"],
            json!("cargo fmt --all")
        );
        assert_eq!(value["retryEdits"], json!(true));
        let parsed: Run = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, run);
    }

    #[test]
    fn spec_unreviewed_se_omite_si_es_falso_y_se_lee_si_falta() {
        let mut run = sample_run();
        assert!(!run.spec_unreviewed);
        let value = serde_json::to_value(&run).unwrap();
        assert!(value.get("specUnreviewed").is_none());

        run.spec_unreviewed = true;
        let value = serde_json::to_value(&run).unwrap();
        assert_eq!(value["specUnreviewed"], json!(true));
        let parsed: Run = serde_json::from_value(value).unwrap();
        assert!(parsed.spec_unreviewed);
    }

    #[test]
    fn cada_fase_se_serializa_con_su_etiqueta() {
        let cases = [
            (Phase::Preparing, r#"{"name":"preparing"}"#),
            (Phase::Drafting, r#"{"name":"drafting"}"#),
            (Phase::ReviewingSpec, r#"{"name":"reviewingSpec"}"#),
            (Phase::AwaitingSpec, r#"{"name":"awaitingSpec"}"#),
            (
                Phase::Implementing {
                    task: 0,
                    attempt: 1,
                },
                r#"{"name":"implementing","task":0,"attempt":1}"#,
            ),
            (Phase::ReviewingDiff, r#"{"name":"reviewingDiff"}"#),
            (Phase::AwaitingResult, r#"{"name":"awaitingResult"}"#),
            (Phase::Delivering, r#"{"name":"delivering"}"#),
            (Phase::Delivered, r#"{"name":"delivered"}"#),
            (Phase::Discarded, r#"{"name":"discarded"}"#),
            (Phase::NeedsHelp, r#"{"name":"needsHelp"}"#),
        ];
        for (phase, expected) in cases {
            assert_eq!(serde_json::to_string(&phase).unwrap(), expected);
            let parsed: Phase = serde_json::from_str(expected).unwrap();
            assert_eq!(parsed, phase);
        }
    }

    #[test]
    fn run_kind_usa_minusculas_y_por_omision_es_change() {
        assert_eq!(
            serde_json::to_value(RunKind::Change).unwrap(),
            json!("change")
        );
        assert_eq!(serde_json::to_value(RunKind::Bug).unwrap(), json!("bug"));
        assert_eq!(
            serde_json::to_value(RunKind::Project).unwrap(),
            json!("project")
        );
        assert_eq!(RunKind::default(), RunKind::Change);
    }

    #[test]
    fn resultado_antiguo_sin_reproduction_changed_se_lee() {
        let result: ResultSummary = serde_json::from_value(json!({
            "files": [],
            "checks": []
        }))
        .unwrap();
        assert!(!result.reproduction_changed);
        let check: CheckResult = serde_json::from_value(json!({
            "name": "tests",
            "passed": true,
            "failedBefore": false,
            "outputTail": "ok",
            "durationMs": 1
        }))
        .unwrap();
        assert!(!check.timed_out);
    }

    #[test]
    fn enums_de_role_y_revision_usan_minusculas() {
        assert_eq!(
            serde_json::to_value(Role::Drafter).unwrap(),
            json!("drafter")
        );
        assert_eq!(
            serde_json::to_value(Role::Reviewer).unwrap(),
            json!("reviewer")
        );
        assert_eq!(
            serde_json::to_value(Role::Implementer).unwrap(),
            json!("implementer")
        );
        assert_eq!(
            serde_json::to_value(ReviewKind::Comprehension).unwrap(),
            json!("comprehension")
        );
        assert_eq!(
            serde_json::to_value(ReviewKind::Design).unwrap(),
            json!("design")
        );
        assert_eq!(
            serde_json::to_value(ReviewKind::Diff).unwrap(),
            json!("diff")
        );
        assert_eq!(
            serde_json::to_value(ReviewKind::Custom).unwrap(),
            json!("custom")
        );
        assert_eq!(
            serde_json::to_value(AgentKind::Implementer).unwrap(),
            json!("implementer")
        );
        assert_eq!(
            serde_json::to_value(AgentKind::Reviewer).unwrap(),
            json!("reviewer")
        );
        assert_eq!(
            serde_json::to_value(ReviewStage::Spec).unwrap(),
            json!("spec")
        );
        assert_eq!(
            serde_json::to_value(ReviewStage::Diff).unwrap(),
            json!("diff")
        );
        assert_eq!(
            serde_json::to_value(EventKind::Info).unwrap(),
            json!("info")
        );
        assert_eq!(
            serde_json::to_value(EventKind::Warning).unwrap(),
            json!("warning")
        );
        assert_eq!(
            serde_json::to_value(EventKind::Error).unwrap(),
            json!("error")
        );
    }

    #[test]
    fn json_minimo_sin_campos_opcionales_usa_por_omision() {
        let minimal = json!({
            "id": "20261224-101112-a1b2",
            "createdAt": "2026-12-24T10:11:12Z",
            "request": "Petición",
            "project": {
                "repo": "/tmp/proyecto",
                "baseBranch": "main"
            },
            "models": {
                "drafter": {"cli": "claude", "model": "claude-opus-5-6"},
                "reviewer": {"cli": "claude", "model": "claude-opus-5-6"},
                "implementer": {"cli": "opencode", "model": "opencode-go/deepseek-v4.1-flash"}
            },
            "phase": {"name": "awaitingSpec"}
        });
        let run: Run = serde_json::from_value(minimal).unwrap();
        assert_eq!(run.project.setup, Vec::<String>::new());
        assert_eq!(run.project.checks, Vec::<Check>::new());
        assert_eq!(run.project.check_timeout_secs, 1800);
        assert!(run.project.documents.is_empty());
        assert!(run.project.document_exclusions.is_empty());
        assert_eq!(run.base_commit, None);
        assert_eq!(run.head, None);
        assert!(!run.archived);
        assert!(run.baseline.is_empty());
        assert!(!run.baseline_pending);
        assert!(!run.retry_edits);
        assert_eq!(run.change, None);
        assert!(run.spec_reviews.is_empty());
        assert!(run.diff_reviews.is_empty());
        assert_eq!(run.spec_feedback, None);
        assert!(!run.redrafted);
        assert!(!run.spec_unreviewed);
        assert!(!run.diff_fixed);
        assert_eq!(run.result, None);
        assert_eq!(run.knowledge, None);
        assert!(run.skills.is_empty());
        assert!(run.agents.is_empty());
        assert!(run.calls.is_empty());
        assert_eq!(run.depth, Depth::Quick);
        assert_eq!(run.scoping, None);
        assert_eq!(run.help, None);
        assert!(run.attempts.is_empty());
        assert!(!run.attempts_complete);
        assert_eq!(run.tokens_accepted, 0);
        assert_eq!(run.pushed, None);
        assert_eq!(run.models.escalation, None);
        assert_eq!(run.project.token_limit, None);
        assert_eq!(run.kind, RunKind::Change);
        assert_eq!(run.reproduction, None);
        assert_eq!(run.phase, Phase::AwaitingSpec);

        let change: Change = serde_json::from_value(json!({
            "id": "cambio",
            "title": "Título"
        }))
        .unwrap();
        assert!(!change.skip_specs);
        assert!(change.open_questions.is_empty());
        assert!(change.unverified.is_empty());
        assert_eq!(change.diagnosis, None);
        assert_eq!(change.overview, None);
        assert_eq!(change.no_reproduction_reason, None);
        assert!(change.tasks.is_empty());
        assert!(change.sources.is_empty());
        assert!(change.conflicts.is_empty());

        let task: Task = serde_json::from_value(json!({
            "title": "T",
            "instructions": "I"
        }))
        .unwrap();
        assert!(task.files.is_empty());
        assert_eq!(task.agent, None);
        assert_eq!(task.commit, None);
        assert_eq!(task.last_failure, None);
        assert!(task.reproduces.is_empty());
        assert!(!task.may_edit_reproduction);

        let review: Review = serde_json::from_value(json!({
            "kind": "design",
            "round": 1,
            "summary": "S"
        }))
        .unwrap();
        assert_eq!(review.agent, None);
        assert!(review.findings.is_empty());
        assert_eq!(review.commit, None);
        assert!(review.resolved.is_empty());

        let old_review: Review = serde_json::from_value(json!({
            "kind": "design",
            "round": 1,
            "summary": "S",
            "findings": [{
                "blocking": true,
                "quote": "total negativo",
                "problem": "Falla",
                "suggestion": "Limita"
            }]
        }))
        .unwrap();
        assert_eq!(old_review.findings[0].since, None);
        assert_eq!(old_review.commit, None);
        assert!(old_review.resolved.is_empty());

        let feedback: Feedback = serde_json::from_value(json!({
            "comment": "C"
        }))
        .unwrap();
        assert!(!feedback.after_code);
    }

    #[test]
    fn knowledge_y_fuentes_se_serializan_con_la_forma_de_la_interfaz() {
        let knowledge = Knowledge {
            feedback: Some("comentario".to_owned()),
            files: 2,
            unreadable: vec![Unreadable {
                path: "docs/escaneado.pdf".to_owned(),
                reason: harness_knowledge::UnreadableReason::Scanned,
            }],
            queries: vec!["ajustes".to_owned()],
            fragments: vec![KnowledgeFragment {
                id: "D1".to_owned(),
                fragment: Fragment {
                    path: "docs/ipc.md".to_owned(),
                    section: Some("Ajustes".to_owned()),
                    page: Some(3),
                    text: "Texto".to_owned(),
                },
            }],
        };
        let value = serde_json::to_value(&knowledge).unwrap();
        assert_eq!(
            value,
            json!({
                "feedback": "comentario",
                "files": 2,
                "unreadable": [{"path": "docs/escaneado.pdf", "reason": "scanned"}],
                "queries": ["ajustes"],
                "fragments": [{
                    "id": "D1",
                    "path": "docs/ipc.md",
                    "section": "Ajustes",
                    "page": 3,
                    "text": "Texto"
                }]
            })
        );
        let parsed: Knowledge = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, knowledge);

        let source = SourceUse {
            id: "D1".to_owned(),
            purpose: "Para qué".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(&source).unwrap(),
            json!({"id": "D1", "use": "Para qué"})
        );
    }

    #[test]
    fn run_antiguo_sin_campos_de_changed_file_se_lee() {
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
            "phase": {"name": "delivered"},
            "result": {
                "files": [{"path": "src/app.js", "status": "modified"}],
                "modifiedTests": ["tests/app.test.js"],
                "checks": []
            }
        }"#;
        let run: Run = serde_json::from_str(literal).unwrap();
        let result = run.result.unwrap();
        assert_eq!(result.files.len(), 1);
        assert_eq!(result.files[0].path, "src/app.js");
        assert_eq!(
            result.files[0].status,
            harness_workspace::ChangeStatus::Modified
        );
        assert_eq!(result.files[0].old_path, None);
        assert!(!result.files[0].only_additions);
        assert!(!result.files[0].binary);
        assert!(result.extended_tests.is_empty());
    }

    #[test]
    fn ejecucion_antigua_sin_skills_se_lee() {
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
            "phase": {"name": "delivered"}
        }"#;
        let run: Run = serde_json::from_str(literal).unwrap();
        assert!(run.skills.is_empty());
        let value = serde_json::to_value(&run).unwrap();
        assert_eq!(value["skills"], serde_json::json!([]));
    }

    #[test]
    fn ejecucion_antigua_sin_agentes_se_lee() {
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
            "phase": {"name": "awaitingSpec"},
            "change": {
                "id": "cambio",
                "title": "Cambio",
                "tasks": [{"title": "Uno", "instructions": "Hazlo.", "files": ["src/app.js"]}]
            },
            "specReviews": [{"kind": "design", "round": 1, "summary": "Bien"}],
            "calls": [{
                "role": "implementer",
                "choice": {"cli": "opencode", "model": "opencode-go/deepseek-v4.1-flash"},
                "usage": {"costUsd": null, "inputTokens": null, "outputTokens": null, "model": null},
                "durationMs": 1,
                "ok": true
            }]
        }"#;
        let run: Run = serde_json::from_str(literal).unwrap();
        assert!(run.agents.is_empty());
        let task = &run.change.as_ref().unwrap().tasks[0];
        assert_eq!(task.agent, None);
        assert_eq!(run.spec_reviews[0].agent, None);
        assert_eq!(run.calls[0].agent, None);

        let value = serde_json::to_value(&run).unwrap();
        assert_eq!(value["agents"], serde_json::json!([]));
        assert!(value["change"]["tasks"][0].get("agent").is_none());
        assert!(value["specReviews"][0].get("agent").is_none());
        assert!(value["calls"][0].get("agent").is_none());
    }

    #[test]
    fn ejecucion_antigua_sin_pushed_se_lee_y_pushed_se_serializa() {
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
            "phase": {"name": "delivered"}
        }"#;
        let mut run: Run = serde_json::from_str(literal).unwrap();
        assert_eq!(run.pushed, None);

        run.pushed = Some(Pushed {
            remote: "origin".to_owned(),
            commit: "abc123".to_owned(),
            at: "2026-12-24T10:12:00Z".to_owned(),
            links: Some(WebLinks {
                branch: "https://github.com/O/R/tree/harness/1".to_owned(),
                pull_request: "https://github.com/O/R/compare/main...harness/1?expand=1".to_owned(),
            }),
        });
        let value = serde_json::to_value(&run).unwrap();
        assert_eq!(
            value["pushed"],
            json!({
                "remote": "origin",
                "commit": "abc123",
                "at": "2026-12-24T10:12:00Z",
                "links": {
                    "branch": "https://github.com/O/R/tree/harness/1",
                    "pullRequest": "https://github.com/O/R/compare/main...harness/1?expand=1"
                }
            })
        );
        let parsed: Run = serde_json::from_value(value).unwrap();
        assert_eq!(parsed.pushed, run.pushed);

        run.pushed = Some(Pushed {
            remote: "origin".to_owned(),
            commit: "abc123".to_owned(),
            at: "2026-12-24T10:12:00Z".to_owned(),
            links: None,
        });
        let value = serde_json::to_value(&run).unwrap();
        assert_eq!(value["pushed"]["links"], serde_json::Value::Null);
    }

    #[test]
    fn ejecucion_antigua_sin_pull_request_se_lee_y_pull_info_se_aplana() {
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
            "phase": {"name": "delivered"}
        }"#;
        let mut run: Run = serde_json::from_str(literal).unwrap();
        assert_eq!(run.pull_request, None);
        let value = serde_json::to_value(&run).unwrap();
        assert!(value.get("pullRequest").is_none());

        let info = PullInfo {
            pull: PullRequest {
                number: 7,
                url: "https://github.com/O/R/pull/7".to_owned(),
                state: harness_workspace::PullState::Open,
                draft: true,
                review: Some(harness_workspace::PullReview::ChangesRequested),
                checks: harness_workspace::PullChecks {
                    passed: 2,
                    pending: 1,
                    failed: vec!["clippy".to_owned()],
                },
            },
            repo: "O/R".to_owned(),
            checked_at: "2026-12-24T10:12:00Z".to_owned(),
        };
        let info_value = serde_json::to_value(&info).unwrap();
        assert_eq!(
            info_value,
            json!({
                "number": 7,
                "url": "https://github.com/O/R/pull/7",
                "state": "open",
                "draft": true,
                "review": "changesRequested",
                "checks": {"passed": 2, "pending": 1, "failed": ["clippy"]},
                "repo": "O/R",
                "checkedAt": "2026-12-24T10:12:00Z"
            })
        );
        let parsed: PullInfo = serde_json::from_value(info_value).unwrap();
        assert_eq!(parsed, info);

        run.pull_request = Some(info.clone());
        let value = serde_json::to_value(&run).unwrap();
        assert_eq!(value["pullRequest"], serde_json::to_value(&info).unwrap());
        let parsed: Run = serde_json::from_value(value).unwrap();
        assert_eq!(parsed.pull_request, Some(info));
    }

    #[test]
    fn ejecucion_antigua_sin_corrects_se_lee_y_correction_se_serializa() {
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
            "phase": {"name": "delivered"}
        }"#;
        let mut run: Run = serde_json::from_str(literal).unwrap();
        assert_eq!(run.corrects, None);
        assert_eq!(run.pull_branch(), "harness/20261224-101112-a1b2");
        let value = serde_json::to_value(&run).unwrap();
        assert!(value.get("corrects").is_none());

        let correction = Correction {
            run_id: "20261224-101112-a1b2".to_owned(),
            remote: "origin".to_owned(),
            repo: "O/R".to_owned(),
            number: 12,
            url: "https://github.com/O/R/pull/12".to_owned(),
            branch: "feat/otra".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(&correction).unwrap(),
            json!({
                "runId": "20261224-101112-a1b2",
                "remote": "origin",
                "repo": "O/R",
                "number": 12,
                "url": "https://github.com/O/R/pull/12",
                "branch": "feat/otra"
            })
        );
        run.corrects = Some(correction.clone());
        assert_eq!(run.pull_branch(), "feat/otra");
        let value = serde_json::to_value(&run).unwrap();
        assert_eq!(
            value["corrects"],
            serde_json::to_value(&correction).unwrap()
        );
        let parsed: Run = serde_json::from_value(value).unwrap();
        assert_eq!(parsed.corrects, Some(correction));
    }

    #[test]
    fn ejecucion_guardada_con_cambio_sin_overview_se_lee() {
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
            "phase": {"name": "awaitingSpec"},
            "change": {
                "id": "cambio",
                "title": "Cambio",
                "skipSpecs": true,
                "openQuestions": [],
                "tasks": []
            }
        }"#;
        let run: Run = serde_json::from_str(literal).unwrap();
        let change = run.change.unwrap();
        assert_eq!(change.id, "cambio");
        assert_eq!(change.overview, None);
        let value = serde_json::to_value(change).unwrap();
        assert_eq!(value["overview"], serde_json::Value::Null);
    }

    #[test]
    fn cambio_con_unverified_se_serializa_y_el_antiguo_se_lee() {
        let change: Change = serde_json::from_value(json!({
            "id": "cambio",
            "title": "Título",
            "unverified": ["Modelo inventado: comprobar en la CLI"]
        }))
        .unwrap();
        assert_eq!(
            change.unverified,
            vec!["Modelo inventado: comprobar en la CLI"]
        );
        assert_eq!(
            serde_json::to_value(&change).unwrap()["unverified"],
            json!(["Modelo inventado: comprobar en la CLI"])
        );

        let old: Change = serde_json::from_value(json!({
            "id": "cambio",
            "title": "Título"
        }))
        .unwrap();
        assert!(old.unverified.is_empty());
    }

    #[test]
    fn review_guarda_commit_resueltos_y_since_de_forma_opcional() {
        let review = Review {
            kind: ReviewKind::Design,
            agent: None,
            round: 2,
            commit: Some("abc123".to_owned()),
            summary: "Sigue un bloqueante.".to_owned(),
            findings: vec![Finding {
                blocking: true,
                quote: "total negativo".to_owned(),
                problem: "Falla".to_owned(),
                suggestion: "Limita".to_owned(),
                since: Some(1),
                dismissed: false,
            }],
            resolved: vec![ResolvedFinding {
                problem: "Otro fallo".to_owned(),
                blocking: false,
                since: 1,
                note: "Ya está corregido.".to_owned(),
            }],
        };
        let value = serde_json::to_value(&review).unwrap();
        assert_eq!(
            value,
            json!({
                "kind": "design",
                "round": 2,
                "commit": "abc123",
                "summary": "Sigue un bloqueante.",
                "findings": [{
                    "blocking": true,
                    "quote": "total negativo",
                    "problem": "Falla",
                    "suggestion": "Limita",
                    "since": 1
                }],
                "resolved": [{
                    "problem": "Otro fallo",
                    "blocking": false,
                    "since": 1,
                    "note": "Ya está corregido."
                }]
            })
        );
        let parsed: Review = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, review);

        let plain = Review {
            kind: ReviewKind::Design,
            agent: None,
            round: 1,
            commit: None,
            summary: "Bien.".to_owned(),
            findings: vec![Finding {
                blocking: false,
                quote: "cita".to_owned(),
                problem: "P".to_owned(),
                suggestion: "S".to_owned(),
                since: None,
                dismissed: false,
            }],
            resolved: Vec::new(),
        };
        let value = serde_json::to_value(&plain).unwrap();
        assert!(value.get("commit").is_none());
        assert!(value.get("resolved").is_none());
        assert!(value["findings"][0].get("since").is_none());
        assert!(value["findings"][0].get("dismissed").is_none());
    }

    #[test]
    fn dismissed_se_omite_si_es_falso_y_se_lee_si_falta() {
        let old: Finding = serde_json::from_value(json!({
            "blocking": true,
            "quote": "total negativo",
            "problem": "Falla",
            "suggestion": "Limita"
        }))
        .unwrap();
        assert!(!old.dismissed);

        let dismissed = Finding {
            dismissed: true,
            ..old.clone()
        };
        let value = serde_json::to_value(&dismissed).unwrap();
        assert_eq!(value["dismissed"], json!(true));
        let parsed: Finding = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, dismissed);
        assert_eq!(
            serde_json::to_value(Finding {
                dismissed: false,
                ..old
            })
            .unwrap()
            .get("dismissed"),
            None
        );
    }

    #[test]
    fn finding_ref_rechaza_campos_desconocidos() {
        let reference: FindingRef = serde_json::from_value(json!({
            "quote": "total negativo",
            "problem": "Falla"
        }))
        .unwrap();
        assert_eq!(reference.quote, "total negativo");
        assert_eq!(
            serde_json::to_value(&reference).unwrap(),
            json!({"quote": "total negativo", "problem": "Falla"})
        );
        assert!(serde_json::from_value::<FindingRef>(json!({
            "quote": "total negativo",
            "problem": "Falla",
            "blocking": true
        }))
        .is_err());
    }

    #[test]
    fn modelos_por_omision() {
        let models = Models::default();
        assert_eq!(models.drafter.cli, ExecCli::Claude);
        assert_eq!(models.drafter.model, "claude-opus-5-6");
        assert_eq!(models.reviewer.cli, ExecCli::Claude);
        assert_eq!(models.reviewer.model, "claude-opus-5-6");
        assert_eq!(models.implementer.cli, ExecCli::OpenCode);
        assert_eq!(models.implementer.model, "opencode-go/deepseek-v4.1-flash");
        let project = ProjectConfig::default();
        assert_eq!(project.check_timeout_secs, 1800);
        assert!(project.documents.is_empty());
        assert!(project.document_exclusions.is_empty());
    }

    #[test]
    fn eleccion_sin_esfuerzo_no_serializa_el_campo_y_la_antigua_se_lee() {
        let choice = ModelChoice {
            cli: ExecCli::Claude,
            model: "claude-opus-5-6".to_owned(),
            effort: None,
        };
        let value = serde_json::to_value(&choice).unwrap();
        assert_eq!(value, json!({"cli": "claude", "model": "claude-opus-5-6"}));
        let old: ModelChoice = serde_json::from_value(json!({
            "cli": "claude",
            "model": "claude-opus-5-6"
        }))
        .unwrap();
        assert_eq!(old, choice);

        let with_effort = ModelChoice {
            cli: ExecCli::Claude,
            model: "claude-opus-5-6".to_owned(),
            effort: Some("high".to_owned()),
        };
        assert_eq!(
            serde_json::to_value(&with_effort).unwrap(),
            json!({"cli": "claude", "model": "claude-opus-5-6", "effort": "high"})
        );
        let parsed: ModelChoice = serde_json::from_value(
            json!({"cli": "claude", "model": "claude-opus-5-6", "effort": "high"}),
        )
        .unwrap();
        assert_eq!(parsed, with_effort);
    }

    #[test]
    fn refuerzo_mismo_modelo_y_mismo_esfuerzo_no_es_efectivo() {
        let low = ModelChoice {
            effort: Some("low".to_owned()),
            ..Models::default().implementer
        };
        let high = ModelChoice {
            effort: Some("high".to_owned()),
            ..low.clone()
        };
        let same = Models {
            implementer: low.clone(),
            escalation: Some(low.clone()),
            ..Models::default()
        };
        assert_eq!(same.effective_escalation(&same.implementer), None);
        let other = Models {
            implementer: low,
            escalation: Some(high.clone()),
            ..Models::default()
        };
        assert_eq!(other.effective_escalation(&other.implementer), Some(&high));
    }

    #[test]
    fn ids_validos_e_invalidos() {
        for id in [
            "20261224-101112-a1b2",
            "00000000-000000-0000",
            "20261224-235959-ffff",
        ] {
            assert!(is_valid_id(id), "{id}");
        }
        for id in [
            "",
            "../x",
            "/tmp/20261224-101112-a1b2",
            "20261224-101112-a1b",
            "20261224-101112-a1b2c",
            "20261224-101112-A1B2",
            "20261224-101112-zzzz",
            "2026122-101112-a1b2",
            "20261224_101112-a1b2",
            "20261224-101112-a1b2/../x",
            "20261224-101112-a1b2\n",
        ] {
            assert!(!is_valid_id(id), "{id}");
        }

        let generated = new_id().unwrap();
        assert!(is_valid_id(&generated), "{generated}");
        let generated2 = new_id().unwrap();
        assert!(is_valid_id(&generated2), "{generated2}");
        assert!(now_rfc3339().unwrap().contains('T'));
    }
}
