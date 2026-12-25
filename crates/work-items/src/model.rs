//! Modelo normalizado de tareas y bugs externos.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    AzureDevOps,
    Jira,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Self::AzureDevOps => "Azure DevOps",
            Self::Jira => "Jira",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SuggestedKind {
    Change,
    Bug,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItemSummary {
    pub id: u64,
    pub key: String,
    pub title: String,
    pub item_type: String,
    pub state: String,
    pub assigned_to: Option<String>,
    pub suggested_kind: SuggestedKind,
    pub web_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItemLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItemAttachment {
    pub name: String,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItem {
    pub provider: Provider,
    pub id: u64,
    pub key: String,
    pub title: String,
    pub item_type: String,
    pub state: String,
    pub assigned_to: Option<String>,
    pub suggested_kind: SuggestedKind,
    pub description: String,
    pub repro_steps: String,
    pub acceptance_criteria: String,
    pub tags: Vec<String>,
    pub web_url: String,
    pub links: Vec<WorkItemLink>,
    pub attachments: Vec<WorkItemAttachment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorkItemError {
    #[error("{0}")]
    InvalidTarget(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Keychain(String),
    #[error("{0}")]
    Network(String),
    #[error("La operación se canceló.")]
    Cancelled,
    #[error("{0}")]
    Other(String),
}

impl WorkItemError {
    /// Devuelve el error con cualquier aparición exacta de los secretos oculta.
    pub fn redacted(self, secrets: &[&str]) -> Self {
        let mut secrets: Vec<&str> = secrets
            .iter()
            .copied()
            .filter(|secret| !secret.is_empty())
            .collect();
        secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        let redact = |text: String| -> String {
            let mut result = text;
            for secret in &secrets {
                if result.contains(secret) {
                    result = result.replace(secret, "***");
                }
            }
            result
        };
        match self {
            Self::InvalidTarget(message) => Self::InvalidTarget(redact(message)),
            Self::Unauthorized(message) => Self::Unauthorized(redact(message)),
            Self::Forbidden(message) => Self::Forbidden(redact(message)),
            Self::NotFound(message) => Self::NotFound(redact(message)),
            Self::Keychain(message) => Self::Keychain(redact(message)),
            Self::Network(message) => Self::Network(redact(message)),
            Self::Cancelled => Self::Cancelled,
            Self::Other(message) => Self::Other(redact(message)),
        }
    }
}

/// Sugiere «Bug» para defectos o bugs y «Cambio» para el resto.
pub fn suggested_kind_for_type(item_type: &str) -> SuggestedKind {
    let normalized = item_type.trim().to_lowercase();
    match normalized.as_str() {
        "bug" | "defect" | "defecto" | "incidencia" | "error" => SuggestedKind::Bug,
        _ => SuggestedKind::Change,
    }
}

/// Prepara el texto de una petición a partir de una tarea normalizada.
pub fn format_as_request(item: &WorkItem) -> String {
    let mut blocks: Vec<String> = Vec::new();

    let item_type = item.item_type.trim();
    if item_type.is_empty() {
        blocks.push(format!("{}: {}", item.key, item.title));
    } else {
        blocks.push(format!("{} ({}): {}", item.key, item_type, item.title));
    }

    let description = item.description.trim();
    let repro_steps = item.repro_steps.trim();
    let acceptance_criteria = item.acceptance_criteria.trim();

    if !description.is_empty() {
        blocks.push(description.to_owned());
    }
    if !repro_steps.is_empty() && repro_steps != description {
        blocks.push(format!("Pasos para reproducir:\n{repro_steps}"));
    }
    if !acceptance_criteria.is_empty() {
        blocks.push(format!("Criterios de aceptación:\n{acceptance_criteria}"));
    }

    if !item.web_url.trim().is_empty() {
        blocks.push(format!(
            "Referencia en {}: {}",
            item.provider.label(),
            item.web_url.trim()
        ));
    }
    if !item.links.is_empty() {
        let mut lines = vec!["Enlaces relacionados:".to_owned()];
        for link in &item.links {
            let label = link.label.trim();
            if label.is_empty() {
                lines.push(format!("- {}", link.url));
            } else {
                lines.push(format!("- {label}: {}", link.url));
            }
        }
        blocks.push(lines.join("\n"));
    }
    if !item.attachments.is_empty() {
        let names = item
            .attachments
            .iter()
            .map(|attachment| attachment.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        blocks.push(format!("Adjuntos en la tarea (no descargados): {names}"));
    }

    blocks.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item() -> WorkItem {
        WorkItem {
            provider: Provider::AzureDevOps,
            id: 42,
            key: "#42".to_owned(),
            title: "Fallo al guardar".to_owned(),
            item_type: "Bug".to_owned(),
            state: "Active".to_owned(),
            assigned_to: Some("Ada".to_owned()),
            suggested_kind: SuggestedKind::Bug,
            description: "No guarda.".to_owned(),
            repro_steps: "1. Abrir\n2. Guardar".to_owned(),
            acceptance_criteria: "Guarda sin errores.".to_owned(),
            tags: vec!["app".to_owned()],
            web_url: "https://dev.azure.com/org/proj/_workitems/edit/42".to_owned(),
            links: vec![
                WorkItemLink {
                    label: "Documentación".to_owned(),
                    url: "https://example.com/doc".to_owned(),
                },
                WorkItemLink {
                    label: String::new(),
                    url: "https://example.com/plain".to_owned(),
                },
            ],
            attachments: vec![
                WorkItemAttachment {
                    name: "log.txt".to_owned(),
                    size_bytes: Some(10),
                },
                WorkItemAttachment {
                    name: "captura.png".to_owned(),
                    size_bytes: None,
                },
            ],
        }
    }

    #[test]
    fn serializa_el_modelo_en_camel_case_y_minusculas() {
        let item = sample_item();
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["provider"], "azuredevops");
        assert_eq!(json["key"], "#42");
        assert_eq!(json["itemType"], "Bug");
        assert_eq!(json["suggestedKind"], "bug");
        assert_eq!(json["webUrl"], item.web_url);
        assert_eq!(json["assignedTo"], "Ada");
        assert_eq!(json["reproSteps"], item.repro_steps);
        assert_eq!(json["acceptanceCriteria"], item.acceptance_criteria);
        assert!(json.get("provider").is_some());
        assert!(json.get("suggested_kind").is_none());
    }

    #[test]
    fn sugiere_bug_y_cambio_por_tipo() {
        for value in [
            "Bug",
            " bug ",
            "DEFECT",
            "Defecto",
            "incidencia",
            "Incidencia",
            "error",
            "Error",
        ] {
            assert_eq!(
                suggested_kind_for_type(value),
                SuggestedKind::Bug,
                "{value}"
            );
        }
        for value in ["Task", "User Story", "Feature", "", "Bugfix", "Historia"] {
            assert_eq!(
                suggested_kind_for_type(value),
                SuggestedKind::Change,
                "{value}"
            );
        }
    }

    #[test]
    fn formatea_una_peticion_completa() {
        let text = format_as_request(&sample_item());
        let expected = "#42 (Bug): Fallo al guardar\n\nNo guarda.\n\nPasos para reproducir:\n1. Abrir\n2. Guardar\n\nCriterios de aceptación:\nGuarda sin errores.\n\nReferencia en Azure DevOps: https://dev.azure.com/org/proj/_workitems/edit/42\n\nEnlaces relacionados:\n- Documentación: https://example.com/doc\n- https://example.com/plain\n\nAdjuntos en la tarea (no descargados): log.txt, captura.png";
        assert_eq!(text, expected);
    }

    #[test]
    fn formatea_una_peticion_de_jira_con_su_clave() {
        let mut item = sample_item();
        item.provider = Provider::Jira;
        item.key = "PROJ-12".to_owned();
        item.web_url = "https://equipo.atlassian.net/browse/PROJ-12".to_owned();
        let text = format_as_request(&item);
        assert!(
            text.starts_with("PROJ-12 (Bug): Fallo al guardar"),
            "{text}"
        );
        assert!(
            text.contains("Referencia en Jira: https://equipo.atlassian.net/browse/PROJ-12"),
            "{text}"
        );
        assert!(!text.contains("#42"), "{text}");
    }

    #[test]
    fn serializa_el_proveedor_jira_y_la_clave_resumida() {
        assert_eq!(
            serde_json::to_value(Provider::Jira).unwrap(),
            serde_json::json!("jira")
        );
        let summary = WorkItemSummary {
            id: 10042,
            key: "PROJ-12".to_owned(),
            title: "Resumen".to_owned(),
            item_type: "Error".to_owned(),
            state: "Abierta".to_owned(),
            assigned_to: None,
            suggested_kind: SuggestedKind::Bug,
            web_url: "https://equipo.atlassian.net/browse/PROJ-12".to_owned(),
        };
        let json = serde_json::to_value(&summary).unwrap();
        assert_eq!(json["id"], 10042);
        assert_eq!(json["key"], "PROJ-12");
    }

    #[test]
    fn formatea_sin_tipo_ni_repro_duplicado() {
        let mut item = sample_item();
        item.item_type = "  ".to_owned();
        item.repro_steps = item.description.clone();
        item.acceptance_criteria = String::new();
        item.web_url = String::new();
        item.links.clear();
        item.attachments.clear();
        assert_eq!(
            format_as_request(&item),
            "#42: Fallo al guardar\n\nNo guarda."
        );
    }

    #[test]
    fn redacta_los_secretos_de_cualquier_error() {
        let error = WorkItemError::Network("fallo con token-123 y abc".to_owned());
        let redacted = error.redacted(&["token-123", "abc"]);
        assert_eq!(redacted.to_string(), "fallo con *** y ***");
        assert_eq!(
            WorkItemError::Cancelled.redacted(&["x"]),
            WorkItemError::Cancelled
        );
    }
}
