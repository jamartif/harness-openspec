## 1. Motor

- [ ] 1.1 `crates/core/src/{model.rs,checks.rs,store.rs,engine/mod.rs,engine/implement.rs}` y sus tests: arreglo automático y reintento que conserva el trabajo

## 2. Interfaz (independiente de 1)

- [ ] 2.1 `ui/src/lib/{api.ts,checkFix.ts,ProjectSettings.svelte,RunView.svelte}` y sus tests: orden de arreglo, propuesta y ayuda

## 3. Puente y cierre

- [ ] 3.1 (Orquestador) `src-tauri/src/{projects.rs,runs.rs}`: validar `fix` y mandar la configuración al reintentar, con tests
- [ ] 3.2 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana
