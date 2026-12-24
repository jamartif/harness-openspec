//! Motor del flujo: estado, almacén, OpenSpec, comprobaciones y fases.

pub mod checks;
pub mod engine;
pub mod findings;
pub mod model;
pub mod openspec;
pub mod prompts;
pub mod store;
pub mod suggest;
pub mod usage;

pub use checks::{failure_text, regressions, run_checks, run_command, CommandResult};
pub use engine::{Decision, Engine, NewRun, Scope};
pub use findings::{
    extended_tests, is_env_file, is_test_path, modified_tests, review_schema, validate_findings,
    ReviewOutput,
};
pub use harness_knowledge::{Fragment, Unreadable, UnreadableReason};
pub use model::{
    is_valid_id, new_id, now_rfc3339, ApprovalView, AttemptRecord, CallRecord, Change, Check,
    CheckResult, CoreError, Diagnosis, Document, Event, EventKind, Feedback, Finding, Help,
    Knowledge, KnowledgeFragment, Models, Overview, Phase, ProjectConfig, Reproduction,
    ResultSummary, Review, ReviewKind, Role, Run, RunKind, SourceUse, Task,
    DEFAULT_CHECK_TIMEOUT_SECS,
};
pub use openspec::{
    available_change_id, check_draft, draft_schema, normalize_files, write_draft, DraftOutput,
    DraftReproduction, DraftRules, DraftSpec, DraftStage, DraftTask, OpenSpec,
    REPRODUCTION_TASK_TITLE,
};
pub use prompts::{
    draft, draft_bug, draft_bug_with_documents, draft_feedback_from_comment,
    draft_feedback_from_findings, draft_feedback_from_validation, draft_with_documents,
    format_checks, format_documents, format_files, implement, implement_failure, render, reproduce,
    reproduction_note, review, review_reproduction, search_documents,
};
pub use store::{RunLock, Store};
pub use suggest::{suggest, suggest_wants, Suggestion};
pub use usage::{usage_report, ImplementerUsage, ModelUsage, UsageReport};
