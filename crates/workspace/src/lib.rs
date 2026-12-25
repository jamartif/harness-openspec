//! Copia privada de un repositorio: creación, protección, commits y entrega.

mod git;
mod github;
mod hosting;
mod push;
mod sanitize;
mod shield;
mod source;
mod workspace;

pub use github::{
    create_pull, failed_check_logs, find_pull, github_repo, pull_comments, FailedCheck, GhCli,
    GhError, GhReason, GitHubRepo, NewPull, PullChecks, PullComment, PullCommentKind, PullComments,
    PullReply, PullRequest, PullReview, PullState,
};
pub use hosting::{web_links, WebLinks};
pub use push::{list_remotes, push_branch, strip_credentials, PushError, PushReason, Remote};
pub use source::{source_files, SourceTree};
pub use workspace::{
    branch_commit, inspect_source, ChangeStatus, ChangedFile, DiffSummary, SourceInfo, SourceRepo,
    Workspace, WorkspaceError,
};
