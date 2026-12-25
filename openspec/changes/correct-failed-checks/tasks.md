## 1. Biblioteca

- [ ] 1.1 `crates/workspace/src/{github.rs,lib.rs}` y sus tests: comprobaciones que fallan y extracto del registro

## 2. Interfaz (independiente de 1)

- [ ] 2.1 `ui/src/lib/{api.ts,pullRequestComments.ts,PullRequestComments.svelte,DeliveredDecision.svelte}` y sus tests: elegir comprobaciones y comentarios

## 3. Puente y cierre

- [ ] 3.1 (Orquestador) `src-tauri/src/runs.rs`: respuesta con comprobaciones y registros, con tests
- [ ] 3.2 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana con una comprobación fallida real en el repositorio del harness
