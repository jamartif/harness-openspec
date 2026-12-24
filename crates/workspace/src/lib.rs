//! Copia privada de un repositorio: creación, protección, commits y entrega.

mod git;
mod sanitize;
mod shield;
mod workspace;

pub use workspace::{
    inspect_source, ChangeStatus, ChangedFile, DiffSummary, SourceInfo, SourceRepo, Workspace,
    WorkspaceError,
};
