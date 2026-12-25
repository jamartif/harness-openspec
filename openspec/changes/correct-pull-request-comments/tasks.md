## 1. Biblioteca

- [ ] 1.1 `crates/workspace/src/{github.rs,push.rs,lib.rs}`, `crates/core/src/{model.rs,store.rs,lib.rs,engine/mod.rs}` y sus tests: comentarios, destino de la subida y `Correction`

## 2. Interfaz (independiente de 1)

- [ ] 2.1 `ui/src/lib/{api.ts,pullRequestComments.ts,PullRequestComments.svelte,DeliveredDecision.svelte,RunView.svelte}` y sus tests: elegir, empezar y subir

## 3. Puente y cierre

- [ ] 3.1 (Orquestador) `src-tauri/src/{main.rs,commands.rs,runs.rs}`: los comandos y la subida, con tests
- [ ] 3.2 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana con una *pull request* real en el repositorio del harness
