pub mod detect;
pub mod locate;
pub mod parse;
pub mod report;

pub use detect::detect_all;
pub use locate::{locate, SearchDirs};
pub use parse::{
    combine, copilot_session, parse_claude_session, parse_codex_session, parse_opencode_session,
    parse_version, AgentOutcome, SessionResult, VersionResult,
};
pub use report::{AgentId, AgentReport, Problem, Session};
