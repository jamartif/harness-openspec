//! Errores de los comandos, con la forma `{code, message, fields?}` que espera la interfaz.

use std::collections::BTreeMap;

use harness_core::{is_valid_id, CoreError};
use harness_workspace::WorkspaceError;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    Busy,
    Stale,
    WrongPhase,
    NotFound,
    Invalid,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<BTreeMap<String, String>>,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            fields: None,
        }
    }

    pub fn other(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Other, message)
    }

    pub fn busy(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Busy, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn wrong_phase(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::WrongPhase, message)
    }

    pub fn stale(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Stale, message)
    }

    pub fn invalid(message: impl Into<String>, fields: BTreeMap<String, String>) -> Self {
        Self {
            code: ErrorCode::Invalid,
            message: message.into(),
            fields: if fields.is_empty() {
                None
            } else {
                Some(fields)
            },
        }
    }

    pub fn invalid_simple(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Invalid, message)
    }

    pub fn from_workspace(err: &WorkspaceError) -> Self {
        match err {
            WorkspaceError::NotARepository(path) => Self::other(format!(
                "La carpeta no es un repositorio git: {}.",
                path.display()
            )),
            WorkspaceError::NoCommits => Self::other("El repositorio no tiene ningún commit."),
            WorkspaceError::BranchNotFound(branch) => {
                Self::other(format!("No existe la rama «{branch}»."))
            }
            WorkspaceError::BranchExists(branch) => {
                Self::other(format!("La rama «{branch}» ya existe con otro contenido."))
            }
            WorkspaceError::Git(detail) => {
                Self::other(format!("Git no pudo completar la operación: {detail}."))
            }
            WorkspaceError::Io(err) => {
                Self::other(format!("No se pudo acceder a los archivos: {err}."))
            }
            WorkspaceError::Cancelled => Self::other("La operación se canceló."),
        }
    }
}

impl From<CoreError> for AppError {
    fn from(err: CoreError) -> Self {
        match err {
            CoreError::Busy => Self::busy(
                "Hay otra operación en marcha sobre este proyecto. Espera a que termine o ponla en pausa.",
            ),
            CoreError::StaleApproval => Self::new(
                ErrorCode::Stale,
                "El contenido ha cambiado desde que se cargó. Revísalo de nuevo y decide otra vez.",
            ),
            CoreError::WrongPhase => Self::wrong_phase(
                "Esta acción no se puede hacer en el estado actual de la ejecución.",
            ),
            CoreError::NotFound(detail) => {
                if is_valid_id(&detail) {
                    Self::not_found("No se encontró la ejecución indicada.")
                } else if detail.is_empty() {
                    Self::not_found("No se encontró lo solicitado.")
                } else {
                    Self::not_found(format!("No se encontró un dato necesario: {detail}."))
                }
            }
            CoreError::Cancelled => Self::other("La operación se canceló."),
            CoreError::Workspace(err) => Self::from_workspace(&err),
            CoreError::Agent(err) => {
                Self::other(format!("El agente no pudo completar la tarea: {err}."))
            }
            CoreError::OpenSpec(detail) => {
                Self::other(format!("OpenSpec no pudo completar la operación: {detail}."))
            }
            CoreError::Io(err) => {
                Self::other(format!("No se pudo acceder a los archivos de la aplicación: {err}."))
            }
            CoreError::Json(err) => Self::other(format!(
                "Los datos guardados no tienen un formato válido: {err}."
            )),
            CoreError::NoSpecs => Self::other("El proyecto no tiene especificaciones."),
            CoreError::DriftFailed(message) => Self::other(message),
        }
    }
}

impl From<WorkspaceError> for AppError {
    fn from(err: WorkspaceError) -> Self {
        Self::from_workspace(&err)
    }
}
