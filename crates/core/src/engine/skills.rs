//! Instantáneas de skills de una ejecución y selección por función.

use std::collections::BTreeMap;

use harness_skills::Snapshot;

use crate::model::{Role, Run, RunAgent, RunSkill};
use crate::store::Store;

use super::{PhaseError, PhaseResult};

pub(super) const HELP_REASON: &str =
    "No se han podido leer las skills y los agentes de esta ejecución";

/// Lee `skills.json` y comprueba que contiene las copias que usan la ejecución
/// y sus agentes.
pub(super) fn load(store: &Store, run: &Run) -> PhaseResult<BTreeMap<String, Snapshot>> {
    if run.skills.is_empty() && run.agents.is_empty() {
        return Ok(BTreeMap::new());
    }
    let snapshots = store
        .load_skills(&run.id)
        .map_err(|err| PhaseError::help(HELP_REASON, err.to_string()))?;
    for (hash, snapshot) in &snapshots {
        if snapshot.hash() != *hash {
            return Err(PhaseError::help(
                HELP_REASON,
                format!("la copia guardada con hash {hash} no coincide con su contenido"),
            ));
        }
    }
    for skill in &run.skills {
        if !snapshots.contains_key(&skill.hash) {
            return Err(PhaseError::help(
                HELP_REASON,
                format!("falta la copia guardada de «{}»", skill.name),
            ));
        }
    }
    for agent in &run.agents {
        if !snapshots.contains_key(&agent.hash) {
            return Err(PhaseError::help(
                HELP_REASON,
                format!("falta la copia guardada de «{}»", agent.name),
            ));
        }
    }
    Ok(snapshots)
}

/// Skills de la ejecución que incluyen la función indicada.
pub(super) fn for_role<'a>(
    run: &'a Run,
    snapshots: &'a BTreeMap<String, Snapshot>,
    role: Role,
) -> PhaseResult<Vec<(&'a RunSkill, &'a Snapshot)>> {
    let mut selected = Vec::new();
    for skill in &run.skills {
        if !skill.roles.contains(&role) {
            continue;
        }
        let Some(snapshot) = snapshots.get(&skill.hash) else {
            return Err(PhaseError::help(
                HELP_REASON,
                format!("falta la copia guardada de «{}»", skill.name),
            ));
        };
        selected.push((skill, snapshot));
    }
    Ok(selected)
}

/// Skills de la ejecución elegidas por un agente propio, en el orden de la ejecución.
pub(super) fn for_agent<'a>(
    run: &'a Run,
    snapshots: &'a BTreeMap<String, Snapshot>,
    agent: &RunAgent,
) -> PhaseResult<Vec<(&'a RunSkill, &'a Snapshot)>> {
    let mut selected = Vec::new();
    for skill in &run.skills {
        if !agent.skills.contains(&skill.id) {
            continue;
        }
        let Some(snapshot) = snapshots.get(&skill.hash) else {
            return Err(PhaseError::help(
                HELP_REASON,
                format!("falta la copia guardada de «{}»", skill.name),
            ));
        };
        selected.push((skill, snapshot));
    }
    Ok(selected)
}

/// Instantánea de las instrucciones de un agente.
pub(super) fn agent_snapshot<'a>(
    snapshots: &'a BTreeMap<String, Snapshot>,
    agent: &RunAgent,
) -> PhaseResult<&'a Snapshot> {
    snapshots.get(&agent.hash).ok_or_else(|| {
        PhaseError::help(
            HELP_REASON,
            format!("falta la copia guardada de «{}»", agent.name),
        )
    })
}

/// Añade el bloque del agente y, al final, el de sus skills elegidas.
pub(super) fn apply_agent(
    prompt: String,
    run: &Run,
    snapshots: &BTreeMap<String, Snapshot>,
    agent: &RunAgent,
) -> PhaseResult<(String, Vec<String>)> {
    let snapshot = agent_snapshot(snapshots, agent)?;
    let prompt = crate::prompts::append_agent_block(prompt, &agent.name, &snapshot.instructions)
        .map_err(|err| {
            PhaseError::help(
                "No se pudo preparar el encargo con el agente",
                err.to_string(),
            )
        })?;
    let selected = for_agent(run, snapshots, agent)?;
    let names = event_names(&selected);
    let prompt = apply(prompt, &selected)?;
    Ok((prompt, names))
}

/// Añade el bloque de skills al encargo ya montado.
pub(super) fn apply(prompt: String, selected: &[(&RunSkill, &Snapshot)]) -> PhaseResult<String> {
    crate::prompts::append_skill_block(prompt, selected).map_err(|err| {
        PhaseError::help(
            "No se pudo preparar el encargo con las skills",
            err.to_string(),
        )
    })
}

/// Nombres que van al evento de inicio, sin saltos de línea.
pub(super) fn event_names(selected: &[(&RunSkill, &Snapshot)]) -> Vec<String> {
    selected
        .iter()
        .map(|(skill, _)| {
            skill
                .name
                .chars()
                .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
                .collect()
        })
        .collect()
}
