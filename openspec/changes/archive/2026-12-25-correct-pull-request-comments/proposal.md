## Why

Cuando alguien revisa la *pull request* en GitHub, sus comentarios se quedan allí. Para corregirlos hay que copiarlos a mano en una petición nueva, acordarse de partir de la rama entregada y, al terminar, el resultado sale en otra rama que no actualiza la *pull request*.

## What Changes

- Desde una petición entregada con su *pull request* abierta, la app lee los comentarios pendientes: hilos sin resolver, textos de las revisiones y comentarios generales.
- El usuario elige cuáles corregir, ve y edita la petición que resulta y empieza una corrección. Es una petición normal, con propuesta, comprobaciones y revisión, que parte de la rama entregada.
- Al terminar, la corrección se puede subir a la misma *pull request*, solo cuando el usuario lo pide y sin forzar.
- La app no responde a los comentarios, no los marca como resueltos y no fusiona nada.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: leer los comentarios de la *pull request*, empezar una corrección y subirla a su rama.
- `run-window`: elegir comentarios, empezar la corrección y subirla.

## Impact

`crates/workspace` (consulta con `gh` y destino de la subida), `crates/core` (modelo), `src-tauri` (dos comandos nuevos y la subida) y `ui/src/lib`. Sin dependencias nuevas. Las ejecuciones guardadas se siguen leyendo.
