## 1. Git

- [x] 1.1 `crates/workspace/src/{push,hosting,git,lib}.rs`: remotos, subida y enlaces, con tests sobre remotos locales

## 2. Modelo y puente (después de 1)

- [x] 2.1 `crates/core/src/model.rs`: `pushed`, con tests de lectura de ejecuciones antiguas
- [x] 2.2 `src-tauri/src/{runs,commands,main,error}.rs`: `push_targets`, `push_run`, `open_pushed` y `pushing`, con tests

## 3. Interfaz (independiente de 1 y 2)

- [x] 3.1 `ui/src/lib/{api.ts,RunView.svelte,DeliveredSummary.svelte}` y lo que haga falta para la barra, con tests

## 4. Cierre

- [x] 4.1 (Orquestador) Reglas en `AGENTS.md`, `README.md` y `docs/PLAN.md`; recorrido en la ventana con un remoto local y uno que rechaza
