## 1. Motor

- [x] 1.1 `crates/core/src/{model.rs,store.rs,engine/mod.rs,engine/draft.rs}`, `crates/core/examples/run.rs` y `crates/core/tests/`: saltar la revisión al pedir cambios y pedirla después, con tests

## 2. Interfaz (independiente de 1)

- [x] 2.1 `ui/src/lib/{api.ts,SpecDecision.svelte,Reviews.svelte,RunView.svelte}` y sus tests: casilla, avisos y «Revisarla ahora», con tests

## 3. Puente y cierre

- [x] 3.1 (Orquestador) `src-tauri/src/{runs.rs,commands.rs}`: `skipReview` y `review`, con tests
- [x] 3.2 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana
