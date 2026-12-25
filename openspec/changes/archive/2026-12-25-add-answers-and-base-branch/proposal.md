## Why

En un proyecto real, la petición pedía partir de otra rama. La app partió de la del proyecto, el agente preguntó si era la correcta y el usuario no tenía dónde contestar. El trabajo siguió sobre la rama equivocada.

## What Changes

- Cada duda de la propuesta tiene un cuadro de respuesta.
- La rama de partida se elige en la petición y se ve en la ejecución.
- Los agentes que proponen y redactan saben de qué rama parten.

## Impact

`crates/core` (prompts y reintento), `src-tauri` (`start_run`), `ui` (petición, propuesta y cabecera).
