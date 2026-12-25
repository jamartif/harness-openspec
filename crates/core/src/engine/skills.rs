//! Instantáneas de skills de una ejecución y selección por función.

use std::collections::BTreeMap;

use harness_skills::Snapshot;

use crate::model::{Role, Run, RunSkill};
use crate::store::Store;

use super::{PhaseError, PhaseResult};

pub(super) const HELP_REASON: &str = "No se han podido leer las skills de esta ejecución";

/// Lee `skills.json` y comprueba que contiene las copias que la ejecución usa.
pub(super) fn load(store: &Store, run: &Run) -> PhaseResult<BTreeMap<String, Snapshot>> {
    if run.skills.is_empty() {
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
