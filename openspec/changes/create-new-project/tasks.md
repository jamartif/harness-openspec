## 1. Motor

- [ ] 1.1 `crates/core/src` (incluidos `engine/tools.rs`, `model.rs`, `openspec.rs`, `prompts.rs`, `engine/{prepare,draft,scope,implement,mod}.rs`) y sus tests: petición de proyecto nuevo

## 2. Repositorios (independiente de 1)

- [ ] 2.1 `crates/workspace/src/{new_repo.rs,github.rs,push.rs,lib.rs}` y sus tests: crear el repositorio local y el de GitHub, y primera subida

## 3. Interfaz (independiente de 1 y 2)

- [ ] 3.1 `ui/src/App.svelte`, `ui/src/lib/{NewProject,ProjectView,Sidebar,SpecSummary,RunView,DeliveredSummary,DeliveredDecision}.svelte`, `ui/src/lib/{api,drafts}.ts` y sus tests

## 4. Puente y cierre

- [ ] 4.1 (Orquestador) `src-tauri/src/{projects.rs,runs.rs,commands.rs,main.rs}`: crear el proyecto, primera versión y repositorio, con tests
- [ ] 4.2 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana con agentes reales
