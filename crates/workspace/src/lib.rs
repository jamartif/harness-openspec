//! Copia privada de un repositorio: creación, protección, commits y entrega.

mod git;
mod sanitize;
mod shield;
mod workspace;

pub use workspace::{
    ChangeStatus, ChangedFile, DiffSummary, SourceInfo, Workspace, WorkspaceError,
};
