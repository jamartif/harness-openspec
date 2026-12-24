//! Llamadas a agentes: eventos, medición y registro de uso.

use std::path::PathBuf;
use std::time::Instant;

use harness_agents::{Access, AgentError, AgentReply, AgentRequest, ModelChoice, Usage};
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

fn call_event(label: &str, stage: &str, choice: &ModelChoice) -> String {
    format!("{label}: {stage} ({}, {})", choice.cli, choice.model)
}

fn unknown_usage() -> Usage {
    Usage {
        cost_usd: None,
        input_tokens: None,
        output_tokens: None,
        model: None,
    }
}

impl Engine {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn call_agent(
        &self,
        run_id: &str,
        label: &str,
        role: Role,
        choice: ModelChoice,
        access: Access,
        cwd: PathBuf,
        prompt: String,
        schema: Option<Value>,
        timeout: std::time::Duration,
        cancel: &CancellationToken,
    ) -> Result<AgentCall, CoreError> {
        let proc_dir = self.store.procs_dir(run_id)?;
        self.store.append_event(
            run_id,
            EventKind::Info,
            &call_event(label, "inicio", &choice),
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
        let started = Instant::now();
        let result = self.runner.run(request, cancel).await;
        let elapsed = started.elapsed();
        let measured_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);

        match result {
            Ok(reply) => {
                let record = CallRecord {
                    role,
                    choice: choice.clone(),
                    usage: reply.usage.clone(),
                    duration_ms: reply.duration_ms,
                    ok: true,
                };
                self.store.append_event(
                    run_id,
                    EventKind::Info,
                    &call_event(label, "fin", &choice),
                )?;
                Ok(AgentCall {
                    reply: CallReply::Reply(reply),
                    record,
                })
            }
            Err(err) => {
                let record = CallRecord {
                    role,
                    choice: choice.clone(),
                    usage: unknown_usage(),
                    duration_ms: measured_ms,
                    ok: false,
                };
                let stage = if err == AgentError::Cancelled {
                    "cancelado"
                } else {
                    "error"
                };
                self.store.append_event(
                    run_id,
                    EventKind::Info,
                    &call_event(label, stage, &choice),
                )?;
                let reply = if err == AgentError::Cancelled {
                    CallReply::Cancelled
                } else {
                    CallReply::Agent(err)
                };
                Ok(AgentCall { reply, record })
            }
        }
    }
}

/// Convierte un error de agente no cancelado en una pausa para pedir ayuda.
pub(super) fn agent_help(label: &str, err: &AgentError) -> PhaseError {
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
