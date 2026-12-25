## 1. GitHub y texto

- [ ] 1.1 `crates/workspace/src/{github.rs,hosting.rs,lib.rs}`, `crates/core/src/{model.rs,store.rs,pull_request.rs,lib.rs,engine/mod.rs}`: llamadas a `gh`, modelo y texto propuesto, con tests y un `gh` falso

## 2. Interfaz (independiente de 1)

- [ ] 2.1 `ui/src/lib/{api.ts,DeliveredDecision.svelte,PullRequestForm.svelte,pullRequest.ts,RunView.svelte}` y sus tests: formulario, estado, avisos y actualización

## 3. Puente y cierre

- [ ] 3.1 (Orquestador) `src-tauri/src/{main.rs,commands.rs,runs.rs}`: los tres comandos, con tests
- [ ] 3.2 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana con una *pull request* real en el repositorio del harness
