//! Tareas y bugs externos normalizados para convertirlos en peticiones.
//!
//! Lee Azure DevOps y Jira Cloud en modo solo lectura, sin exponer nunca el
//! token.

pub mod azure;
pub mod html;
mod http;
pub mod jira;
pub mod keychain;
pub mod model;

#[cfg(test)]
mod test_support;

pub use azure::{
    parse_azure_target, parse_work_item_query_id, redact_secret, suggest_azure_from_remote,
    AzureClient, AzureTarget,
};
pub use html::html_to_text;
pub use jira::{parse_jira_url, JiraClient, JiraTarget};
pub use keychain::{
    KeychainSecretStore, MemorySecretStore, SecretStore, DEFAULT_AZURE_SERVICE,
    DEFAULT_JIRA_SERVICE,
};
pub use model::{
    format_as_request, suggested_kind_for_type, Provider, SuggestedKind, WorkItem,
    WorkItemAttachment, WorkItemError, WorkItemLink, WorkItemSummary,
};
