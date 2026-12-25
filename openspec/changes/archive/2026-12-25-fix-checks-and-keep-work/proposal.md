## Why

En una petición real de Ariadna, una tarea falló dos veces solo por el formato: dos líneas que `cargo fmt` habría partido. El agente que implementa no puede ejecutar comandos, así que tiene que acertar el formato a mano. Y al pulsar «Reintentar» se tira lo hecho, que estaba bien, y se empieza de cero.

## What Changes

- Cada comprobación puede tener una orden para arreglarla, como `cargo fmt --all`. La app la ejecuta después del agente y antes de comprobar.
- La app propone esa orden para los formateadores que reconoce; nada se añade sin que el usuario lo confirme.
- «Reintentar» tras unas comprobaciones fallidas conserva lo hecho: primero arregla y comprueba sin agente y, si sigue fallando, el agente continúa desde ahí.
- Una petición detenida recoge las órdenes de arreglo añadidas después al proyecto.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: arreglo automático y reintento que conserva el trabajo.
- `projects`: orden de arreglo de cada comprobación.
- `run-window`: indicar cómo salir de un fallo que la app puede arreglar.

## Impact

`crates/core`, `src-tauri` (validación y reintento) y `ui/src/lib`. Sin dependencias nuevas. Los proyectos y las ejecuciones guardados se siguen leyendo.
