## Why

Al entregar, la rama queda solo en el equipo y hay que ir a la terminal a subirla. Es lo primero que se echa en falta al usar la app en un proyecto real.

## What Changes

- Con la rama entregada, la app pregunta si se quiere subir y a qué remoto.
- Después ofrece abrir la rama y la página para crear la *pull request*.
- La regla «no hay push» pasa a ser «ningún push sin que lo pidas».

Fuera: crear la *pull request*, hacer merge, forzar y subir de forma automática.

## Impact

`crates/workspace` (git), `crates/core` (modelo), `src-tauri` (comandos), `ui` (entrega), `AGENTS.md`, `README.md` y `docs/PLAN.md`.
