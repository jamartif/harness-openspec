//! Motor del flujo: estado, almacén, OpenSpec, comprobaciones y fases.

pub mod model;
pub mod prompts;
pub mod store;

pub use model::{
    is_valid_id, new_id, now_rfc3339, CallRecord, Change, Check, CheckResult, CoreError, Event,
    EventKind, Feedback, Finding, Help, Models, Phase, ProjectConfig, ResultSummary, Review,
    ReviewKind, Role, Run, Task, DEFAULT_CHECK_TIMEOUT_SECS,
};
pub use prompts::{
    draft, draft_feedback_from_comment, draft_feedback_from_findings,
    draft_feedback_from_validation, format_checks, format_files, implement, implement_failure,
    render, review,
};
pub use store::{RunLock, Store};
