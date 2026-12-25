//! Llamadas a agentes: eventos, medición y registro de uso.

use std::path::PathBuf;
use std::time::Instant;

use harness_agents::{Access, AgentError, AgentReply, AgentRequest, ModelChoice};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::model::{CallRecord, CoreError, EventKind, Role};

use super::{Engine, PhaseError};

/// Resultado de una llamada, separado del error de almacenamiento.
pub(super) enum CallReply {
    Reply(AgentReply),
    Cancelled,
    Agent(AgentError),
}

/// Resultado de una llamada con su registro para `Run.calls`.
pub(super) struct AgentCall {
    pub reply: CallReply,
    pub record: CallRecord,
}

/// Detalle de la elección para los eventos: sin esfuerzo, como antes.
pub(super) fn choice_text(choice: &ModelChoice) -> String {
    match &choice.effort {
        Some(effort) => format!("{}, {}, esfuerzo {effort}", choice.cli, choice.model),
        None => format!("{}, {}", choice.cli, choice.model),
    }
}

fn call_event(label: &str, stage: &str, choice: &ModelChoice, skill_names: &[String]) -> String {
    if stage == "inicio" && !skill_names.is_empty() {
        format!(
            "{label}: {stage} ({}, con skills: {})",
            choice_text(choice),
            skill_names.join(", ")
        )
    } else {
        format!("{label}: {stage} ({})", choice_text(choice))
    }
}

impl Engine {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn call_agent(
        &self,
        run_id: &str,
        label: &str,
        role: Role,
        agent: Option<&str>,
        choice: ModelChoice,
        access: Access,
        cwd: PathBuf,
        prompt: String,
        schema: Option<Value>,
        timeout: std::time::Duration,
        skill_names: &[String],
        cancel: &CancellationToken,
    ) -> Result<AgentCall, CoreError> {
        let proc_dir = self.store.procs_dir(run_id)?;
        self.store.append_event(
            run_id,
            EventKind::Info,
            &call_event(label, "inicio", &choice, skill_names),
        )?;

        let request = AgentRequest {
            choice: choice.clone(),
            access,
            cwd,
            prompt,
            schema,
            timeout,
            proc_dir: Some(proc_dir),
        };
        let (result, record) = self.measured_call(role, agent, request, cancel).await;
        let (stage, reply) = match result {
            Ok(reply) => ("fin", CallReply::Reply(reply)),
            Err(AgentError::Cancelled) => ("cancelado", CallReply::Cancelled),
            Err(err) => ("error", CallReply::Agent(err)),
        };
        self.store.append_event(
            run_id,
            EventKind::Info,
            &call_event(label, stage, &choice, &[]),
        )?;
        Ok(AgentCall { reply, record })
    }

    /// Llama al agente y devuelve su registro de uso, falle o no.
    pub(super) async fn measured_call(
        &self,
        role: Role,
        agent: Option<&str>,
        request: AgentRequest,
        cancel: &CancellationToken,
    ) -> (Result<AgentReply, AgentError>, CallRecord) {
        let choice = request.choice.clone();
        let started = Instant::now();
        let result = self.runner.run_with_usage(request, cancel).await;
        let elapsed = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (result, usage, duration_ms, ok) = match result {
            Ok(reply) => {
                let usage = reply.usage.clone();
                let duration_ms = reply.duration_ms;
                (Ok(reply), usage, duration_ms, true)
            }
            Err(failed) => (
                Err(failed.error),
                failed.usage,
                failed.duration_ms.unwrap_or_else(elapsed),
                false,
            ),
        };
        let record = CallRecord {
            role,
            agent: agent.map(str::to_owned),
            choice,
            usage,
            duration_ms,
            ok,
        };
        (result, record)
    }
}

/// Convierte un error de agente no cancelado en una pausa para pedir ayuda.
pub(super) fn agent_help(label: &str, err: &AgentError) -> PhaseError {
    match role_help(label, err) {
        // Con agentes propios hay varios modelos en juego: el motivo dice cuál falló.
        PhaseError::Help { reason, detail }
            if label.starts_with("Agente «") && !reason.starts_with(label) =>
        {
            PhaseError::help(format!("{label}: {reason}"), detail)
        }
        other => other,
    }
}

fn role_help(label: &str, err: &AgentError) -> PhaseError {
    match err {
        AgentError::NotInstalled => PhaseError::help(
            "La CLI del agente no está instalada",
            "no se encontró el ejecutable del agente en las carpetas de búsqueda",
        ),
        AgentError::ModelUnavailable(message) => {
            PhaseError::help("El modelo no está disponible", message.clone())
        }
        AgentError::Timeout => PhaseError::help(
            "El agente agotó el tiempo límite",
            "la llamada al agente superó el tiempo máximo permitido",
        ),
        AgentError::Cancelled => PhaseError::Cancelled,
        AgentError::Failed(message) => PhaseError::help(format!("{label} falló"), message.clone()),
        AgentError::InvalidReply(message) => PhaseError::help(
            format!("{label} devolvió una respuesta no válida"),
            message.clone(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_motivo_nombra_al_agente_propio_y_no_cambia_para_los_de_serie() {
        let reason = |label: &str, err: AgentError| match agent_help(label, &err) {
            PhaseError::Help { reason, .. } => reason,
            _ => String::new(),
        };
        let unavailable = || AgentError::ModelUnavailable("x".to_owned());
        assert_eq!(
            reason("Agente «Seguridad»", unavailable()),
            "Agente «Seguridad»: El modelo no está disponible"
        );
        assert_eq!(
            reason("Agente «Seguridad»", AgentError::Failed("x".to_owned())),
            "Agente «Seguridad» falló"
        );
        assert_eq!(
            reason("Revisor de diseño", unavailable()),
            "El modelo no está disponible"
        );
    }
}
