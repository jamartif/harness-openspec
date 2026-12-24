use serde::{Deserialize, Serialize};

/// Identificador de cada agente, en el orden del contrato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentId {
    Claude,
    Codex,
    Copilot,
    OpenCode,
}

impl AgentId {
    /// Los cuatro agentes en el orden del contrato.
    pub const ALL: [AgentId; 4] = [
        AgentId::Claude,
        AgentId::Codex,
        AgentId::Copilot,
        AgentId::OpenCode,
    ];

    /// Nombre visible en la interfaz.
    pub const fn name(self) -> &'static str {
        match self {
            AgentId::Claude => "Claude",
            AgentId::Codex => "Codex",
            AgentId::Copilot => "GitHub Copilot",
            AgentId::OpenCode => "OpenCode",
        }
    }

    /// Nombre del programa que se busca en las carpetas.
    pub const fn program(self) -> &'static str {
        match self {
            AgentId::Claude => "claude",
            AgentId::Codex => "codex",
            AgentId::Copilot => "copilot",
            AgentId::OpenCode => "opencode",
        }
    }
}

/// Estado de sesión que declara la CLI, si lo declara.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Session {
    SignedIn,
    SignedOut,
    Unknown,
}

/// Motivo por el que una consulta no produjo un resultado utilizable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    Timeout,
    Failed,
    UnrecognizedOutput,
}

/// Resultado de un agente, sin texto libre procedente de la CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentReport {
    pub id: AgentId,
    pub name: String,
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub session: Session,
    pub problem: Option<Problem>,
}

impl AgentReport {
    /// Agente no encontrado: sin ruta, versión, sesión ni problema.
    pub fn not_installed(id: AgentId) -> Self {
        Self {
            id,
            name: id.name().to_owned(),
            installed: false,
            path: None,
            version: None,
            session: Session::Unknown,
            problem: None,
        }
    }

    /// Agente encontrado con el resultado de sus consultas.
    pub fn installed(
        id: AgentId,
        path: String,
        version: Option<String>,
        session: Session,
        problem: Option<Problem>,
    ) -> Self {
        Self {
            id,
            name: id.name().to_owned(),
            installed: true,
            path: Some(path),
            version,
            session,
            problem,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_nombres_y_programas_en_el_orden_del_contrato() {
        let ids: Vec<String> = AgentId::ALL
            .iter()
            .map(|id| {
                serde_json::to_value(id)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(ids, ["claude", "codex", "copilot", "opencode"]);

        let filas: Vec<(AgentId, &str, &str)> = AgentId::ALL
            .iter()
            .map(|id| (*id, id.name(), id.program()))
            .collect();
        assert_eq!(
            filas,
            [
                (AgentId::Claude, "Claude", "claude"),
                (AgentId::Codex, "Codex", "codex"),
                (AgentId::Copilot, "GitHub Copilot", "copilot"),
                (AgentId::OpenCode, "OpenCode", "opencode"),
            ]
        );
    }

    #[test]
    fn json_del_agente_no_instalado_coincide_con_el_contrato() {
        let report = AgentReport::not_installed(AgentId::Claude);
        assert_eq!(
            serde_json::to_value(&report).unwrap(),
            json!({
                "id": "claude",
                "name": "Claude",
                "installed": false,
                "path": null,
                "version": null,
                "session": "unknown",
                "problem": null
            })
        );
    }

    #[test]
    fn json_completo_de_un_agente_instalado_coincide_con_el_contrato() {
        let report = AgentReport::installed(
            AgentId::Codex,
            "/Users/prueba/.local/bin/codex".to_owned(),
            Some("0.179.0".to_owned()),
            Session::SignedIn,
            Some(Problem::UnrecognizedOutput),
        );
        assert_eq!(
            serde_json::to_value(&report).unwrap(),
            json!({
                "id": "codex",
                "name": "Codex",
                "installed": true,
                "path": "/Users/prueba/.local/bin/codex",
                "version": "0.179.0",
                "session": "signedIn",
                "problem": "unrecognizedOutput"
            })
        );
    }

    #[test]
    fn todos_los_enumerados_se_serializan_como_el_contrato() {
        let sesiones = [
            (Session::SignedIn, json!("signedIn")),
            (Session::SignedOut, json!("signedOut")),
            (Session::Unknown, json!("unknown")),
        ];
        for (sesion, esperado) in sesiones {
            assert_eq!(serde_json::to_value(sesion).unwrap(), esperado);
        }

        let problemas = [
            (Problem::Timeout, json!("timeout")),
            (Problem::Failed, json!("failed")),
            (Problem::UnrecognizedOutput, json!("unrecognizedOutput")),
        ];
        for (problema, esperado) in problemas {
            assert_eq!(serde_json::to_value(problema).unwrap(), esperado);
        }
    }

    #[test]
    fn lista_de_los_cuatro_agentes_conserva_el_orden() {
        let reports: Vec<AgentReport> = AgentId::ALL
            .iter()
            .map(|id| AgentReport::not_installed(*id))
            .collect();
        assert_eq!(
            serde_json::to_value(&reports).unwrap(),
            json!([
                {
                    "id": "claude",
                    "name": "Claude",
                    "installed": false,
                    "path": null,
                    "version": null,
                    "session": "unknown",
                    "problem": null
                },
                {
                    "id": "codex",
                    "name": "Codex",
                    "installed": false,
                    "path": null,
                    "version": null,
                    "session": "unknown",
                    "problem": null
                },
                {
                    "id": "copilot",
                    "name": "GitHub Copilot",
                    "installed": false,
                    "path": null,
                    "version": null,
                    "session": "unknown",
                    "problem": null
                },
                {
                    "id": "opencode",
                    "name": "OpenCode",
                    "installed": false,
                    "path": null,
                    "version": null,
                    "session": "unknown",
                    "problem": null
                }
            ])
        );
    }
}
