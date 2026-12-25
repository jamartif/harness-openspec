//! Reparto de tareas entre los agentes propios que implementan y el habitual.

use crate::model::{AgentKind, Run, RunAgent, Task};

/// Agente que debe hacer la tarea, o `None` para el implementador habitual.
pub(super) fn select_implementer(task: &Task, agents: &[RunAgent]) -> Option<String> {
    let mut best: Option<(&RunAgent, usize)> = None;
    for agent in agents
        .iter()
        .filter(|agent| agent.kind == AgentKind::Implementer && !agent.paths.is_empty())
    {
        let recognized = task
            .files
            .iter()
            .filter(|file| agent.paths.iter().any(|route| matches_route(route, file)))
            .count();
        if recognized == 0 {
            continue;
        }
        if best.is_none_or(|(_, best_count)| recognized > best_count) {
            best = Some((agent, recognized));
        }
    }
    if let Some((agent, _)) = best {
        return Some(agent.id.clone());
    }
    agents
        .iter()
        .find(|agent| agent.kind == AgentKind::Implementer && agent.paths.is_empty())
        .map(|agent| agent.id.clone())
}

/// Recalcula el agente de todas las tareas sin commit.
pub(super) fn assign_task_agents(run: &mut Run) {
    let Run { change, agents, .. } = run;
    let Some(change) = change.as_mut() else {
        return;
    };
    for task in &mut change.tasks {
        if task.commit.is_none() {
            task.agent = select_implementer(task, agents);
        }
    }
}

fn matches_route(route: &str, file: &str) -> bool {
    let route = normalize(route);
    let file = normalize(file);
    if route.is_empty() {
        return false;
    }
    if route.ends_with('/') {
        let pattern = format!("{route}*");
        return wildcard(&pattern, file);
    }
    if route.contains('/') {
        return wildcard(route, file);
    }
    let name = file.rsplit('/').next().unwrap_or(file);
    wildcard(route, name)
}

fn normalize(path: &str) -> &str {
    let path = path.strip_prefix("./").unwrap_or(path);
    if path == "." {
        ""
    } else {
        path
    }
}

/// Compara un patrón con `*` como cualquier texto, también con `/`.
fn wildcard(pattern: &str, text: &str) -> bool {
    let pattern = pattern.as_bytes();
    let text = text.as_bytes();
    let mut pattern_index = 0usize;
    let mut text_index = 0usize;
    let mut last_star: Option<usize> = None;
    let mut star_text = 0usize;
    while text_index < text.len() {
        if pattern_index < pattern.len() && pattern[pattern_index] == b'*' {
            last_star = Some(pattern_index);
            pattern_index += 1;
            star_text = text_index;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == text[text_index] {
            pattern_index += 1;
            text_index += 1;
        } else if let Some(star) = last_star {
            pattern_index = star + 1;
            star_text += 1;
            text_index = star_text;
        } else {
            return false;
        }
    }
    while pattern_index < pattern.len() && pattern[pattern_index] == b'*' {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ReviewStage;

    fn agent(id: &str, paths: &[&str]) -> RunAgent {
        RunAgent {
            id: id.to_owned(),
            name: id.to_owned(),
            kind: AgentKind::Implementer,
            paths: paths.iter().map(|path| (*path).to_owned()).collect(),
            stages: Vec::<ReviewStage>::new(),
            choice: None,
            skills: Vec::new(),
            hash: String::new(),
        }
    }

    fn task(files: &[&str]) -> Task {
        Task {
            title: "Tarea".to_owned(),
            instructions: "Hazla.".to_owned(),
            files: files.iter().map(|file| (*file).to_owned()).collect(),
            agent: None,
            commit: None,
            last_failure: None,
            reproduces: Vec::new(),
            may_edit_reproduction: false,
        }
    }

    #[test]
    fn reparte_por_rutas_y_empates() {
        let agents = vec![
            agent("ui", &["ui/"]),
            agent("svelte", &["*.svelte"]),
            agent("todo", &[]),
        ];
        assert_eq!(
            select_implementer(&task(&["ui/App.svelte"]), &agents).as_deref(),
            Some("ui")
        );
        assert_eq!(
            select_implementer(&task(&["ui/App.svelte", "ui/boton.svelte"]), &agents).as_deref(),
            Some("ui")
        );
        let tie = vec![agent("uno", &["ui/"]), agent("dos", &["*.svelte"])];
        assert_eq!(
            select_implementer(&task(&["ui/App.svelte"]), &tie).as_deref(),
            Some("uno")
        );
        assert_eq!(
            select_implementer(&task(&["src/app.js"]), &agents).as_deref(),
            Some("todo")
        );
        assert_eq!(select_implementer(&task(&["src/app.js"]), &tie), None);
        assert_eq!(
            select_implementer(&task(&[]), &agents).as_deref(),
            Some("todo")
        );
        assert_eq!(select_implementer(&task(&["ui/App.svelte"]), &[]), None);
    }

    #[test]
    fn rutas_con_slash_sin_slash_estrella_y_punto_inicial() {
        assert!(matches_route("ui/", "ui/App.svelte"));
        assert!(matches_route("ui/", "ui/sub/App.svelte"));
        assert!(!matches_route("ui/", "src/ui/App.svelte"));
        assert!(matches_route("./ui/", "ui/App.svelte"));
        assert!(matches_route("ui/", "./ui/App.svelte"));
        assert!(matches_route("*.svelte", "ui/App.svelte"));
        assert!(matches_route("*.svelte", "App.svelte"));
        assert!(!matches_route("*.svelte", "ui/App.ts"));
        assert!(matches_route("src/*.js", "src/a/b.js"));
        assert!(matches_route("src/a?b.js", "src/a?b.js"));
        assert!(!matches_route("src/a?b.js", "src/axb.js"));
        assert!(!matches_route("UI/", "ui/App.svelte"));
        assert!(matches_route("ui/App.svelte", "ui/App.svelte"));
        assert!(!matches_route("App.svelte", "ui/App.svelte.js"));
        assert!(matches_route("*", "cualquier/ruta.txt"));
        assert!(matches_route("ui/*/x", "ui/a/b/x"));
        assert!(!matches_route("", "ui/App.svelte"));
    }

    #[test]
    fn asignacion_recalcula_solo_tareas_sin_commit() {
        let mut run: Run = serde_json::from_value(serde_json::json!({
            "id": "20261224-101112-a1b2",
            "createdAt": "2026-12-24T10:11:12Z",
            "request": "Petición",
            "project": {"repo": "/tmp/proyecto", "baseBranch": "main"},
            "models": {
                "drafter": {"cli": "claude", "model": "claude-opus-5-6"},
                "reviewer": {"cli": "claude", "model": "claude-opus-5-6"},
                "implementer": {"cli": "opencode", "model": "opencode-go/deepseek-v4.1-flash"}
            },
            "phase": {"name": "awaitingSpec"},
            "agents": [{
                "id": "ui",
                "name": "UI",
                "kind": "implementer",
                "paths": ["ui/"],
                "stages": [],
                "choice": null,
                "skills": [],
                "hash": "abc"
            }],
            "change": {
                "id": "cambio",
                "title": "Cambio",
                "tasks": [
                    {"title": "Hecha", "instructions": "A", "files": ["ui/a.svelte"], "agent": "viejo", "commit": "abc"},
                    {"title": "Pendiente", "instructions": "B", "files": ["ui/b.svelte"]},
                    {"title": "Otra", "instructions": "C", "files": ["src/app.js"]}
                ]
            }
        }))
        .unwrap();
        assign_task_agents(&mut run);
        let tasks = &run.change.as_ref().unwrap().tasks;
        assert_eq!(tasks[0].agent.as_deref(), Some("viejo"));
        assert_eq!(tasks[1].agent.as_deref(), Some("ui"));
        assert_eq!(tasks[2].agent, None);
    }

    #[test]
    fn estrella_no_es_exponencial() {
        let pattern = format!("{}b", "*a".repeat(40));
        let text = "a".repeat(80);
        assert!(!wildcard(&pattern, &text));
    }
}
