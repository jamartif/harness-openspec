//! Copia privada de un repositorio: creación, protección, commits y entrega.

mod git;
mod sanitize;
mod shield;
mod source;
mod workspace;

pub use source::{source_files, SourceTree};
pub use workspace::{
    branch_commit, inspect_source, ChangeStatus, ChangedFile, DiffSummary, SourceInfo, SourceRepo,
    Workspace, WorkspaceError,
};
