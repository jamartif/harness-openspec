//! Copia privada de un repositorio: creación, protección, commits y entrega.

mod git;
mod github;
mod hosting;
mod new_repo;
mod push;
mod sanitize;
mod shield;
mod source;
mod workspace;

pub use github::{
    create_github_repo, create_pull, failed_check_logs, find_pull, github_repo, pull_comments,
    FailedCheck, GhCli, GhError, GhReason, GitHubRepo, NewPull, PullChecks, PullComment,
    PullCommentKind, PullComments, PullReply, PullRequest, PullReview, PullState,
};
pub use hosting::{web_links, WebLinks};
pub use new_repo::{create_repo_folder, NewRepoError};
pub use push::{
    list_remotes, push_base_if_empty, push_branch, strip_credentials, PushError, PushReason, Remote,
};
pub use source::{source_files, SourceTree};
pub use workspace::{
    branch_commit, inspect_source, ChangeStatus, ChangedFile, DiffSummary, SourceInfo, SourceRepo,
    Workspace, WorkspaceError,
};
