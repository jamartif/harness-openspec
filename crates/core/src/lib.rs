//! Motor del flujo: estado, almacén, OpenSpec, comprobaciones y fases.

pub mod checks;
pub mod engine;
pub mod findings;
pub mod model;
pub mod openspec;
pub mod prompts;
pub mod store;

pub use checks::{failure_text, regressions, run_checks, run_command, CommandResult};
pub use engine::{Decision, Engine, NewRun, Scope};
pub use findings::{
    extended_tests, is_env_file, modified_tests, review_schema, validate_findings, ReviewOutput,
};
pub use model::{
    is_valid_id, new_id, now_rfc3339, ApprovalView, CallRecord, Change, Check, CheckResult,
    CoreError, Document, Event, EventKind, Feedback, Finding, Help, Models, Phase, ProjectConfig,
    ResultSummary, Review, ReviewKind, Role, Run, Task, DEFAULT_CHECK_TIMEOUT_SECS,
};
pub use openspec::{
    available_change_id, check_draft, draft_schema, normalize_files, write_draft, DraftOutput,
    DraftSpec, DraftTask, OpenSpec,
};
pub use prompts::{
    draft, draft_feedback_from_comment, draft_feedback_from_findings,
    draft_feedback_from_validation, format_checks, format_files, implement, implement_failure,
    render, review,
};
pub use store::{RunLock, Store};
