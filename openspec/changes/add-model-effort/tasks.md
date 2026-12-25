## 1. Agentes

- [ ] 1.1 `crates/agents/src/exec/{mod,claude,codex,copilot,opencode}.rs` y `crates/agents/src/lib.rs`: `effort`, `valid_effort` y argumentos, con tests en `crates/agents/tests/exec.rs`
- [ ] 1.2 `crates/agents/src/models.rs`: niveles de cada modelo y servidor temporal de OpenCode, con tests en `crates/agents/tests/models.rs`

## 2. Motor y puente (después de 1)

- [ ] 2.1 `crates/core/src/{model,usage}.rs`, `crates/core/src/engine/{calls,implement}.rs`, `crates/core/examples/run.rs` y los tests de `crates/core`: refuerzo, uso, eventos y lectura de datos antiguos
- [ ] 2.2 `src-tauri/src/{projects,runs,commands}.rs`: validación, con tests

## 3. Interfaz (independiente de 1 y 2)

- [ ] 3.1 `ui/src/lib/{effort.ts,api.ts,ModelFields.svelte,EscalationFields.svelte,ProjectSettings.svelte,HelpDecision.svelte,config.ts,usage.ts}`: elegir el esfuerzo, con tests
- [ ] 3.2 `ui/src/lib/{ProjectUsage,RunView,DeliveredSummary,ProjectDrift}.svelte`: mostrarlo, con tests

## 4. Cierre

- [ ] 4.1 (Orquestador) `docs/PLAN.md` y `README.md`; consulta real a las cuatro CLI; la misma petición con dos esfuerzos en la ventana, comparada en «Uso»
