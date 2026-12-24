//! Informe de las diferencias entre las especificaciones y el código.

use harness_agents::ModelChoice;
use serde::{Deserialize, Serialize};

use crate::model::CallRecord;

/// Último informe de un proyecto, tal como se guarda en `report.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftReport {
    pub created_at: String,
    pub branch: String,
    pub commit: String,
    pub choice: ModelChoice,
    /// En orden alfabético.
    pub capabilities: Vec<CapabilityDrift>,
    pub calls: Vec<CallRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityDrift {
    pub name: String,
    pub requirements: usize,
    /// Motivo por el que no se pudo comprobar.
    pub error: Option<String>,
    /// De mayor a menor prioridad.
    pub differences: Vec<Difference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Difference {
    /// Nombre exacto de un `### Requirement:`.
    pub requirement: String,
    pub kind: DifferenceKind,
    pub priority: Priority,
    pub summary: String,
    /// Vacío en `missing`; nunca en `deviation`.
    pub evidence: Vec<Evidence>,
    pub action: DriftAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DifferenceKind {
    Missing,
    Deviation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DriftAction {
    Code,
    Spec,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Evidence {
    pub path: String,
    pub quote: String,
}

/// Capacidades con requisitos comprobadas hasta ahora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriftProgress {
    pub done: usize,
    pub total: usize,
}

/// Nombres de los `### Requirement: ` que no están en un bloque de código.
pub fn parse_requirements(spec: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut fence: Option<&str> = None;
    for line in spec.lines() {
        let trimmed = line.trim_start();
        if let Some(open) = fence {
            if trimmed.starts_with(open) {
                fence = None;
            }
            continue;
        }
        if let Some(mark) = ["```", "~~~"]
            .into_iter()
            .find(|mark| trimmed.starts_with(mark))
        {
            fence = Some(mark);
        } else if let Some(name) = line.strip_prefix("### Requirement: ") {
            names.push(name.trim().to_owned());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requisitos_fuera_de_bloques_de_codigo() {
        let spec = "## ADDED Requirements\n\n### Requirement: Uno\n```md\n### Requirement: Ejemplo\n```\n~~~\n### Requirement: Otro\n~~~\n### Requirement: Dos  \r\n#### Scenario: Tres\n";
        assert_eq!(parse_requirements(spec), ["Uno", "Dos"]);
    }
}
