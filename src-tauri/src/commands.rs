//! Comandos de Tauri: capa fina sobre `RunManager` y el selector de carpetas nativo.

use harness_agents::SearchDirs;
use harness_core::{
    AgentOverride, AgentTemplate, ApprovalView, Depth, FindingRef, Models, ReviewStage, Role,
    RunKind, Snapshot,
};
use harness_work_items::{Provider, WorkItemSummary};
use harness_workspace::Remote;
use tauri::State;

use crate::agents::{AgentInput, ProjectAgent};
use crate::error::AppError;
use crate::projects::{
    AddProjectResult, CommandSuggestion, DocumentsReport, Project, ProjectBranches,
};
use crate::runs::{
    DecisionInput, DriftState, OpenTarget, ProjectUsage, PullRequestComments, PullRequestDraft,
    RunDetails, RunEvents, RunList, RunManager, ScopeDecisionInput,
};
use crate::skills::{ProjectSkill, ProjectSkills, SkillReadVersion};
use crate::work_items::{ConnectionInput, ImportedWorkItem, WorkItemsStatus};

// ---------------------------------------------------------------------------
// Capa de comandos sin Tauri (para probar el recorrido completo sin ventana)
// ---------------------------------------------------------------------------

pub async fn list_projects(manager: &RunManager) -> Result<Vec<Project>, AppError> {
    manager.list_projects().await
}

pub async fn add_project(manager: &RunManager, path: &str) -> Result<AddProjectResult, AppError> {
    manager.add_project(path).await
}

pub async fn create_project(
    manager: &RunManager,
    parent: &str,
    name: &str,
) -> Result<Project, AppError> {
    manager.create_project(parent, name).await
}

pub async fn create_repository(
    manager: &RunManager,
    id: &str,
    name: &str,
    dirs: &SearchDirs,
) -> Result<(), AppError> {
    manager.create_repository(id, name, dirs).await
}

pub async fn project_branches(manager: &RunManager, id: &str) -> Result<ProjectBranches, AppError> {
    manager.project_branches(id).await
}

pub async fn suggest_commands(
    manager: &RunManager,
    id: &str,
) -> Result<CommandSuggestion, AppError> {
    manager.suggest_commands(id).await
}

pub async fn update_project(manager: &RunManager, project: Project) -> Result<Project, AppError> {
    manager.update_project(project).await
}

pub async fn check_documents(
    manager: &RunManager,
    documents: Vec<String>,
    exclusions: Vec<String>,
) -> Result<DocumentsReport, AppError> {
    manager.check_documents(documents, exclusions).await
}

pub async fn remove_project(manager: &RunManager, id: &str) -> Result<(), AppError> {
    manager.remove_project(id).await
}

pub async fn work_items_status(
    manager: &RunManager,
    project_id: &str,
    provider: Provider,
) -> Result<WorkItemsStatus, AppError> {
    manager.work_items_status(project_id, provider).await
}

pub async fn connect_work_items(
    manager: &RunManager,
    project_id: &str,
    provider: Provider,
    input: ConnectionInput,
) -> Result<WorkItemsStatus, AppError> {
    manager
        .connect_work_items(project_id, provider, &input)
        .await
}

pub async fn disconnect_work_items(
    manager: &RunManager,
    project_id: &str,
    provider: Provider,
) -> Result<WorkItemsStatus, AppError> {
    manager.disconnect_work_items(project_id, provider).await
}

pub async fn search_work_items(
    manager: &RunManager,
    project_id: &str,
    provider: Provider,
    query: &str,
    include_closed: bool,
) -> Result<Vec<WorkItemSummary>, AppError> {
    manager
        .search_work_items(project_id, provider, query, include_closed)
        .await
}

pub async fn get_work_item(
    manager: &RunManager,
    project_id: &str,
    provider: Provider,
    work_item_id: u64,
) -> Result<ImportedWorkItem, AppError> {
    manager
        .get_work_item(project_id, provider, work_item_id)
        .await
}

pub async fn list_runs(manager: &RunManager) -> Result<RunList, AppError> {
    manager.list_runs().await
}

pub async fn project_usage(manager: &RunManager, id: &str) -> Result<ProjectUsage, AppError> {
    manager.project_usage(id).await
}

pub async fn start_drift(manager: &RunManager, id: &str) -> Result<(), AppError> {
    manager.start_drift(id).await
}

pub async fn cancel_drift(manager: &RunManager, id: &str) -> Result<(), AppError> {
    manager.cancel_drift(id).await
}

pub async fn drift_state(manager: &RunManager, id: &str) -> Result<DriftState, AppError> {
    manager.drift_state(id).await
}

pub async fn get_run(manager: &RunManager, id: &str) -> Result<RunDetails, AppError> {
    manager.get_run(id).await
}

pub async fn run_events(
    manager: &RunManager,
    id: &str,
    after: usize,
) -> Result<RunEvents, AppError> {
    manager.run_events(id, after).await
}

pub async fn approval_view(manager: &RunManager, id: &str) -> Result<ApprovalView, AppError> {
    manager.approval_view(id).await
}

#[allow(clippy::too_many_arguments)]
pub async fn start_run(
    manager: &RunManager,
    project_id: &str,
    request: &str,
    kind: RunKind,
    depth: Option<Depth>,
    base_branch: Option<String>,
    skills: Option<Vec<String>>,
    agents: Option<Vec<String>>,
) -> Result<String, AppError> {
    manager
        .start_run(
            project_id,
            request,
            kind,
            depth,
            base_branch,
            skills,
            agents,
        )
        .await
}

pub async fn resume_run(manager: &RunManager, id: &str) -> Result<(), AppError> {
    manager.resume_run(id).await
}

pub async fn pause_run(manager: &RunManager, id: &str) -> Result<(), AppError> {
    manager.pause_run(id).await
}

pub async fn decide_run(
    manager: &RunManager,
    id: &str,
    decision: DecisionInput,
) -> Result<(), AppError> {
    manager.decide_run(id, decision).await
}

pub async fn decide_scope(
    manager: &RunManager,
    id: &str,
    decision: ScopeDecisionInput,
) -> Result<(), AppError> {
    manager.decide_scope(id, decision).await
}

pub async fn retry_run(
    manager: &RunManager,
    id: &str,
    models: Option<Models>,
    agents: Option<Vec<AgentOverride>>,
) -> Result<(), AppError> {
    manager.retry_run(id, models, agents).await
}

pub async fn revise_run(manager: &RunManager, id: &str, comment: &str) -> Result<(), AppError> {
    manager.revise_run(id, comment).await
}

pub async fn dismiss_findings(
    manager: &RunManager,
    id: &str,
    target: ReviewStage,
    findings: &[FindingRef],
    dismissed: bool,
) -> Result<(), AppError> {
    manager
        .dismiss_findings(id, target, findings, dismissed)
        .await
}

pub async fn discard_run(manager: &RunManager, id: &str) -> Result<(), AppError> {
    manager.discard_run(id).await
}

pub async fn push_targets(manager: &RunManager, id: &str) -> Result<Vec<Remote>, AppError> {
    manager.push_targets(id).await
}

pub async fn pull_request_draft(
    manager: &RunManager,
    id: &str,
    dirs: &SearchDirs,
) -> Result<PullRequestDraft, AppError> {
    manager.pull_request_draft(id, dirs).await
}

pub async fn create_pull_request(
    manager: &RunManager,
    id: &str,
    title: &str,
    body: &str,
    draft: bool,
    dirs: &SearchDirs,
) -> Result<(), AppError> {
    manager
        .create_pull_request(id, title, body, draft, dirs)
        .await
}

pub async fn refresh_pull_request(
    manager: &RunManager,
    id: &str,
    dirs: &SearchDirs,
) -> Result<(), AppError> {
    manager.refresh_pull_request(id, dirs).await
}

pub async fn push_run(manager: &RunManager, id: &str, remote: &str) -> Result<(), AppError> {
    manager.push_run(id, remote).await
}

pub async fn push_correction(
    manager: &RunManager,
    id: &str,
    separate: bool,
    dirs: &SearchDirs,
) -> Result<(), AppError> {
    manager.push_correction(id, separate, dirs).await
}

pub async fn pull_request_comments(
    manager: &RunManager,
    id: &str,
    dirs: &SearchDirs,
) -> Result<PullRequestComments, AppError> {
    manager.pull_request_comments(id, dirs).await
}

pub async fn start_correction(
    manager: &RunManager,
    id: &str,
    request: &str,
    dirs: &SearchDirs,
) -> Result<String, AppError> {
    manager.start_correction(id, request, dirs).await
}

pub async fn open_pushed(
    manager: &RunManager,
    id: &str,
    target: OpenTarget,
) -> Result<(), AppError> {
    manager.open_pushed(id, target).await
}

pub async fn agent_templates(
    manager: &RunManager,
    project_id: &str,
) -> Result<Vec<AgentTemplate>, AppError> {
    manager.agent_templates(project_id).await
}

pub async fn save_agent(
    manager: &RunManager,
    project_id: &str,
    agent: AgentInput,
) -> Result<Vec<ProjectAgent>, AppError> {
    manager.save_agent(project_id, agent)
}

pub async fn delete_agent(
    manager: &RunManager,
    project_id: &str,
    id: &str,
) -> Result<Vec<ProjectAgent>, AppError> {
    manager.delete_agent(project_id, id)
}

pub async fn project_skills(
    manager: &RunManager,
    project_id: &str,
) -> Result<ProjectSkills, AppError> {
    manager.project_skills(project_id).await
}

pub async fn read_skill(
    manager: &RunManager,
    project_id: &str,
    id: &str,
    version: SkillReadVersion,
) -> Result<Snapshot, AppError> {
    manager.read_skill(project_id, id, version).await
}

pub async fn activate_skill(
    manager: &RunManager,
    project_id: &str,
    id: &str,
    hash: &str,
    roles: Vec<Role>,
    include_documents: bool,
) -> Result<Vec<ProjectSkill>, AppError> {
    manager
        .activate_skill(project_id, id, hash, roles, include_documents)
        .await
}

pub async fn deactivate_skill(
    manager: &RunManager,
    project_id: &str,
    id: &str,
) -> Result<Vec<ProjectSkill>, AppError> {
    manager.deactivate_skill(project_id, id).await
}

pub async fn save_own_skill(
    manager: &RunManager,
    id: Option<String>,
    name: String,
    description: String,
    instructions: String,
) -> Result<String, AppError> {
    manager
        .save_own_skill(id, name, description, instructions)
        .await
}

pub async fn import_skill(manager: &RunManager, path: &str) -> Result<String, AppError> {
    manager.import_skill(path).await
}

pub async fn delete_own_skill(manager: &RunManager, id: &str) -> Result<(), AppError> {
    manager.delete_own_skill(id).await
}

// ---------------------------------------------------------------------------
// Comandos de Tauri
// ---------------------------------------------------------------------------

#[tauri::command(rename = "list_projects")]
pub async fn tauri_list_projects(manager: State<'_, RunManager>) -> Result<Vec<Project>, AppError> {
    list_projects(manager.inner()).await
}

#[tauri::command(rename = "pick_folder")]
pub async fn tauri_pick_folder(app: tauri::AppHandle) -> Result<Option<String>, AppError> {
    use tauri_plugin_dialog::DialogExt;

    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |path| {
        let value = path
            .and_then(|file| file.into_path().ok())
            .map(|path| path.to_string_lossy().into_owned());
        let _ = sender.send(value);
    });
    match receiver.await {
        Ok(value) => Ok(value),
        Err(_) => Err(AppError::other(
            "No se pudo obtener la carpeta elegida en el selector.",
        )),
    }
}

#[tauri::command(rename = "add_project")]
pub async fn tauri_add_project(
    manager: State<'_, RunManager>,
    path: String,
) -> Result<AddProjectResult, AppError> {
    add_project(manager.inner(), &path).await
}

#[tauri::command(rename = "create_project")]
pub async fn tauri_create_project(
    manager: State<'_, RunManager>,
    parent: String,
    name: String,
) -> Result<Project, AppError> {
    create_project(manager.inner(), &parent, &name).await
}

#[tauri::command(rename = "create_repository")]
pub async fn tauri_create_repository(
    manager: State<'_, RunManager>,
    id: String,
    name: String,
) -> Result<(), AppError> {
    create_repository(manager.inner(), &id, &name, &SearchDirs::from_system()).await
}

#[tauri::command(rename = "project_branches")]
pub async fn tauri_project_branches(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<ProjectBranches, AppError> {
    project_branches(manager.inner(), &id).await
}

#[tauri::command(rename = "suggest_commands")]
pub async fn tauri_suggest_commands(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<CommandSuggestion, AppError> {
    suggest_commands(manager.inner(), &id).await
}

#[tauri::command(rename = "update_project")]
pub async fn tauri_update_project(
    manager: State<'_, RunManager>,
    project: Project,
) -> Result<Project, AppError> {
    update_project(manager.inner(), project).await
}

#[tauri::command(rename = "check_documents")]
pub async fn tauri_check_documents(
    manager: State<'_, RunManager>,
    documents: Vec<String>,
    exclusions: Vec<String>,
) -> Result<DocumentsReport, AppError> {
    check_documents(manager.inner(), documents, exclusions).await
}

#[tauri::command(rename = "remove_project")]
pub async fn tauri_remove_project(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<(), AppError> {
    remove_project(manager.inner(), &id).await
}

#[tauri::command(rename = "list_runs")]
pub async fn tauri_list_runs(manager: State<'_, RunManager>) -> Result<RunList, AppError> {
    list_runs(manager.inner()).await
}

#[tauri::command(rename = "project_usage")]
pub async fn tauri_project_usage(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<ProjectUsage, AppError> {
    project_usage(manager.inner(), &id).await
}

#[tauri::command(rename = "start_drift")]
pub async fn tauri_start_drift(manager: State<'_, RunManager>, id: String) -> Result<(), AppError> {
    start_drift(manager.inner(), &id).await
}

#[tauri::command(rename = "cancel_drift")]
pub async fn tauri_cancel_drift(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<(), AppError> {
    cancel_drift(manager.inner(), &id).await
}

#[tauri::command(rename = "drift_state")]
pub async fn tauri_drift_state(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<DriftState, AppError> {
    drift_state(manager.inner(), &id).await
}

#[tauri::command(rename = "get_run")]
pub async fn tauri_get_run(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<RunDetails, AppError> {
    get_run(manager.inner(), &id).await
}

#[tauri::command(rename = "run_events")]
pub async fn tauri_run_events(
    manager: State<'_, RunManager>,
    id: String,
    after: usize,
) -> Result<RunEvents, AppError> {
    run_events(manager.inner(), &id, after).await
}

#[tauri::command(rename = "approval_view")]
pub async fn tauri_approval_view(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<ApprovalView, AppError> {
    approval_view(manager.inner(), &id).await
}

#[tauri::command(rename = "start_run")]
#[allow(clippy::too_many_arguments)]
pub async fn tauri_start_run(
    manager: State<'_, RunManager>,
    project_id: String,
    request: String,
    kind: RunKind,
    depth: Option<Depth>,
    base_branch: Option<String>,
    skills: Option<Vec<String>>,
    agents: Option<Vec<String>>,
) -> Result<String, AppError> {
    start_run(
        manager.inner(),
        &project_id,
        &request,
        kind,
        depth,
        base_branch,
        skills,
        agents,
    )
    .await
}

#[tauri::command(rename = "resume_run")]
pub async fn tauri_resume_run(manager: State<'_, RunManager>, id: String) -> Result<(), AppError> {
    resume_run(manager.inner(), &id).await
}

#[tauri::command(rename = "pause_run")]
pub async fn tauri_pause_run(manager: State<'_, RunManager>, id: String) -> Result<(), AppError> {
    pause_run(manager.inner(), &id).await
}

#[tauri::command(rename = "decide_run")]
pub async fn tauri_decide_run(
    manager: State<'_, RunManager>,
    id: String,
    decision: DecisionInput,
) -> Result<(), AppError> {
    decide_run(manager.inner(), &id, decision).await
}

#[tauri::command(rename = "decide_scope")]
pub async fn tauri_decide_scope(
    manager: State<'_, RunManager>,
    id: String,
    decision: ScopeDecisionInput,
) -> Result<(), AppError> {
    decide_scope(manager.inner(), &id, decision).await
}

#[tauri::command(rename = "retry_run")]
pub async fn tauri_retry_run(
    manager: State<'_, RunManager>,
    id: String,
    models: Option<Models>,
    agents: Option<Vec<AgentOverride>>,
) -> Result<(), AppError> {
    retry_run(manager.inner(), &id, models, agents).await
}

#[tauri::command(rename = "revise_run")]
pub async fn tauri_revise_run(
    manager: State<'_, RunManager>,
    id: String,
    comment: String,
) -> Result<(), AppError> {
    revise_run(manager.inner(), &id, &comment).await
}

#[tauri::command(rename = "dismiss_findings")]
pub async fn tauri_dismiss_findings(
    manager: State<'_, RunManager>,
    id: String,
    target: ReviewStage,
    findings: Vec<FindingRef>,
    dismissed: bool,
) -> Result<(), AppError> {
    dismiss_findings(manager.inner(), &id, target, &findings, dismissed).await
}

#[tauri::command(rename = "discard_run")]
pub async fn tauri_discard_run(manager: State<'_, RunManager>, id: String) -> Result<(), AppError> {
    discard_run(manager.inner(), &id).await
}

#[tauri::command(rename = "push_targets")]
pub async fn tauri_push_targets(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<Vec<Remote>, AppError> {
    push_targets(manager.inner(), &id).await
}

#[tauri::command(rename = "pull_request_draft")]
pub async fn tauri_pull_request_draft(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<PullRequestDraft, AppError> {
    pull_request_draft(manager.inner(), &id, &SearchDirs::from_system()).await
}

#[tauri::command(rename = "create_pull_request")]
pub async fn tauri_create_pull_request(
    manager: State<'_, RunManager>,
    id: String,
    title: String,
    body: String,
    draft: bool,
) -> Result<(), AppError> {
    let dirs = SearchDirs::from_system();
    create_pull_request(manager.inner(), &id, &title, &body, draft, &dirs).await
}

#[tauri::command(rename = "refresh_pull_request")]
pub async fn tauri_refresh_pull_request(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<(), AppError> {
    refresh_pull_request(manager.inner(), &id, &SearchDirs::from_system()).await
}

#[tauri::command(rename = "push_run")]
pub async fn tauri_push_run(
    manager: State<'_, RunManager>,
    id: String,
    remote: String,
    separate: Option<bool>,
) -> Result<(), AppError> {
    let manager = manager.inner();
    if manager.store().load(&id)?.corrects.is_some() {
        let dirs = SearchDirs::from_system();
        return push_correction(manager, &id, separate.unwrap_or_default(), &dirs).await;
    }
    push_run(manager, &id, &remote).await
}

#[tauri::command(rename = "pull_request_comments")]
pub async fn tauri_pull_request_comments(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<PullRequestComments, AppError> {
    pull_request_comments(manager.inner(), &id, &SearchDirs::from_system()).await
}

#[tauri::command(rename = "start_correction")]
pub async fn tauri_start_correction(
    manager: State<'_, RunManager>,
    id: String,
    request: String,
) -> Result<String, AppError> {
    let dirs = SearchDirs::from_system();
    start_correction(manager.inner(), &id, &request, &dirs).await
}

#[tauri::command(rename = "open_pushed")]
pub async fn tauri_open_pushed(
    manager: State<'_, RunManager>,
    id: String,
    target: OpenTarget,
) -> Result<(), AppError> {
    open_pushed(manager.inner(), &id, target).await
}

#[tauri::command(rename = "agent_templates")]
pub async fn tauri_agent_templates(
    manager: State<'_, RunManager>,
    project_id: String,
) -> Result<Vec<AgentTemplate>, AppError> {
    agent_templates(manager.inner(), &project_id).await
}

#[tauri::command(rename = "save_agent")]
pub async fn tauri_save_agent(
    manager: State<'_, RunManager>,
    project_id: String,
    agent: AgentInput,
) -> Result<Vec<ProjectAgent>, AppError> {
    save_agent(manager.inner(), &project_id, agent).await
}

#[tauri::command(rename = "delete_agent")]
pub async fn tauri_delete_agent(
    manager: State<'_, RunManager>,
    project_id: String,
    id: String,
) -> Result<Vec<ProjectAgent>, AppError> {
    delete_agent(manager.inner(), &project_id, &id).await
}

#[tauri::command(rename = "work_items_status")]
pub async fn tauri_work_items_status(
    manager: State<'_, RunManager>,
    project_id: String,
    provider: Provider,
) -> Result<WorkItemsStatus, AppError> {
    work_items_status(manager.inner(), &project_id, provider).await
}

#[tauri::command(rename = "connect_work_items")]
pub async fn tauri_connect_work_items(
    manager: State<'_, RunManager>,
    project_id: String,
    provider: Provider,
    input: ConnectionInput,
) -> Result<WorkItemsStatus, AppError> {
    connect_work_items(manager.inner(), &project_id, provider, input).await
}

#[tauri::command(rename = "disconnect_work_items")]
pub async fn tauri_disconnect_work_items(
    manager: State<'_, RunManager>,
    project_id: String,
    provider: Provider,
) -> Result<WorkItemsStatus, AppError> {
    disconnect_work_items(manager.inner(), &project_id, provider).await
}

#[tauri::command(rename = "search_work_items")]
pub async fn tauri_search_work_items(
    manager: State<'_, RunManager>,
    project_id: String,
    provider: Provider,
    query: String,
    include_closed: bool,
) -> Result<Vec<WorkItemSummary>, AppError> {
    search_work_items(
        manager.inner(),
        &project_id,
        provider,
        &query,
        include_closed,
    )
    .await
}

#[tauri::command(rename = "get_work_item")]
pub async fn tauri_get_work_item(
    manager: State<'_, RunManager>,
    project_id: String,
    provider: Provider,
    work_item_id: u64,
) -> Result<ImportedWorkItem, AppError> {
    get_work_item(manager.inner(), &project_id, provider, work_item_id).await
}

#[tauri::command(rename = "project_skills")]
pub async fn tauri_project_skills(
    manager: State<'_, RunManager>,
    project_id: String,
) -> Result<ProjectSkills, AppError> {
    project_skills(manager.inner(), &project_id).await
}

#[tauri::command(rename = "read_skill")]
pub async fn tauri_read_skill(
    manager: State<'_, RunManager>,
    project_id: String,
    id: String,
    version: SkillReadVersion,
) -> Result<Snapshot, AppError> {
    read_skill(manager.inner(), &project_id, &id, version).await
}

#[tauri::command(rename = "activate_skill")]
pub async fn tauri_activate_skill(
    manager: State<'_, RunManager>,
    project_id: String,
    id: String,
    hash: String,
    roles: Vec<Role>,
    include_documents: bool,
) -> Result<Vec<ProjectSkill>, AppError> {
    activate_skill(
        manager.inner(),
        &project_id,
        &id,
        &hash,
        roles,
        include_documents,
    )
    .await
}

#[tauri::command(rename = "deactivate_skill")]
pub async fn tauri_deactivate_skill(
    manager: State<'_, RunManager>,
    project_id: String,
    id: String,
) -> Result<Vec<ProjectSkill>, AppError> {
    deactivate_skill(manager.inner(), &project_id, &id).await
}

#[tauri::command(rename = "save_own_skill")]
pub async fn tauri_save_own_skill(
    manager: State<'_, RunManager>,
    id: Option<String>,
    name: String,
    description: String,
    instructions: String,
) -> Result<String, AppError> {
    save_own_skill(manager.inner(), id, name, description, instructions).await
}

#[tauri::command(rename = "import_skill")]
pub async fn tauri_import_skill(
    manager: State<'_, RunManager>,
    path: String,
) -> Result<String, AppError> {
    import_skill(manager.inner(), &path).await
}

#[tauri::command(rename = "delete_own_skill")]
pub async fn tauri_delete_own_skill(
    manager: State<'_, RunManager>,
    id: String,
) -> Result<(), AppError> {
    delete_own_skill(manager.inner(), &id).await
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::sync::Arc;

    use crate::commands;
    use harness_agents::AgentError;
    use harness_core::{
        CoreError, Decision, Depth, Models, Phase, RunKind, Scope, ScopeChoice, ScopeDecision,
    };
    use serde_json::{json, Value};
    use tokio::sync::Notify;

    use crate::error::{AppError, ErrorCode};
    use crate::runs::{DecisionInput, ScopeDecisionInput};
    use crate::test_support::{FakeStep, TestEnv};

    fn keys(value: &Value) -> BTreeSet<String> {
        value.as_object().unwrap().keys().cloned().collect()
    }

    fn assert_keys(value: &Value, expected: &[&str]) {
        let expected: BTreeSet<String> = expected.iter().map(|key| (*key).to_owned()).collect();
        assert_eq!(keys(value), expected, "{}", value);
    }

    #[test]
    fn argumentos_decision_y_models_como_en_api_ts() {
        let approve: DecisionInput =
            serde_json::from_value(json!({"kind": "approve", "tree": "abc"})).unwrap();
        assert_eq!(
            approve.into_core().unwrap(),
            Decision::Approve {
                tree: "abc".to_owned()
            }
        );

        let code: DecisionInput = serde_json::from_value(json!({
            "kind": "requestChanges",
            "tree": "def",
            "comment": "Ajusta el código",
            "scope": "code"
        }))
        .unwrap();
        assert_eq!(
            code.into_core().unwrap(),
            Decision::RequestChanges {
                tree: "def".to_owned(),
                comment: "Ajusta el código".to_owned(),
                scope: Scope::Code,
                skip_review: false,
            }
        );

        let spec: DecisionInput = serde_json::from_value(json!({
            "kind": "requestChanges",
            "tree": "ghi",
            "comment": "Cambia lo especificado",
            "scope": "spec"
        }))
        .unwrap();
        assert_eq!(
            spec.into_core().unwrap(),
            Decision::RequestChanges {
                tree: "ghi".to_owned(),
                comment: "Cambia lo especificado".to_owned(),
                scope: Scope::Spec,
                skip_review: false,
            }
        );

        let skipped: DecisionInput = serde_json::from_value(json!({
            "kind": "requestChanges",
            "tree": "ghi",
            "comment": "Un retoque",
            "scope": "spec",
            "skipReview": true
        }))
        .unwrap();
        assert_eq!(
            skipped.into_core().unwrap(),
            Decision::RequestChanges {
                tree: "ghi".to_owned(),
                comment: "Un retoque".to_owned(),
                scope: Scope::Spec,
                skip_review: true,
            }
        );

        let review: DecisionInput =
            serde_json::from_value(json!({"kind": "review", "tree": "jkl"})).unwrap();
        assert_eq!(
            review.into_core().unwrap(),
            Decision::Review {
                tree: "jkl".to_owned()
            }
        );

        let blank: DecisionInput = serde_json::from_value(json!({
            "kind": "requestChanges",
            "tree": "ghi",
            "comment": "   ",
            "scope": "spec"
        }))
        .unwrap();
        assert_eq!(blank.into_core().unwrap_err().code, ErrorCode::Invalid);

        let null_models: Option<Models> = serde_json::from_value(Value::Null).unwrap();
        assert_eq!(null_models, None);
        let models_json = serde_json::to_value(Models::default()).unwrap();
        let parsed: Option<Models> = serde_json::from_value(models_json).unwrap();
        assert_eq!(parsed, Some(Models::default()));
    }

    #[test]
    fn argumentos_del_alcance_como_en_api_ts() {
        let approve: ScopeDecisionInput = serde_json::from_value(json!({
            "kind": "approve",
            "revision": 2,
            "alternative": 1,
            "answers": ["", "Sí"],
            "comment": ""
        }))
        .unwrap();
        assert_eq!(
            approve.into_core().unwrap(),
            ScopeChoice::Approve {
                revision: 2,
                decision: ScopeDecision {
                    alternative: 1,
                    answers: vec![String::new(), "Sí".to_owned()],
                    comment: String::new(),
                },
            }
        );

        let changes: ScopeDecisionInput = serde_json::from_value(
            json!({"kind": "requestChanges", "revision": 1, "comment": "Más corto"}),
        )
        .unwrap();
        assert_eq!(
            changes.into_core().unwrap(),
            ScopeChoice::RequestChanges {
                revision: 1,
                comment: "Más corto".to_owned(),
            }
        );

        let blank: ScopeDecisionInput = serde_json::from_value(
            json!({"kind": "requestChanges", "revision": 1, "comment": "  "}),
        )
        .unwrap();
        let err = blank.into_core().unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(err.message, "Escribe un comentario para pedir cambios.");
    }

    #[tokio::test]
    async fn revision_completa_espera_el_alcance_y_sigue_al_aprobarlo() {
        let env = TestEnv::new();
        let added = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap();
        env.runner.reply_json(
            "scope",
            json!({
                "goal": "Mejorar",
                "included": ["Una mejora"],
                "excluded": [],
                "alternatives": [{"name": "Directa", "description": "Se cambia", "tradeoffs": "Rápida"}],
                "recommended": 0,
                "questions": []
            }),
        );
        let id = commands::start_run(
            &env.manager,
            &added.project.id,
            "Petición",
            RunKind::Change,
            Some(Depth::Full),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        env.manager.wait_idle_for_test(&id).await;
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert_eq!(details.run.phase, Phase::AwaitingScope);
        let json = serde_json::to_value(&details).unwrap();
        assert_eq!(json["run"]["depth"], "full");
        assert_eq!(json["run"]["phase"]["name"], "awaitingScope");
        assert_eq!(json["run"]["scoping"]["revision"], 1);
        assert!(commands::approval_view(&env.manager, &id).await.is_err());

        let stale = commands::decide_scope(
            &env.manager,
            &id,
            ScopeDecisionInput::RequestChanges {
                revision: 2,
                comment: "Otro".to_owned(),
            },
        )
        .await
        .unwrap_err();
        assert_eq!(stale.code, ErrorCode::Stale);

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        commands::decide_scope(
            &env.manager,
            &id,
            ScopeDecisionInput::Approve {
                revision: 1,
                alternative: 0,
                answers: Vec::new(),
                comment: String::new(),
            },
        )
        .await
        .unwrap();
        started.notified().await;
        let details = commands::get_run(&env.manager, &id).await.unwrap();
        assert_eq!(details.run.phase, Phase::Drafting);
        assert!(details.working);
        commands::pause_run(&env.manager, &id).await.unwrap();
    }

    #[test]
    fn errores_tienen_codigo_mensaje_y_campos_opcionales() {
        assert_eq!(AppError::from(CoreError::Busy).code, ErrorCode::Busy);
        assert_eq!(
            AppError::from(CoreError::StaleApproval).code,
            ErrorCode::Stale
        );
        assert_eq!(
            AppError::from(CoreError::WrongPhase).code,
            ErrorCode::WrongPhase
        );
        assert_eq!(
            AppError::from(CoreError::NotFound("20261224-101112-a1b2".to_owned())).code,
            ErrorCode::NotFound
        );
        assert_eq!(
            AppError::from(CoreError::OpenSpec("detalle".to_owned())).code,
            ErrorCode::Other
        );
        let busy = serde_json::to_value(AppError::from(CoreError::Busy)).unwrap();
        assert_keys(&busy, &["code", "message"]);
        assert_eq!(busy["code"], "busy");
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("name".to_owned(), "Falta.".to_owned());
        let invalid = serde_json::to_value(AppError::invalid("Revisa.", fields)).unwrap();
        assert_keys(&invalid, &["code", "fields", "message"]);
        assert_eq!(invalid["code"], "invalid");
        assert_eq!(invalid["fields"]["name"], "Falta.");
    }

    #[tokio::test]
    async fn formas_json_exactas_de_todas_las_respuestas() {
        let env = TestEnv::with_extra(&[("package.json", r#"{"scripts":{"test":"node --test"}}"#)]);
        let added = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap();
        let added_json = serde_json::to_value(&added).unwrap();
        assert_keys(&added_json, &["existing", "project"]);
        assert_keys(
            &added_json["project"],
            &["agents", "config", "id", "models", "name", "skills"],
        );
        assert_keys(
            &added_json["project"]["config"],
            &[
                "baseBranch",
                "checkTimeoutSecs",
                "checks",
                "documentExclusions",
                "documents",
                "repo",
                "setup",
                "tokenLimit",
            ],
        );
        assert_eq!(added_json["project"]["config"]["documents"], json!([]));
        assert_eq!(
            added_json["project"]["config"]["documentExclusions"],
            json!([])
        );
        assert_eq!(added_json["project"]["skills"], json!([]));
        assert_keys(
            &added_json["project"]["models"],
            &["drafter", "escalation", "implementer", "reviewer"],
        );
        assert_keys(
            &added_json["project"]["models"]["drafter"],
            &["cli", "model"],
        );
        let project_id = added.project.id.clone();

        let branches = commands::project_branches(&env.manager, &project_id)
            .await
            .unwrap();
        let branches_json = serde_json::to_value(&branches).unwrap();
        assert_keys(&branches_json, &["branches", "current"]);
        assert_eq!(branches_json["branches"], json!(["main"]));
        assert_eq!(branches_json["current"], "main");

        let suggestion = commands::suggest_commands(&env.manager, &project_id)
            .await
            .unwrap();
        let suggestion_json = serde_json::to_value(&suggestion).unwrap();
        assert_keys(&suggestion_json, &["checks", "setup"]);
        assert_eq!(
            suggestion_json,
            json!({
                "setup": [],
                "checks": [{"name": "test", "command": "npm run test"}],
            })
        );
        assert_keys(&suggestion_json["checks"][0], &["command", "name"]);

        let docs = env.tmp_path().join("docs");
        fs::create_dir_all(&docs).unwrap();
        fs::write(docs.join("guia.md"), "# Guía\n\nContenido.\n").unwrap();
        let missing = env.tmp_path().join("no-existe");
        let report = commands::check_documents(
            &env.manager,
            vec![
                docs.to_string_lossy().into_owned(),
                missing.to_string_lossy().into_owned(),
            ],
            vec![],
        )
        .await
        .unwrap();
        let report_json = serde_json::to_value(&report).unwrap();
        assert_keys(
            &report_json,
            &["files", "unmatchedExclusions", "unreadable"],
        );
        assert_eq!(report_json["files"], 1);
        assert_eq!(report_json["unmatchedExclusions"], json!([]));
        assert_keys(&report_json["unreadable"][0], &["path", "reason"]);
        assert_eq!(report_json["unreadable"][0]["reason"], "missingFolder");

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
            None,
        )
        .await
        .unwrap();
        started.notified().await;

        let details = commands::get_run(&env.manager, &id).await.unwrap();
        let details_json = serde_json::to_value(&details).unwrap();
        assert_keys(
            &details_json,
            &["lastError", "pushing", "run", "working", "workingSince"],
        );
        assert_eq!(details_json["working"], true);
        assert_eq!(details_json["pushing"], false);
        assert!(details_json["workingSince"].is_string());
        assert_eq!(details_json["lastError"], Value::Null);
        assert_keys(
            &details_json["run"],
            &[
                "agents",
                "archived",
                "attempts",
                "attemptsComplete",
                "baseCommit",
                "baseline",
                "calls",
                "change",
                "createdAt",
                "depth",
                "diffFixed",
                "diffReviews",
                "head",
                "help",
                "id",
                "kind",
                "knowledge",
                "models",
                "phase",
                "project",
                "pushed",
                "redrafted",
                "reproduction",
                "request",
                "result",
                "scoping",
                "skills",
                "specFeedback",
                "specReviews",
                "tokensAccepted",
            ],
        );
        assert_eq!(details_json["run"]["kind"], "change");
        assert_eq!(details_json["run"]["reproduction"], Value::Null);

        let list = commands::list_runs(&env.manager).await.unwrap();
        let list_json = serde_json::to_value(&list).unwrap();
        assert_keys(&list_json, &["items", "warnings"]);
        assert_keys(
            &list_json["items"][0],
            &[
                "createdAt",
                "depth",
                "id",
                "kind",
                "phase",
                "projectId",
                "request",
                "stopped",
                "taskCount",
                "title",
                "working",
            ],
        );
        assert_eq!(list_json["items"][0]["kind"], "change");
        assert_eq!(list_json["items"][0]["depth"], "quick");
        assert_eq!(list_json["items"][0]["projectId"], project_id.as_str());
        assert_eq!(list_json["items"][0]["taskCount"], 0);
        assert_eq!(list_json["items"][0]["stopped"], false);
        assert_eq!(list_json["items"][0]["title"], Value::Null);
        assert_eq!(list_json["items"][0]["working"], true);
        assert_eq!(list_json["warnings"], json!([]));

        let usage = commands::project_usage(&env.manager, &project_id)
            .await
            .unwrap();
        let usage_json = serde_json::to_value(&usage).unwrap();
        assert_keys(&usage_json, &["report", "warnings"]);
        assert_keys(
            &usage_json["report"],
            &["implementers", "mixedRuns", "models", "runs"],
        );

        let events = commands::run_events(&env.manager, &id, 0).await.unwrap();
        let events_json = serde_json::to_value(&events).unwrap();
        assert_keys(&events_json, &["events", "total"]);
        assert_keys(&events_json["events"][0], &["at", "kind", "message"]);

        let events_beyond = commands::run_events(&env.manager, &id, 9999).await.unwrap();
        let beyond_json = serde_json::to_value(&events_beyond).unwrap();
        assert_eq!(beyond_json["events"], json!([]));
        assert_eq!(beyond_json["total"], events_json["total"]);

        commands::pause_run(&env.manager, &id).await.unwrap();
        let paused = commands::get_run(&env.manager, &id).await.unwrap();
        let paused_json = serde_json::to_value(&paused).unwrap();
        assert_eq!(paused_json["working"], false);
        assert_eq!(paused_json["workingSince"], Value::Null);
        assert_eq!(paused_json["lastError"], Value::Null);
        commands::discard_run(&env.manager, &id).await.unwrap();

        env.runner.reply_json(
            "drafter",
            crate::test_support::draft_json(
                "mejora",
                "Mejora",
                vec![crate::test_support::task_json(
                    "Tarea",
                    "Hazla.",
                    &["src/app.js"],
                )],
            ),
        );
        env.push_happy_reviews();
        let id2 = commands::start_run(
            &env.manager,
            &project_id,
            "Otra",
            RunKind::Change,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        env.manager.wait_idle_for_test(&id2).await;
        let view = commands::approval_view(&env.manager, &id2).await.unwrap();
        let view_json = serde_json::to_value(&view).unwrap();
        assert_keys(
            &view_json,
            &["documents", "patch", "run", "specChanges", "tree"],
        );
        assert_eq!(view_json["patch"], Value::Null);
        assert_eq!(view_json["specChanges"], json!([]));
        assert_keys(&view_json["documents"][0], &["content", "path"]);

        let result_summary = json!({
            "files": [crate::test_support::changed_file("src/app.js")],
            "modifiedTests": [],
            "extendedTests": ["tests/app.test.js"],
            "checks": [],
            "reproductionChanged": true
        });
        assert_keys(
            &result_summary,
            &[
                "checks",
                "extendedTests",
                "files",
                "modifiedTests",
                "reproductionChanged",
            ],
        );
        assert_keys(
            &result_summary["files"][0],
            &["binary", "oldPath", "onlyAdditions", "path", "status"],
        );
        let summary: harness_core::ResultSummary = serde_json::from_value(result_summary).unwrap();
        assert_eq!(summary.extended_tests, vec!["tests/app.test.js"]);
        assert!(summary.reproduction_changed);
        let summary_json = serde_json::to_value(&summary).unwrap();
        assert_keys(
            &summary_json,
            &[
                "checks",
                "extendedTests",
                "files",
                "modifiedTests",
                "reproductionChanged",
            ],
        );
        assert_eq!(summary_json["reproductionChanged"], json!(true));

        let full_bug_run = json!({
            "id": "20261224-101112-b001",
            "createdAt": "2026-12-24T10:11:12Z",
            "request": "El botón no guarda",
            "kind": "bug",
            "project": {
                "repo": "/tmp/proyecto",
                "baseBranch": "main",
                "setup": [],
                "checks": [{"name": "tests", "command": "cargo test"}],
                "checkTimeoutSecs": 30
            },
            "models": {
                "drafter": {"cli": "claude", "model": "d"},
                "reviewer": {"cli": "claude", "model": "r"},
                "implementer": {"cli": "opencode", "model": "i"}
            },
            "phase": {"name": "awaitingResult"},
            "baseCommit": "aaa",
            "head": "bbb",
            "archived": false,
            "baseline": [{
                "name": "tests",
                "passed": true,
                "failedBefore": false,
                "timedOut": false,
                "outputTail": "ok",
                "durationMs": 12
            }],
            "change": {
                "id": "arreglo-boton",
                "title": "Arreglo botón",
                "skipSpecs": false,
                "openQuestions": [],
                "diagnosis": {
                    "expected": "Se espera guardar",
                    "observed": "No guarda",
                    "cause": "src/app.js:10"
                },
                "noReproductionReason": null,
                "tasks": [{
                    "title": "Arreglo",
                    "instructions": "Arregla.",
                    "files": ["src/app.js"],
                    "commit": "bbb",
                    "lastFailure": null,
                    "reproduces": ["tests"],
                    "mayEditReproduction": false
                }]
            },
            "specReviews": [],
            "diffReviews": [],
            "specFeedback": null,
            "redrafted": false,
            "diffFixed": false,
            "reproduction": {
                "checks": [{
                    "name": "tests",
                    "passed": false,
                    "failedBefore": false,
                    "timedOut": false,
                    "outputTail": "falla",
                    "durationMs": 12
                }],
                "commit": "ccc",
                "testFiles": ["tests/boton.test.js"],
                "files": ["src/app.js", "tests/boton.test.js"]
            },
            "result": {
                "files": [{
                    "path": "tests/boton.test.js",
                    "status": "added",
                    "oldPath": null,
                    "onlyAdditions": false,
                    "binary": false
                }],
                "modifiedTests": [],
                "extendedTests": [],
                "checks": [{
                    "name": "tests",
                    "passed": true,
                    "failedBefore": false,
                    "timedOut": false,
                    "outputTail": "ok",
                    "durationMs": 12
                }],
                "reproductionChanged": true
            },
            "calls": [],
            "help": null
        });
        let parsed_bug: harness_core::Run = serde_json::from_value(full_bug_run).unwrap();
        assert_eq!(parsed_bug.kind, RunKind::Bug);
        let reproduction = parsed_bug.reproduction.as_ref().unwrap();
        assert_eq!(reproduction.commit, "ccc");
        assert_eq!(reproduction.test_files, vec!["tests/boton.test.js"]);
        assert_eq!(
            reproduction.files,
            vec!["src/app.js", "tests/boton.test.js"]
        );
        assert_eq!(reproduction.checks[0].name, "tests");
        assert!(parsed_bug.result.as_ref().unwrap().reproduction_changed);
        let bug_json = serde_json::to_value(&parsed_bug).unwrap();
        assert_keys(
            &bug_json,
            &[
                "agents",
                "archived",
                "attempts",
                "attemptsComplete",
                "baseCommit",
                "baseline",
                "calls",
                "change",
                "createdAt",
                "depth",
                "diffFixed",
                "diffReviews",
                "head",
                "help",
                "id",
                "kind",
                "knowledge",
                "models",
                "phase",
                "project",
                "pushed",
                "redrafted",
                "reproduction",
                "request",
                "result",
                "scoping",
                "skills",
                "specFeedback",
                "specReviews",
                "tokensAccepted",
            ],
        );
        assert_eq!(bug_json["kind"], "bug");
        assert_keys(
            &bug_json["change"],
            &[
                "conflicts",
                "diagnosis",
                "id",
                "noReproductionReason",
                "openQuestions",
                "overview",
                "skipSpecs",
                "sources",
                "tasks",
                "title",
                "unverified",
            ],
        );
        assert_eq!(bug_json["change"]["unverified"], json!([]));
        assert_keys(
            &bug_json["change"]["diagnosis"],
            &["cause", "expected", "observed"],
        );
        assert_eq!(
            bug_json["change"]["diagnosis"],
            json!({
                "expected": "Se espera guardar",
                "observed": "No guarda",
                "cause": "src/app.js:10"
            })
        );
        assert!(bug_json["change"]
            .as_object()
            .unwrap()
            .contains_key("noReproductionReason"));
        assert_keys(
            &bug_json["change"]["tasks"][0],
            &[
                "commit",
                "files",
                "instructions",
                "lastFailure",
                "mayEditReproduction",
                "reproduces",
                "title",
            ],
        );
        assert_eq!(
            bug_json["change"]["tasks"][0]["reproduces"],
            json!(["tests"])
        );
        assert_eq!(
            bug_json["change"]["tasks"][0]["mayEditReproduction"],
            json!(false)
        );
        assert_keys(
            &bug_json["reproduction"],
            &["checks", "commit", "files", "testFiles"],
        );
        assert_keys(
            &bug_json["reproduction"]["checks"][0],
            &[
                "durationMs",
                "failedBefore",
                "name",
                "outputTail",
                "passed",
                "timedOut",
            ],
        );
        assert_eq!(
            bug_json["reproduction"]["checks"][0]["timedOut"],
            json!(false)
        );
        assert_keys(
            &bug_json["result"],
            &[
                "checks",
                "extendedTests",
                "files",
                "modifiedTests",
                "reproductionChanged",
            ],
        );
        assert_eq!(bug_json["result"]["reproductionChanged"], json!(true));

        let pick_none: Option<String> = None;
        assert_eq!(serde_json::to_value(pick_none).unwrap(), Value::Null);
        let pick_some = Some("/tmp/proyecto".to_owned());
        assert_eq!(serde_json::to_value(pick_some).unwrap(), "/tmp/proyecto");

        let list2 = commands::list_runs(&env.manager).await.unwrap();
        let list2_json = serde_json::to_value(&list2).unwrap();
        let item2 = list2_json["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == id2.as_str())
            .expect("ejecución en la lista");
        assert_eq!(item2["title"], "Mejora");
        assert_eq!(item2["taskCount"], 1);

        commands::discard_run(&env.manager, &id2).await.unwrap();
    }

    #[tokio::test]
    async fn recorrido_con_agentes_reales_falsos_y_error_de_agente() {
        let env = TestEnv::new();
        let added = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap();
        env.runner.reply_error(
            "drafter",
            AgentError::ModelUnavailable("sin cupo".to_owned()),
        );
        env.runner.reply_error(
            "drafter",
            AgentError::ModelUnavailable("sin cupo".to_owned()),
        );
        let id = commands::start_run(
            &env.manager,
            &added.project.id,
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
        let run = env.manager.store().load(&id).unwrap();
        assert_eq!(run.phase, Phase::NeedsHelp);
        assert_eq!(run.help.as_ref().unwrap().resume_phase, Phase::Drafting);
        let err = commands::retry_run(
            &env.manager,
            &id,
            Some(Models {
                drafter: harness_agents::ModelChoice {
                    cli: harness_agents::ExecCli::Claude,
                    model: "   ".to_owned(),
                    effort: None,
                },
                ..Models::default()
            }),
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(err.fields.unwrap().contains_key("models.drafter"));

        let err = commands::decide_run(
            &env.manager,
            &id,
            DecisionInput::RequestChanges {
                tree: "x".to_owned(),
                comment: " ".to_owned(),
                scope: crate::runs::ScopeInput::Code,
                skip_review: false,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
    }

    #[tokio::test]
    async fn proyecto_valida_esfuerzo_y_lo_serializa_cuando_esta_elegido() {
        let env = TestEnv::new();
        let added = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap();
        let mut project = added.project;

        project.models.drafter.effort = Some("no vale".to_owned());
        let err = commands::update_project(&env.manager, project.clone())
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert_eq!(
            err.fields.unwrap()["models.drafter"],
            "Elige otro esfuerzo."
        );

        project.models.drafter.effort = Some("high".to_owned());
        project.models.implementer.effort = Some("low".to_owned());
        project.models.escalation = Some(project.models.implementer.clone());
        let err = commands::update_project(&env.manager, project.clone())
            .await
            .unwrap_err();
        assert_eq!(
            err.fields.unwrap()["models.escalation"],
            "Elige un modelo distinto del que implementa, o el mismo con otro esfuerzo."
        );

        project.models.escalation.as_mut().unwrap().effort = Some("high".to_owned());
        let saved = commands::update_project(&env.manager, project)
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(&saved).unwrap()["models"]["implementer"]["effort"],
            json!("low")
        );
        assert_eq!(
            saved
                .models
                .escalation
                .as_ref()
                .and_then(|choice| choice.effort.as_deref()),
            Some("high")
        );
    }
}
