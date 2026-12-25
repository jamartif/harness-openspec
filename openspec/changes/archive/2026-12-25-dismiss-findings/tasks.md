## 1. Motor

- [x] 1.1 `crates/core/src/{model.rs,findings.rs,prompts.rs,lib.rs,engine/mod.rs,engine/draft.rs,engine/review.rs,engine/review_common.rs,engine/review_diff.rs}`, `crates/core/prompts/` y `crates/core/tests/`: descartar y recuperar hallazgos, informar a los revisores y reconocer los repetidos, con tests

## 2. Interfaz (independiente de 1)

- [x] 2.1 `ui/src/lib/{api.ts,findings.ts,Reviews.svelte,FindingPicker.svelte,SpecDecision.svelte,ResultDecision.svelte,RunView.svelte}` y sus tests: descartar, recuperar y ver los descartados, con tests

## 3. Puente y cierre

- [x] 3.1 (Orquestador) `src-tauri/src/{main.rs,commands.rs,runs.rs}`: comando `dismiss_findings`, con tests
- [x] 3.2 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana
