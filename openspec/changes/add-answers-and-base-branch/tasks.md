## 1. Motor y puente

- [ ] 1.1 `crates/core/prompts/{draft,draft-bug,scope}.md`, `crates/core/src/prompts.rs` y sus llamadas en `crates/core/src/engine/{draft,scope}.rs`: rama de partida, con tests
- [ ] 1.2 `src-tauri/src/{commands,runs}.rs`: `base_branch` en `start_run` y conservarla al reintentar, con tests

## 2. Interfaz (independiente del grupo 1)

- [ ] 2.1 `ui/src/lib/answers.ts`, `SpecSummary`, `SpecDecision` y `RunView`: respuestas, con tests
- [ ] 2.2 `api.ts`, `drafts.ts`, `ProjectView` y cabecera de `RunView`: rama de partida, con tests

## 3. Cierre

- [ ] 3.1 (Orquestador) Recorrido en la ventana: petición desde otra rama, responder a una duda y ver la propuesta rehecha
