//! Agentes propios del proyecto: definiciones, validación y elección para ejecutar.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use harness_agents::ModelChoice;
use harness_core::{
    discover_agents, new_id, AgentKind, AgentOverride, AgentTemplate, Origin, OriginKind,
    ReviewStage, RunAgent, SkillRoots, Snapshot,
};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::projects::{normalize_choice, Project, ProjectStore};
use crate::skills::MAX_ROLE_CHARS;

const MAX_AGENTS: usize = 10;
const MAX_NAME_CHARS: usize = 60;
const MAX_INSTRUCTIONS_CHARS: usize = 20_000;
const MAX_PATHS: usize = 30;
const MAX_PATH_CHARS: usize = 200;
const PATHS_ERROR: &str = "Usa rutas dentro del proyecto, como ui/ o *.svelte.";

/// Agente propio guardado en un proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectAgent {
    pub id: String,
    pub name: String,
    pub instructions: String,
    pub kind: AgentKind,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub stages: Vec<ReviewStage>,
    #[serde(default)]
    pub choice: Option<ModelChoice>,
    #[serde(default)]
    pub skills: Vec<String>,
}

/// Agente tal como llega del formulario; sin `id` es nuevo.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInput {
    pub id: Option<String>,
    pub name: String,
    pub instructions: String,
    pub kind: AgentKind,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub stages: Vec<ReviewStage>,
    #[serde(default)]
    pub choice: Option<ModelChoice>,
    #[serde(default)]
    pub skills: Vec<String>,
}

fn invalid_path(path: &str) -> bool {
    path.starts_with('/')
        || path.starts_with('~')
        || path.contains('\\')
        || path.chars().any(char::is_control)
        || path.split('/').any(|part| part == "..")
        || path.chars().count() > MAX_PATH_CHARS
}

fn normalize_paths(raw: &[String], fields: &mut BTreeMap<String, String>) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for path in raw {
        let path = path.trim();
        if path.is_empty() || paths.iter().any(|seen| seen == path) {
            continue;
        }
        paths.push(path.to_owned());
    }
    if paths.len() > MAX_PATHS || paths.iter().any(|path| invalid_path(path)) {
        fields.insert("paths".to_owned(), PATHS_ERROR.to_owned());
    }
    paths
}

/// Valida y normaliza el agente con el proyecto releído dentro del bloqueo.
fn normalize(project: &Project, input: AgentInput) -> Result<ProjectAgent, AppError> {
    let mut fields = BTreeMap::new();
    let mut error = |field: &str, message: &str| {
        fields.insert(field.to_owned(), message.to_owned());
    };

    let name = input.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        error("name", "Escribe un nombre.");
    } else if name.chars().count() > MAX_NAME_CHARS {
        error("name", "El nombre es demasiado largo.");
    } else if project.agents.iter().any(|agent| {
        Some(&agent.id) != input.id.as_ref() && agent.name.to_lowercase() == name.to_lowercase()
    }) {
        error("name", "Ya hay un agente con ese nombre.");
    }

    let instructions = input.instructions.trim().to_owned();
    if instructions.is_empty() {
        error("instructions", "Escribe sus instrucciones.");
    } else if instructions.chars().count() > MAX_INSTRUCTIONS_CHARS {
        error("instructions", "Las instrucciones son demasiado largas.");
    }

    let (paths, stages) = match input.kind {
        AgentKind::Implementer => (normalize_paths(&input.paths, &mut fields), Vec::new()),
        AgentKind::Reviewer => {
            let stages: Vec<ReviewStage> = [ReviewStage::Spec, ReviewStage::Diff]
                .into_iter()
                .filter(|stage| input.stages.contains(stage))
                .collect();
            if stages.is_empty() {
                fields.insert("stages".to_owned(), "Elige qué revisa.".to_owned());
            }
            (Vec::new(), stages)
        }
    };

    let mut choice = input.choice;
    if let Some(choice) = choice.as_mut() {
        normalize_choice(choice, "choice", &mut fields);
    }

    if !fields.is_empty() {
        return Err(AppError::invalid("Revisa los campos marcados.", fields));
    }

    let chosen: Vec<_> = project
        .skills
        .iter()
        .filter(|skill| input.skills.contains(&skill.id))
        .collect();
    let chars = chosen
        .iter()
        .fold(0usize, |total, skill| total.saturating_add(skill.chars()));
    if chars > MAX_ROLE_CHARS {
        return Err(AppError::invalid_simple(
            "Las skills de este agente ocupan demasiado. Quita alguna.",
        ));
    }

    let id = match input.id {
        Some(id) => id,
        None => new_id()?,
    };
    Ok(ProjectAgent {
        id,
        name,
        instructions,
        kind: input.kind,
        paths,
        stages,
        choice,
        skills: chosen.into_iter().map(|skill| skill.id.clone()).collect(),
    })
}

/// Crea o edita un agente del proyecto.
pub fn save_agent(
    projects: &ProjectStore,
    project_id: &str,
    input: AgentInput,
) -> Result<Vec<ProjectAgent>, AppError> {
    let saved = projects.modify(project_id, |project| {
        let position = match &input.id {
            Some(id) => Some(
                project
                    .agents
                    .iter()
                    .position(|agent| &agent.id == id)
                    .ok_or_else(missing_agent)?,
            ),
            None if project.agents.len() >= MAX_AGENTS => {
                return Err(AppError::invalid_simple(
                    "Un proyecto puede tener 10 agentes como máximo.",
                ));
            }
            None => None,
        };
        let agent = normalize(project, input)?;
        match position {
            Some(position) => project.agents[position] = agent,
            None => project.agents.push(agent),
        }
        Ok(())
    })?;
    Ok(saved.agents)
}

fn missing_agent() -> AppError {
    AppError::not_found("Ese agente ya no está en el proyecto.")
}

/// Borra un agente del proyecto; las ejecuciones conservan el suyo.
pub fn delete_agent(
    projects: &ProjectStore,
    project_id: &str,
    id: &str,
) -> Result<Vec<ProjectAgent>, AppError> {
    let saved = projects.modify(project_id, |project| {
        let position = project
            .agents
            .iter()
            .position(|agent| agent.id == id)
            .ok_or_else(missing_agent)?;
        project.agents.remove(position);
        Ok(())
    })?;
    Ok(saved.agents)
}

/// Definiciones de las que se puede partir: las de otros proyectos y las instaladas.
pub async fn agent_templates(
    projects: &ProjectStore,
    data_root: PathBuf,
    home: &Path,
    project_id: &str,
) -> Result<Vec<AgentTemplate>, AppError> {
    let project = projects.get(project_id)?;
    let mut templates: Vec<AgentTemplate> = projects
        .list()?
        .into_iter()
        .filter(|other| other.id != project.id)
        .flat_map(|other| {
            let origin = Origin {
                kind: OriginKind::Own,
                label: format!("Proyecto {}", other.name),
            };
            other.agents.into_iter().map(move |agent| AgentTemplate {
                id: format!("project:{}:{}", other.id, agent.id),
                name: agent.name,
                description: String::new(),
                origin: origin.clone(),
                location: String::new(),
                instructions: agent.instructions,
                warnings: Vec::new(),
                problem: None,
            })
        })
        .collect();
    let roots = SkillRoots {
        home: home.to_path_buf(),
        repo: project.config.repo,
        own: data_root.join("own-skills"),
    };
    let found = tokio::task::spawn_blocking(move || discover_agents(&roots))
        .await
        .map_err(|err| AppError::other(format!("No se pudieron buscar los agentes: {err}.")))?;
    templates.extend(found);
    Ok(templates)
}

/// Agentes que usará una ejecución, con sus instrucciones congeladas.
pub fn prepare_run_agents(
    project: &Project,
    selection: Option<&[String]>,
) -> Result<Vec<(RunAgent, Snapshot)>, AppError> {
    if let Some(missing) = selection.and_then(|ids| {
        ids.iter()
            .find(|id| !project.agents.iter().any(|agent| &agent.id == *id))
    }) {
        return Err(AppError::invalid_simple(format!(
            "El agente «{missing}» ya no está en el proyecto."
        )));
    }
    let active: HashSet<&str> = project
        .skills
        .iter()
        .map(|skill| skill.id.as_str())
        .collect();
    Ok(project
        .agents
        .iter()
        .filter(|agent| selection.is_none_or(|ids| ids.contains(&agent.id)))
        .map(|agent| {
            let snapshot = Snapshot {
                name: agent.name.clone(),
                description: String::new(),
                instructions: agent.instructions.clone(),
                documents: Vec::new(),
            };
            let run_agent = RunAgent {
                id: agent.id.clone(),
                name: agent.name.clone(),
                kind: agent.kind,
                paths: agent.paths.clone(),
                stages: agent.stages.clone(),
                choice: agent.choice.clone(),
                skills: agent
                    .skills
                    .iter()
                    .filter(|id| active.contains(id.as_str()))
                    .cloned()
                    .collect(),
                hash: snapshot.hash(),
            };
            (run_agent, snapshot)
        })
        .collect())
}

/// Recorta los modelos de los agentes al reintentar y anota los que no valen.
pub fn normalize_overrides(agents: &mut [AgentOverride], fields: &mut BTreeMap<String, String>) {
    for agent in agents {
        if let Some(choice) = agent.choice.as_mut() {
            normalize_choice(choice, &format!("agents.{}", agent.id), fields);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;
    use std::sync::Arc;

    use harness_core::{Depth, RunKind};
    use serde_json::json;
    use tokio::sync::Notify;

    use crate::commands;
    use crate::error::ErrorCode;
    use crate::test_support::{FakeStep, TestEnv};

    async fn add_project(env: &TestEnv) -> String {
        commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap()
            .project
            .id
    }

    fn input(value: serde_json::Value) -> AgentInput {
        serde_json::from_value(value).unwrap()
    }

    fn reviewer(name: &str) -> AgentInput {
        input(json!({
            "id": null, "name": name, "instructions": "Busca secretos.",
            "kind": "reviewer", "stages": ["diff"]
        }))
    }

    async fn save(
        env: &TestEnv,
        project: &str,
        agent: AgentInput,
    ) -> Result<Vec<ProjectAgent>, AppError> {
        commands::save_agent(&env.manager, project, agent).await
    }

    #[tokio::test]
    async fn crear_editar_y_borrar_un_agente() {
        let env = TestEnv::new();
        let project = add_project(&env).await;
        let saved = save(
            &env,
            &project,
            input(json!({
                "id": null, "name": "  Interfaz \n web ", "instructions": " Cuida el foco. ",
                "kind": "implementer", "paths": [" ui/ ", "", "ui/", "*.svelte"], "stages": ["diff"],
                "choice": {"cli": "codex", "model": " gpt-6 ", "effort": " "},
                "skills": ["claude:no-activa"]
            })),
        )
        .await
        .unwrap();
        assert_eq!(saved.len(), 1);
        let agent = &saved[0];
        assert_eq!(agent.name, "Interfaz web");
        assert_eq!(agent.instructions, "Cuida el foco.");
        assert_eq!(agent.paths, ["ui/", "*.svelte"]);
        assert!(agent.stages.is_empty());
        assert!(agent.skills.is_empty());
        let choice = agent.choice.as_ref().unwrap();
        assert_eq!((choice.model.as_str(), &choice.effort), ("gpt-6", &None));

        let mut edited = reviewer("interfaz WEB");
        edited.id = Some(agent.id.clone());
        let edited = save(&env, &project, edited).await.unwrap();
        assert_eq!(edited.len(), 1);
        assert_eq!(edited[0].id, agent.id);
        assert_eq!(edited[0].kind, AgentKind::Reviewer);
        assert!(edited[0].paths.is_empty());

        // Guardar la configuración no toca los agentes.
        let mut stored = env.manager.projects().get(&project).unwrap();
        stored.agents.clear();
        let updated = commands::update_project(&env.manager, stored)
            .await
            .unwrap();
        assert_eq!(updated.agents, edited);

        assert!(commands::delete_agent(&env.manager, &project, &agent.id)
            .await
            .unwrap()
            .is_empty());
        let err = commands::delete_agent(&env.manager, &project, &agent.id)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);
    }

    #[tokio::test]
    async fn guardar_senala_cada_campo_y_no_cambia_nada() {
        let env = TestEnv::new();
        let project = add_project(&env).await;
        let err = save(
            &env,
            &project,
            input(json!({
                "id": null, "name": " ", "instructions": "", "kind": "reviewer", "stages": [],
                "choice": {"cli": "claude", "model": ""}
            })),
        )
        .await
        .unwrap_err();
        let fields = err.fields.unwrap();
        assert_eq!(fields["name"], "Escribe un nombre.");
        assert_eq!(fields["instructions"], "Escribe sus instrucciones.");
        assert_eq!(fields["stages"], "Elige qué revisa.");
        assert_eq!(fields["choice"], "Elige un modelo.");

        for path in ["/etc", "../otro", "ui/../../x", "~/x", "a\\b"] {
            let err = save(
                &env,
                &project,
                input(json!({
                    "id": null, "name": "Rutas", "instructions": "x",
                    "kind": "implementer", "paths": [path]
                })),
            )
            .await
            .unwrap_err();
            assert_eq!(err.fields.unwrap()["paths"], PATHS_ERROR, "{path}");
        }

        let mut long = reviewer(&"n".repeat(61));
        long.instructions = "x".repeat(20_001);
        let fields = save(&env, &project, long)
            .await
            .unwrap_err()
            .fields
            .unwrap();
        assert_eq!(fields["name"], "El nombre es demasiado largo.");
        assert_eq!(
            fields["instructions"],
            "Las instrucciones son demasiado largas."
        );

        save(&env, &project, reviewer("Seguridad")).await.unwrap();
        let err = save(&env, &project, reviewer("SEGURIDAD"))
            .await
            .unwrap_err();
        assert_eq!(
            err.fields.unwrap()["name"],
            "Ya hay un agente con ese nombre."
        );
        for index in 1..10 {
            save(&env, &project, reviewer(&format!("A{index}")))
                .await
                .unwrap();
        }
        let err = save(&env, &project, reviewer("Once")).await.unwrap_err();
        assert_eq!(
            err.message,
            "Un proyecto puede tener 10 agentes como máximo."
        );
        assert_eq!(
            env.manager.projects().get(&project).unwrap().agents.len(),
            10
        );
    }

    #[tokio::test]
    async fn plantillas_del_repositorio_y_de_la_cuenta() {
        let env = TestEnv::new();
        let project = add_project(&env).await;
        let folder = env.home.join(".claude/agents");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("seguridad.md"),
            "---\nname: Seguridad\ntools: Bash\n---\nBusca secretos.\n",
        )
        .unwrap();
        save(&env, &project, reviewer("Mío")).await.unwrap();
        let found = commands::agent_templates(&env.manager, &project)
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Seguridad");
        let value = serde_json::to_value(&found[0]).unwrap();
        assert_eq!(value["warnings"], json!(["tools"]));
        assert_eq!(value["origin"]["kind"], "claude");
        assert_eq!(value["problem"], json!(null));
    }

    #[tokio::test]
    async fn la_ejecucion_congela_los_agentes_elegidos() {
        let env = TestEnv::new();
        let project = add_project(&env).await;
        let first = save(&env, &project, reviewer("Seguridad")).await.unwrap()[0].clone();
        let second = save(&env, &project, reviewer("Accesibilidad"))
            .await
            .unwrap()[1]
            .clone();

        let start = |agents: Option<Vec<String>>| {
            commands::start_run(
                &env.manager,
                &project,
                "Petición",
                RunKind::Change,
                Some(Depth::Quick),
                None,
                None,
                agents,
            )
        };
        let err = start(Some(vec!["otro".to_owned()])).await.unwrap_err();
        assert_eq!(err.message, "El agente «otro» ya no está en el proyecto.");

        let started = Arc::new(Notify::new());
        env.runner.push(
            "drafter",
            FakeStep::WaitCancel {
                started: started.clone(),
            },
        );
        let id = start(Some(vec![second.id.clone()])).await.unwrap();
        started.notified().await;
        let mut edited = reviewer("Accesibilidad");
        edited.id = Some(second.id.clone());
        edited.instructions = "Otra cosa.".to_owned();
        save(&env, &project, edited).await.unwrap();

        let run = env.store.load(&id).unwrap();
        assert_eq!(run.agents.len(), 1);
        assert_eq!(run.agents[0].id, second.id);
        assert_ne!(run.agents[0].id, first.id);
        let copies = env.store.load_skills(&id).unwrap();
        assert_eq!(copies[&run.agents[0].hash].instructions, "Busca secretos.");
        commands::pause_run(&env.manager, &id).await.unwrap();
        commands::discard_run(&env.manager, &id).await.unwrap();
    }

    #[test]
    fn al_reintentar_se_senala_el_agente_sin_modelo() {
        let mut agents: Vec<AgentOverride> = serde_json::from_value(json!([
            {"id": "a", "choice": {"cli": "claude", "model": " "}},
            {"id": "b", "choice": null}
        ]))
        .unwrap();
        let mut fields = BTreeMap::new();
        normalize_overrides(&mut agents, &mut fields);
        assert_eq!(fields.into_keys().collect::<Vec<_>>(), ["agents.a"]);
    }
}
