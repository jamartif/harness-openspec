## 1. Adaptadores y motor

- [x] 1.1 `crates/agents/src/{lib.rs,exec/mod.rs,exec/claude.rs,exec/codex.rs,exec/copilot.rs,exec/opencode.rs}`: `AgentCallError`, `AgentRunner::run_with_usage` y conservación del `Usage` informado por las cuatro CLI cuando la llamada falla, devuelve respuesta no válida, se cancela o agota el tiempo, con tests
- [x] 1.2 `crates/core/{src/model.rs,src/openspec.rs,src/spec_changes.rs,src/findings.rs,src/prompts.rs,src/lib.rs,src/engine/calls.rs,src/engine/draft.rs,src/engine/review_diff.rs,prompts/draft.md,prompts/draft-bug.md,tests/}` y `src-tauri/src/commands.rs`: contar tokens de llamadas fallidas en `measured_call` y en el límite, rechazar requisitos `MODIFIED`/`REMOVED` que no existan en la especificación vigente antes de revisar, campo `unverified` en `DraftOutput`/`Change` y `merge_findings` en las correcciones, con tests

## 2. Interfaz (independiente de 1)

- [x] 2.1 `ui/src/lib/{api.ts,SpecSummary.svelte,SpecSummary.test.ts,RunView.svelte,RunView.test.ts}`: apartado «Sin comprobar» en el resumen de la propuesta y aviso destacado en la barra de decisión al aprobar la propuesta, con tests
- [x] 2.2 `ui/src/lib/{findings.ts,findings.test.ts,Reviews.svelte,Reviews.test.ts,FindingPicker.svelte,SpecDecision.svelte,SpecDecision.test.ts,ResultDecision.svelte,ResultDecision.test.ts}`: agrupar hallazgos repetidos entre revisores mostrando quiénes coinciden y las demás redacciones, y pasar `agents` en las decisiones, con tests

## 3. Cierre

- [x] 3.1 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana
