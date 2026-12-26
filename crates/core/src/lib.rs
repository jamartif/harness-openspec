//! Motor del flujo: estado, almacén, OpenSpec, comprobaciones y fases.

pub mod checks;
pub mod drift;
pub mod engine;
pub mod findings;
pub mod model;
pub mod openspec;
pub mod prompts;
pub mod pull_request;
pub mod spec_changes;
pub mod store;
pub mod suggest;
pub mod usage;

pub use checks::{failure_text, regressions, run_checks, run_command, CommandResult};
pub use drift::{
    parse_requirements, CapabilityDrift, Difference, DifferenceKind, DriftAction, DriftProgress,
    DriftReport, Evidence, Priority,
};
pub use engine::{Decision, Engine, NewRun, Scope, ScopeChoice};
pub use findings::{
    apply_follow_up, dismissed_findings, extended_tests, follow_up_schema, is_env_file,
    is_test_path, mark_dismissed_repeats, merge_findings, modified_tests, review_schema,
    validate_findings, PreviousAnswer, ReviewOutput,
};
pub use harness_knowledge::{Fragment, Unreadable, UnreadableReason};
pub use harness_skills::{
    discover, discover_agents, read, AgentTemplate, Origin, OriginKind, SkillDocument, SkillError,
    SkillInfo, SkillProblem, SkillRoots, SkillWarning, Snapshot,
};
pub use model::{
    is_valid_id, new_id, now_rfc3339, AgentKind, AgentOverride, Alternative, ApprovalView,
    AttemptRecord, CallRecord, Change, Check, CheckResult, CoreError, Correction, Depth, Diagnosis,
    Document, Event, EventKind, Feedback, Finding, FindingRef, Help, Knowledge, KnowledgeFragment,
    Models, Overview, Phase, ProjectConfig, PullInfo, Pushed, Reproduction, ResolvedFinding,
    ResultSummary, Review, ReviewKind, ReviewStage, Role, Run, RunAgent, RunKind, RunSkill,
    ScopeDecision, ScopeProposal, ScopeQuestion, Scoping, SourceUse, Task,
    DEFAULT_CHECK_TIMEOUT_SECS,
};
pub use openspec::{
    available_change_id, check_draft, draft_schema, normalize_files, write_draft, DraftCommands,
    DraftOutput, DraftReproduction, DraftRules, DraftSpec, DraftStage, DraftTask, OpenSpec,
    REPRODUCTION_TASK_TITLE,
};
pub use prompts::{
    draft, draft_bug, draft_bug_with_documents, draft_feedback_from_comment,
    draft_feedback_from_findings, draft_feedback_from_validation, draft_project,
    draft_with_documents, draft_with_scope, drift, format_approved_scope, format_base,
    format_checks, format_documents, format_files, format_scope_documents, implement,
    implement_failure, render, reproduce, reproduction_note, review, review_agent_diff,
    review_agent_diff_with_context, review_agent_spec, review_agent_spec_with_context,
    review_design_full, review_design_full_follow_up, review_design_full_with_context,
    review_reproduction, review_with_context, review_with_follow_up, scope,
    scope_feedback_from_comment, scope_project, search_documents,
};
pub use pull_request::pull_request_text;
pub use spec_changes::{check_delta_targets, spec_changes, SpecChange, SpecChangeKind};
pub use store::{RunLock, Store};
pub use suggest::{suggest, suggest_wants, Suggestion};
pub use usage::{usage_report, ImplementerUsage, ModelUsage, UsageReport};
