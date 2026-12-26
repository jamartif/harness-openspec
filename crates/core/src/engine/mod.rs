//! Motor del flujo: ejecución de fases, aprobaciones y reanudación.

mod agents;
mod baseline;
mod calls;
mod deliver;
mod draft;
mod drift;
mod implement;
mod maintenance;
mod prepare;
mod review;
mod review_common;
mod review_diff;
mod scope;
mod skills;
mod tools;
mod view;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use harness_agents::{AgentRunner, SearchDirs};
use harness_runner::kill_leftovers;
use harness_skills::Snapshot;
use harness_workspace::{ChangedFile, Workspace, WorkspaceError};
use tokio_util::sync::CancellationToken;

use crate::findings::same_finding;
use crate::model::{
    new_id, now_rfc3339, AgentOverride, CheckResult, CoreError, Correction, Depth, EventKind,
    Feedback, Finding, FindingRef, Help, Models, Phase, ProjectConfig, ResultSummary, Review,
    ReviewStage, Run, RunAgent, RunKind, RunSkill, ScopeDecision, Task,
};
use crate::store::Store;

/// Límites de tiempo de las llamadas a agentes.
#[derive(Debug, Clone, Copy)]
#[doc(hidden)]
pub struct Limits {
    pub drafter: Duration,
    pub reviewer: Duration,
    pub implementer: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            drafter: Duration::from_secs(30 * 60),
            reviewer: Duration::from_secs(15 * 60),
            implementer: Duration::from_secs(30 * 60),
        }
    }
}

/// Datos para iniciar una ejecución.
#[derive(Debug, Clone, PartialEq)]
pub struct NewRun {
    pub request: String,
    pub project: ProjectConfig,
    pub models: Models,
    pub kind: RunKind,
    pub depth: Depth,
    pub skills: Vec<(RunSkill, Snapshot)>,
    pub agents: Vec<(RunAgent, Snapshot)>,
    pub corrects: Option<Correction>,
}

/// Decisión del usuario sobre el alcance propuesto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeChoice {
    Approve {
        revision: u32,
        decision: ScopeDecision,
    },
    RequestChanges {
        revision: u32,
        comment: String,
    },
}

/// Decisión del usuario en una aprobación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Approve {
        tree: String,
    },
    RequestChanges {
        tree: String,
        comment: String,
        scope: Scope,
        skip_review: bool,
    },
    Review {
        tree: String,
    },
}

/// Alcance de una petición de cambios.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Code,
    Spec,
}

/// Fallo interno de una fase.
#[derive(Debug)]
pub(super) enum PhaseError {
    Cancelled,
    Help { reason: String, detail: String },
    Store(CoreError),
}

impl PhaseError {
    pub(super) fn help(reason: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::Help {
            reason: reason.into(),
            detail: detail.into(),
        }
    }
}

pub(super) type PhaseResult<T> = Result<T, PhaseError>;

/// Motor del flujo ligero.
pub struct Engine {
    store: Store,
    runner: Arc<dyn AgentRunner>,
    dirs: SearchDirs,
    limits: Limits,
}

impl Engine {
    pub fn new(store: Store, runner: Arc<dyn AgentRunner>, dirs: SearchDirs) -> Self {
        Self::with_limits(store, runner, dirs, Limits::default())
    }

    #[doc(hidden)]
    pub fn with_limits(
        store: Store,
        runner: Arc<dyn AgentRunner>,
        dirs: SearchDirs,
        limits: Limits,
    ) -> Self {
        Self {
            store,
            runner,
            dirs,
            limits,
        }
    }

    pub fn start(&self, new: NewRun) -> Result<Run, CoreError> {
        let id = new_id()?;
        let created_at = now_rfc3339()?;
        let mut run_skills = Vec::with_capacity(new.skills.len());
        let mut snapshots = BTreeMap::new();
        for (skill, snapshot) in new.skills {
            snapshots.insert(skill.hash.clone(), snapshot);
            run_skills.push(skill);
        }
        let mut run_agents = Vec::with_capacity(new.agents.len());
        for (agent, snapshot) in new.agents {
            snapshots.insert(agent.hash.clone(), snapshot);
            run_agents.push(agent);
        }
        let run = Run {
            id,
            created_at,
            request: new.request,
            project: new.project,
            models: new.models,
            kind: new.kind,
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
            skills: run_skills,
            agents: run_agents,
            calls: Vec::new(),
            help: None,
            attempts: Vec::new(),
            attempts_complete: true,
            tokens_accepted: 0,
            // Un bug ya tiene diagnóstico y reproducción: siempre es rápida.
            depth: match new.kind {
                RunKind::Bug => Depth::Quick,
                RunKind::Change | RunKind::Project => new.depth,
            },
            scoping: None,
            pushed: None,
            pull_request: None,
            corrects: new.corrects,
        };
        self.store.create_with_skills(&run, &snapshots)?;
        Ok(run)
    }

    pub async fn advance(
        &self,
        id: &str,
        cancel: &CancellationToken,
        on_change: &(dyn Fn(&Run) + Send + Sync),
    ) -> Result<Run, CoreError> {
        let _lock = self.store.lock(id)?;
        let mut run = self.store.load(id)?;
        let procs = self.store.procs_dir(id)?;
        kill_leftovers(&procs)?;
        let mut keep_edits = false;

        loop {
            let phase = run.phase.clone();
            if !matches!(
                phase,
                Phase::Preparing
                    | Phase::Scoping
                    | Phase::Drafting
                    | Phase::ReviewingSpec
                    | Phase::Implementing { .. }
                    | Phase::ReviewingDiff
                    | Phase::Delivering
            ) {
                return Ok(run);
            }

            if let Some(help) = token_limit_help(&run, &phase) {
                let reason = help.reason.clone();
                run.phase = Phase::NeedsHelp;
                run.help = Some(help);
                agents::assign_task_agents(&mut run);
                self.store.save(&run)?;
                self.store.append_event(id, EventKind::Warning, &reason)?;
                on_change(&run);
                return Ok(run);
            }

            let label = phase_label(&phase);
            self.store
                .append_event(id, EventKind::Info, &format!("Fase {label}: inicio"))?;
            let result = self
                .execute_phase(&mut run, &phase, cancel, &procs, &mut keep_edits)
                .await;
            self.store
                .append_event(id, EventKind::Info, &format!("Fase {label}: fin"))?;

            match result {
                Ok(()) => {
                    agents::assign_task_agents(&mut run);
                    self.store.save(&run)?;
                    if run.phase == Phase::Delivered {
                        self.remove_copies(&run.id)?;
                    }
                    on_change(&run);
                }
                Err(PhaseError::Cancelled) => {
                    agents::assign_task_agents(&mut run);
                    self.store.save(&run)?;
                    on_change(&run);
                    return Err(CoreError::Cancelled);
                }
                Err(PhaseError::Help { reason, detail }) => {
                    run.phase = Phase::NeedsHelp;
                    run.help = Some(Help {
                        reason,
                        detail,
                        resume_phase: phase,
                        token_limit: false,
                    });
                    agents::assign_task_agents(&mut run);
                    self.store.save(&run)?;
                    on_change(&run);
                    return Ok(run);
                }
                Err(PhaseError::Store(err)) => return Err(err),
            }
        }
    }

    async fn execute_phase(
        &self,
        run: &mut Run,
        phase: &Phase,
        cancel: &CancellationToken,
        procs: &Path,
        keep_edits: &mut bool,
    ) -> PhaseResult<()> {
        let snapshots = skills::load(&self.store, run)?;
        match phase {
            Phase::Preparing => prepare::prepare(self, run, cancel, procs).await,
            Phase::Scoping => scope::scoping(self, run, cancel, procs).await,
            Phase::Drafting => draft::drafting(self, run, cancel, procs, &snapshots).await,
            Phase::ReviewingSpec => {
                review::reviewing_spec(self, run, cancel, procs, &snapshots).await
            }
            Phase::Implementing { .. } => {
                implement::implementing(self, run, phase, cancel, procs, keep_edits, &snapshots)
                    .await
            }
            Phase::ReviewingDiff => {
                review_diff::reviewing_diff(self, run, cancel, procs, &snapshots).await
            }
            Phase::Delivering => deliver::delivering(self, run, cancel, procs).await,
            _ => Ok(()),
        }
    }

    pub async fn approval_tree(&self, id: &str) -> Result<String, CoreError> {
        let _run = self.store.load(id)?;
        let workspace_dir = self.store.workspace_dir(id)?;
        let ws = Workspace::open(workspace_dir);
        Ok(ws.head_tree().await?)
    }

    pub async fn decide(&self, id: &str, decision: Decision) -> Result<Run, CoreError> {
        let _lock = self.store.lock(id)?;
        let mut run = self.store.load(id)?;
        let awaiting_spec = run.phase == Phase::AwaitingSpec;
        let awaiting_result = run.phase == Phase::AwaitingResult;

        match &decision {
            Decision::Approve { .. } => {
                if !awaiting_spec && !awaiting_result {
                    return Err(CoreError::WrongPhase);
                }
            }
            Decision::RequestChanges { skip_review, .. } => {
                if awaiting_result {
                    if *skip_review {
                        return Err(CoreError::WrongPhase);
                    }
                } else if !awaiting_spec {
                    return Err(CoreError::WrongPhase);
                }
            }
            Decision::Review { .. } => {
                if !(awaiting_spec && run.spec_unreviewed) {
                    return Err(CoreError::WrongPhase);
                }
            }
        }

        enum Action {
            Approve,
            RequestChanges {
                comment: String,
                scope: Scope,
                skip_review: bool,
            },
            Review,
        }
        let (tree, action) = match decision {
            Decision::Approve { tree } => (tree, Action::Approve),
            Decision::RequestChanges {
                tree,
                comment,
                scope,
                skip_review,
            } => (
                tree,
                Action::RequestChanges {
                    comment,
                    scope,
                    skip_review,
                },
            ),
            Decision::Review { tree } => (tree, Action::Review),
        };

        let workspace_dir = self.store.workspace_dir(id)?;
        let ws = Workspace::open(workspace_dir);
        let current = ws.head_tree().await?;
        if tree != current {
            return Err(CoreError::StaleApproval);
        }

        if awaiting_spec {
            match action {
                Action::Approve
                    if run
                        .change
                        .as_ref()
                        .is_some_and(|change| change.tasks.is_empty()) =>
                {
                    // Solo especificaciones: el código es el de partida y sus
                    // comprobaciones siguen valiendo.
                    run.result = Some(spec_only_result(&ws, &run).await?);
                    run.phase = Phase::AwaitingResult;
                    self.store
                        .append_event(id, EventKind::Info, "Propuesta aprobada")?;
                }
                Action::Approve => {
                    run.phase = Phase::Implementing {
                        task: 0,
                        attempt: 1,
                    };
                    self.store
                        .append_event(id, EventKind::Info, "Propuesta aprobada")?;
                }
                Action::RequestChanges {
                    comment,
                    skip_review,
                    ..
                } => {
                    add_amendment(&mut run, &comment);
                    run.spec_feedback = Some(Feedback {
                        comment,
                        after_code: false,
                    });
                    run.redrafted = false;
                    run.spec_unreviewed = skip_review;
                    run.phase = Phase::Drafting;
                    self.store.append_event(
                        id,
                        EventKind::Info,
                        "Cambios pedidos sobre la propuesta",
                    )?;
                }
                Action::Review => {
                    run.spec_unreviewed = false;
                    run.redrafted = false;
                    run.phase = Phase::ReviewingSpec;
                    self.store.append_event(
                        id,
                        EventKind::Info,
                        "Revisión de la propuesta pedida",
                    )?;
                }
            }
        } else if awaiting_result {
            match action {
                Action::Approve => {
                    run.phase = Phase::Delivering;
                    self.store
                        .append_event(id, EventKind::Info, "Resultado aprobado")?;
                }
                Action::RequestChanges {
                    comment,
                    scope: Scope::Code,
                    ..
                } => {
                    if run.change.is_none() {
                        return Err(CoreError::NotFound(
                            "falta el cambio redactado de la ejecución".to_owned(),
                        ));
                    }
                    let Some(base) = run.base_commit.clone() else {
                        return Err(CoreError::NotFound(
                            "falta el commit de partida de la ejecución".to_owned(),
                        ));
                    };
                    let diff = ws.diff(&base).await?;
                    let files = files_outside_openspec(&diff.files);
                    let Some(change) = run.change.as_mut() else {
                        return Err(CoreError::NotFound(
                            "falta el cambio redactado de la ejecución".to_owned(),
                        ));
                    };
                    let index = change.tasks.len();
                    change.tasks.push(Task {
                        title: "Ajuste pedido".to_owned(),
                        instructions: comment,
                        files,
                        agent: None,
                        commit: None,
                        last_failure: None,
                        reproduces: Vec::new(),
                        may_edit_reproduction: true,
                    });
                    run.diff_fixed = false;
                    run.phase = Phase::Implementing {
                        task: index,
                        attempt: 1,
                    };
                    self.store.append_event(
                        id,
                        EventKind::Info,
                        "Cambios pedidos sobre el resultado (código)",
                    )?;
                }
                Action::RequestChanges {
                    comment,
                    scope: Scope::Spec,
                    ..
                } => {
                    add_amendment(&mut run, &comment);
                    run.spec_feedback = Some(Feedback {
                        comment,
                        after_code: true,
                    });
                    run.redrafted = false;
                    run.spec_unreviewed = false;
                    run.diff_fixed = false;
                    run.phase = Phase::Drafting;
                    self.store.append_event(
                        id,
                        EventKind::Info,
                        "Cambios pedidos sobre lo especificado",
                    )?;
                }
                Action::Review => return Err(CoreError::WrongPhase),
            }
        }
        agents::assign_task_agents(&mut run);
        self.store.save(&run)?;
        Ok(run)
    }

    /// Descarta o recupera hallazgos de la última ronda de una etapa.
    pub async fn dismiss(
        &self,
        id: &str,
        target: ReviewStage,
        findings: &[FindingRef],
        dismissed: bool,
    ) -> Result<Run, CoreError> {
        let _lock = self.store.lock(id)?;
        let mut run = self.store.load(id)?;
        let allowed = matches!(
            (&run.phase, target),
            (Phase::AwaitingSpec, ReviewStage::Spec) | (Phase::AwaitingResult, ReviewStage::Diff)
        );
        if !allowed {
            return Err(CoreError::WrongPhase);
        }
        if findings.is_empty() {
            return Err(CoreError::NotFound(
                "el hallazgo indicado en la última revisión".to_owned(),
            ));
        }

        let latest_round = {
            let reviews = stage_reviews(&run, target);
            let Some(round) = reviews.iter().map(|review| review.round).max() else {
                return Err(CoreError::NotFound(
                    "el hallazgo indicado en la última revisión".to_owned(),
                ));
            };
            for reference in findings {
                let found = reviews.iter().any(|review| {
                    review.round == round
                        && review.findings.iter().any(|finding| {
                            finding.quote == reference.quote && finding.problem == reference.problem
                        })
                });
                if !found {
                    return Err(CoreError::NotFound(
                        "el hallazgo indicado en la última revisión".to_owned(),
                    ));
                }
            }
            round
        };

        let targets: Vec<Finding> = stage_reviews(&run, target)
            .iter()
            .filter(|review| review.round == latest_round)
            .flat_map(|review| &review.findings)
            .filter(|finding| matches_ref(finding, findings))
            .cloned()
            .collect();
        let count = targets.len();
        for review in stage_reviews_mut(&mut run, target).iter_mut() {
            let is_latest = review.round == latest_round;
            for finding in &mut review.findings {
                if dismissed {
                    if is_latest && matches_ref(finding, findings) {
                        finding.dismissed = true;
                    }
                } else if (is_latest && matches_ref(finding, findings))
                    || (!is_latest && targets.iter().any(|target| same_finding(target, finding)))
                {
                    finding.dismissed = false;
                }
            }
        }

        let message = match (dismissed, count) {
            (true, 1) => "Hallazgo descartado".to_owned(),
            (true, count) => format!("Hallazgos descartados: {count}"),
            (false, 1) => "Hallazgo recuperado".to_owned(),
            (false, count) => format!("Hallazgos recuperados: {count}"),
        };
        self.store.append_event(id, EventKind::Info, &message)?;
        self.store.save(&run)?;
        Ok(run)
    }

    pub async fn decide_scope(&self, id: &str, choice: ScopeChoice) -> Result<Run, CoreError> {
        let _lock = self.store.lock(id)?;
        let mut run = self.store.load(id)?;
        if run.phase != Phase::AwaitingScope {
            return Err(CoreError::WrongPhase);
        }
        let Some(scoping) = run.scoping.as_mut() else {
            return Err(CoreError::NotFound(
                "falta el alcance propuesto de la ejecución".to_owned(),
            ));
        };
        let (ScopeChoice::Approve { revision, .. } | ScopeChoice::RequestChanges { revision, .. }) =
            &choice;
        if *revision != scoping.revision {
            return Err(CoreError::StaleApproval);
        }
        let event = match choice {
            ScopeChoice::Approve { decision, .. } => {
                if decision.alternative >= scoping.proposal.alternatives.len() {
                    return Err(CoreError::NotFound(
                        "la alternativa elegida no está en el alcance".to_owned(),
                    ));
                }
                if decision.answers.len() != scoping.proposal.questions.len() {
                    return Err(CoreError::NotFound(
                        "las respuestas no coinciden con las preguntas del alcance".to_owned(),
                    ));
                }
                scoping.decision = Some(decision);
                run.phase = Phase::Drafting;
                "Alcance aprobado"
            }
            ScopeChoice::RequestChanges { comment, .. } => {
                scoping.feedback = Some(comment);
                run.phase = Phase::Scoping;
                "Otro alcance pedido"
            }
        };
        self.store.append_event(id, EventKind::Info, event)?;
        self.store.save(&run)?;
        Ok(run)
    }

    pub async fn retry(
        &self,
        id: &str,
        models: Option<Models>,
        project: Option<ProjectConfig>,
        agents: Option<Vec<AgentOverride>>,
    ) -> Result<Run, CoreError> {
        if let Some(project) = project.as_ref() {
            let snapshot = self.store.load(id)?;
            if !project_is_allowed(&snapshot, project) {
                return Err(CoreError::WrongPhase);
            }
        }
        let _lock = self.store.lock(id)?;
        let mut run = self.store.load(id)?;
        if run.phase != Phase::NeedsHelp || run.help.is_none() {
            return Err(CoreError::WrongPhase);
        }
        if let Some(project) = project.as_ref() {
            if !project_is_allowed(&run, project) {
                return Err(CoreError::WrongPhase);
            }
        }
        if let Some(overrides) = agents {
            for item in &overrides {
                if !run.agents.iter().any(|agent| agent.id == item.id) {
                    return Err(CoreError::NotFound(format!(
                        "el agente {} de la ejecución",
                        item.id
                    )));
                }
            }
            run.agents = run
                .agents
                .drain(..)
                .filter_map(|mut agent| {
                    let item = overrides.iter().find(|item| item.id == agent.id)?;
                    agent.choice = item.choice.clone();
                    Some(agent)
                })
                .collect();
        }
        let Some(help) = run.help.take() else {
            return Err(CoreError::WrongPhase);
        };
        let preserve_edits = !help.token_limit
            && match &help.resume_phase {
                Phase::Implementing { task, .. } => {
                    run.change
                        .as_ref()
                        .and_then(|change| change.tasks.get(*task))
                        .and_then(|task| task.last_failure.as_deref())
                        == Some(help.detail.as_str())
                }
                _ => false,
            };
        let from_preparing = help.resume_phase == Phase::Preparing;
        run.retry_edits = preserve_edits;
        run.phase = match help.resume_phase {
            Phase::Implementing { task, .. } => Phase::Implementing { task, attempt: 1 },
            other => other,
        };
        if let Some(models) = models {
            run.models = models;
        }
        if let Some(project) = project {
            if from_preparing {
                run.project = project;
            } else if run.kind != RunKind::Project {
                for check in &mut run.project.checks {
                    if let Some(current) = project.checks.iter().find(|current| {
                        current.name == check.name && current.command == check.command
                    }) {
                        check.fix = current.fix.clone();
                    }
                }
            }
        }
        run.tokens_accepted = run.tokens_used();
        agents::assign_task_agents(&mut run);
        self.store.save(&run)?;
        self.store
            .append_event(id, EventKind::Info, "Reintento solicitado")?;
        Ok(run)
    }

    /// Vuelve a redactar la propuesta tras un fallo de implementación.
    pub async fn revise(&self, id: &str, comment: &str) -> Result<Run, CoreError> {
        let _lock = self.store.lock(id)?;
        let mut run = self.store.load(id)?;
        if run.phase != Phase::NeedsHelp {
            return Err(CoreError::WrongPhase);
        }
        let Some(help) = run.help.clone() else {
            return Err(CoreError::WrongPhase);
        };
        if help.token_limit || !matches!(help.resume_phase, Phase::Implementing { .. }) {
            return Err(CoreError::WrongPhase);
        }
        let stopped = format!(
            "La implementación se detuvo: {}\n{}",
            help.reason, help.detail
        );
        let text = if comment.trim().is_empty() {
            stopped
        } else {
            format!("{comment}\n\n{stopped}")
        };
        add_amendment(&mut run, comment);
        run.spec_feedback = Some(Feedback {
            comment: text,
            after_code: run.result.is_some(),
        });
        run.redrafted = false;
        run.spec_unreviewed = false;
        run.diff_fixed = false;
        run.help = None;
        run.phase = Phase::Drafting;
        run.tokens_accepted = run.tokens_used();
        self.store.save(&run)?;
        self.store
            .append_event(id, EventKind::Info, "Corrección de la propuesta solicitada")?;
        Ok(run)
    }

    pub async fn discard(&self, id: &str) -> Result<Run, CoreError> {
        let _lock = self.store.lock(id)?;
        let mut run = self.store.load(id)?;
        if matches!(run.phase, Phase::Delivered | Phase::Discarded) {
            return Err(CoreError::WrongPhase);
        }
        let procs = self.store.procs_dir(id)?;
        if let Err(err) = kill_leftovers(&procs) {
            let _ = self.store.append_event(
                id,
                EventKind::Warning,
                &format!("No se pudieron terminar los procesos restantes: {err}"),
            );
        }
        run.phase = Phase::Discarded;
        run.help = None;
        self.store.save(&run)?;

        let workspace = self.store.workspace_dir(id)?;
        let reviews = self.store.reviews_dir(id)?;
        let lectura = self.store.reading_dir(id)?;
        for dir in [workspace, reviews, lectura] {
            match fs::remove_dir_all(&dir) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => {
                    let name = dir
                        .file_name()
                        .map(|value| value.to_string_lossy().into_owned())
                        .unwrap_or_else(|| dir.display().to_string());
                    self.store.append_event(
                        id,
                        EventKind::Warning,
                        &format!("No se pudo borrar {name}: {err}"),
                    )?;
                }
            }
        }
        Ok(run)
    }

    pub(super) fn event(&self, id: &str, kind: EventKind, message: &str) -> Result<(), PhaseError> {
        self.store
            .append_event(id, kind, message)
            .map_err(PhaseError::Store)
    }

    pub(super) fn search_path(&self) -> PhaseResult<std::ffi::OsString> {
        std::env::join_paths(self.dirs.as_slice().iter().map(|dir| dir.as_os_str())).map_err(
            |err| PhaseError::help("No se pudo construir el PATH de búsqueda", err.to_string()),
        )
    }
}

fn stage_reviews(run: &Run, stage: ReviewStage) -> &[Review] {
    match stage {
        ReviewStage::Spec => &run.spec_reviews,
        ReviewStage::Diff => &run.diff_reviews,
    }
}

fn stage_reviews_mut(run: &mut Run, stage: ReviewStage) -> &mut Vec<Review> {
    match stage {
        ReviewStage::Spec => &mut run.spec_reviews,
        ReviewStage::Diff => &mut run.diff_reviews,
    }
}

fn matches_ref(finding: &Finding, references: &[FindingRef]) -> bool {
    references
        .iter()
        .any(|reference| finding.quote == reference.quote && finding.problem == reference.problem)
}

async fn spec_only_result(ws: &Workspace, run: &Run) -> Result<ResultSummary, CoreError> {
    let (Some(base), Some(head)) = (&run.base_commit, &run.head) else {
        return Err(CoreError::NotFound(
            "faltan los commits de la ejecución".to_owned(),
        ));
    };
    let checks = run
        .baseline
        .iter()
        .map(|check| CheckResult {
            failed_before: !check.passed,
            ..check.clone()
        })
        .collect();
    implement::build_result(ws, base, head, checks, None)
        .await
        .map_err(|err| match err {
            PhaseError::Store(err) => err,
            PhaseError::Cancelled => CoreError::Cancelled,
            PhaseError::Help { reason, detail } => {
                io::Error::other(format!("{reason}: {detail}")).into()
            }
        })
}

/// Pausa antes de una fase que llama a agentes si se alcanzó el límite.
fn token_limit_help(run: &Run, phase: &Phase) -> Option<Help> {
    if !matches!(
        phase,
        Phase::Scoping
            | Phase::Drafting
            | Phase::ReviewingSpec
            | Phase::Implementing { attempt: 1, .. }
            | Phase::ReviewingDiff
    ) {
        return None;
    }
    let limit = run.project.token_limit?;
    let total = run.tokens_used();
    let used = total.saturating_sub(run.tokens_accepted);
    if used < limit {
        return None;
    }
    let mut detail = if run.tokens_accepted == 0 {
        format!("Límite: {}. Usados: {}.", thousands(limit), thousands(used))
    } else {
        format!(
            "Límite: {}. Usados desde la última vez que decidiste seguir: {}. En total: {}.",
            thousands(limit),
            thousands(used),
            thousands(total),
        )
    };
    detail.push_str(&format!(
        " Para seguir, continúa: podrá usar otros {} antes de volver a parar.",
        thousands(limit)
    ));
    let unknown = run
        .calls
        .iter()
        .filter(|call| call.usage.input_tokens.is_none() || call.usage.output_tokens.is_none())
        .count();
    if unknown == 1 {
        detail.push_str(" 1 llamada no informó de sus tokens y no se cuenta.");
    } else if unknown > 1 {
        detail.push_str(&format!(
            " {} llamadas no informaron de sus tokens y no se cuentan.",
            thousands(unknown as u64)
        ));
    }
    Some(Help {
        reason: "La ejecución ha llegado a su límite de tokens".to_owned(),
        detail,
        resume_phase: phase.clone(),
        token_limit: true,
    })
}

/// Número con punto de millares.
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

pub(super) fn ws_help(reason: &str, err: WorkspaceError) -> PhaseError {
    PhaseError::help(reason, err.to_string())
}

pub(super) async fn reset_worktree(
    engine: &Engine,
    run_id: &str,
    ws: &Workspace,
    head: &str,
) -> PhaseResult<()> {
    let discarded = ws
        .reset(head)
        .await
        .map_err(|err| ws_help("No se pudo reiniciar la copia privada", err))?;
    if !discarded.is_empty() {
        engine.event(
            run_id,
            EventKind::Warning,
            &format!(
                "Se descartan cambios pendientes de la copia: {}",
                discarded.join(", ")
            ),
        )?;
    }
    Ok(())
}

pub(super) async fn restore_copy(
    engine: &Engine,
    run_id: &str,
    ws: &Workspace,
    head: &str,
) -> PhaseResult<()> {
    ws.unshield()
        .map_err(|err| ws_help("No se pudo restaurar la copia privada", err))?;
    reset_worktree(engine, run_id, ws, head).await
}

pub(super) fn files_outside_openspec(files: &[ChangedFile]) -> Vec<String> {
    files
        .iter()
        .filter(|file| file.path != "openspec" && !file.path.starts_with("openspec/"))
        .map(|file| file.path.clone())
        .collect()
}

/// Guarda lo pedido después de aprobar el alcance, que manda sobre él.
fn add_amendment(run: &mut Run, comment: &str) {
    if comment.trim().is_empty() {
        return;
    }
    if let Some(scoping) = run.scoping.as_mut().filter(|item| item.decision.is_some()) {
        scoping.amendments.push(comment.to_owned());
    }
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

fn project_is_allowed(run: &Run, project: &ProjectConfig) -> bool {
    same_repo(&project.repo, &run.project.repo)
}

fn phase_label(phase: &Phase) -> &'static str {
    match phase {
        Phase::Preparing => "Preparación",
        Phase::Scoping => "Alcance",
        Phase::AwaitingScope => "Esperando aprobación del alcance",
        Phase::Drafting => "Redacción",
        Phase::ReviewingSpec => "Revisión de la propuesta",
        Phase::AwaitingSpec => "Esperando aprobación de la propuesta",
        Phase::Implementing { .. } => "Implementación",
        Phase::ReviewingDiff => "Revisión del diff",
        Phase::AwaitingResult => "Esperando aprobación del resultado",
        Phase::Delivering => "Entrega",
        Phase::Delivered => "Entregado",
        Phase::Discarded => "Descartado",
        Phase::NeedsHelp => "Necesita ayuda",
    }
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("store", &self.store)
            .field("dirs", &self.dirs)
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}
