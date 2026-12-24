Dependencias: 1.1 y 1.3 pueden ir a la vez; 1.2 va después de 1.1; el grupo 2 necesita 1.2 y 1.3 y sus dos tareas pueden ir a la vez; el 3, todo lo anterior.

## 1. Base

- [x] 1.1 `crates/core`: `overview` en modelo, borrador, esquema y plantillas (diseño, sección 1), con tests de texto en blanco, campo ausente, `null`, incompleto y de otro tipo, de `resumen.md` en la revisión de comprensión, esquema de los dos tipos y lectura de ejecuciones guardadas sin él; ajustar el test de claves JSON de `src-tauri/src/commands.rs`
- [x] 1.2 `src-tauri`: `list_runs` de todos los proyectos, `attention.rs`, tamaño y barra de título de la ventana (sección 2), con tests de la lista, de la función pura y de que cada acción emite un cambio
- [x] 1.3 `ui`: sistema visual y componentes comunes (sección 3) en `app.css`, `markdown.ts`, `Markdown`, `Track`, `Tabs`, `DecisionBar`, `RunDot`, `format.ts` y `phases.ts`; en `api.ts` y `test/fixtures.ts`, solo los tipos nuevos (`overview`, `projectId`, `taskCount`, `stopped`). El marco de la ventana en `App.svelte`, y en `RunView` las propiedades opcionales `projectName?: string` y `onRunChanged?: () => void`, declaradas sin usar. Las demás pantallas no se tocan y los tests actuales siguen pasando

## 2. Pantallas

- [ ] 2.1 `ui`: pantalla de una ejecución (sección 4): `RunView` y sus componentes, con tests de cada escenario de `run-window`. No toca `App`, `Sidebar`, `ProjectView`, `ProjectSettings`, `AgentPanel`, `ConfirmDialog`, `api.ts`, `app.css` ni `test/fixtures.ts`
- [ ] 2.2 `ui`: navegación, proyecto, configuración, agentes y bienvenida (sección 5): `App`, `Sidebar`, `ProjectView`, `ProjectSettings`, `AgentPanel` y `listRuns` en `api.ts`, con tests de cada escenario de `projects`. `App.test.ts` sustituye `RunView` por un componente de prueba. No toca los archivos de 2.1; pasa a `RunView` las propiedades nuevas `projectName` y `onRunChanged`

## 3. Cierre

- [ ] 3.1 (Orquestador) Quitar los alias antiguos de `app.css`; recorrer en la ventana real, con ejecuciones reales, cada estado en claro, en oscuro y a 640px, compararlo con la maqueta y corregir; comprobar el número del Dock; actualizar `docs/PLAN.md` y `README.md`
