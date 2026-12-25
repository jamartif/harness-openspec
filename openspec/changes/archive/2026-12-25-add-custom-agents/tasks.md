## 1. Biblioteca y motor

- [x] 1.1 `crates/skills/{Cargo.toml,src/agents.rs,src/lib.rs,src/header.rs}` y `Cargo.lock`: buscar definiciones de agentes, con tests sobre carpetas temporales
- [x] 1.2 `crates/core/{src/model.rs,src/prompts.rs,src/lib.rs,src/store.rs,src/usage.rs,src/engine/*.rs,prompts/review-agent-*.md,examples/run.rs,tests/}`: agentes en la ejecución, reparto de tareas, revisores añadidos y `retry`, con tests

## 2. Puente (después de 1)

- [x] 2.1 `src-tauri/src/{agents,skills,projects,runs,commands,main,lib,test_support}.rs`: comandos, `start_run`, `retry_run` y skills sin función, con tests

## 3. Interfaz (independiente de 1 y 2)

- [x] 3.1 `ui/src/lib/{api.ts,agents.ts,ProjectAgents.svelte,AgentForm.svelte,ProjectView.svelte,ProjectSkills.svelte,SkillDetail.svelte}` y `ui/src/App.svelte`: pantalla, petición y skills sin función, con tests
- [x] 3.2 `ui/src/lib/{TaskList,Reviews,RunView,DeliveredSummary,HelpDecision}.svelte`: agentes en la ejecución y en la ayuda, con tests

## 4. Cierre

- [x] 4.1 (Orquestador) `README.md` y `docs/PLAN.md`; una petición real con un agente que implementa y otro que revisa, desde la ventana
