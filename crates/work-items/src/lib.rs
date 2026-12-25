//! Tareas y bugs externos normalizados para convertirlos en peticiones.
//!
//! Empieza por Azure DevOps en modo solo lectura: direcciones y remotos,
//! cliente REST 7.1 y conversión de HTML, sin exponer nunca el token.

pub mod azure;
pub mod html;
pub mod keychain;
pub mod model;

pub use azure::{
    parse_azure_target, parse_work_item_query_id, redact_secret, suggest_azure_from_remote,
    AzureClient, AzureTarget,
};
pub use html::html_to_text;
pub use keychain::{KeychainSecretStore, MemorySecretStore, SecretStore, DEFAULT_AZURE_SERVICE};
pub use model::{
    format_as_request, suggested_kind_for_type, Provider, SuggestedKind, WorkItem,
    WorkItemAttachment, WorkItemError, WorkItemLink, WorkItemSummary,
};
