pub mod detect;
pub mod exec;
pub mod locate;
pub mod models;
pub mod parse;
pub mod report;

pub use detect::detect_all;
pub use exec::{
    valid_effort, Access, AgentCallError, AgentError, AgentReply, AgentRequest, AgentRunner,
    CliAgentRunner, ExecCli, ModelChoice, Usage,
};
pub use locate::{locate, SearchDirs};
pub use models::{list_models, CliModels, ModelOption, ModelsProblem};
pub use parse::{
    combine, copilot_session, parse_claude_session, parse_codex_session, parse_opencode_session,
    parse_version, AgentOutcome, SessionResult, VersionResult,
};
pub use report::{AgentId, AgentReport, Problem, Session};
