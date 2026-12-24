Dependencias: 1.1 y 1.2 pueden ir a la vez; 2.1, después de las dos.

## 1. Implementación

- [ ] 1.1 `crates/agents/src/models.rs`, su exportación en `lib.rs`, los tres `pub(crate)` de `exec/mod.rs`, el comando `list_models` en `src-tauri/src/main.rs` y el texto «Elige un modelo.» en `src-tauri/src/projects.rs` y `src-tauri/src/runs.rs` (diseño, secciones 1 y 2), con tests de cada regla usando CLI falsas (scripts en una carpeta temporal) y de que los datos de la cuenta no salen
- [ ] 1.2 `ui`: tipos y `listModels` en `api.ts`, `models.svelte.ts`, `ModelFields.svelte`, su uso en `ProjectSettings.svelte` y `HelpDecision.svelte`, y el icono en la bienvenida de `App.svelte` (secciones 2 y 3), con tests de cada fila de la tabla, del cambio de CLI y de que hay una sola consulta. En `ProjectSettings.test.ts`, `HelpDecision.test.ts`, `RunView.test.ts` y `App.test.ts` se simula `listModels` y se reinicia el estado en `beforeEach`; los tests que escribían el modelo pasan a elegirlo, sin eliminar ninguno

## 2. Cierre

- [ ] 2.1 (Orquestador) Iconos y logo; comprobar en la ventana real, con las CLI instaladas, la configuración y «Cambiar modelos»; actualizar `README.md` y `docs/PLAN.md`
