## Why

Tras subir la rama, la app solo abre en el navegador la página para crear la *pull request*, vacía. Hay que escribir a mano lo que la app ya sabe (por qué, qué cambia, qué se ha comprobado) y volver al navegador para saber si pasan las comprobaciones.

## What Changes

- Con la rama subida a GitHub, la app crea la *pull request* con la CLI `gh` y la sesión que ya tenga iniciada. No pide ni guarda ningún token.
- Antes de crearla enseña el título, la descripción, el repositorio y la rama de destino. Se pueden editar el título y la descripción, y elegir si es un borrador. Nada se publica sin pulsar «Crear».
- Después se ve su número, si está abierta, fusionada o cerrada, las comprobaciones y la revisión, y se puede actualizar o abrir.
- Si ya había una para esa rama, la app la enlaza en lugar de crear otra.
- Sin `gh` o sin sesión, la app dice qué falta y se puede seguir abriendo la página en el navegador, como ahora. GitLab y Azure DevOps no cambian.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: crear y consultar la *pull request* de la rama entregada.
- `run-window`: formulario, estado y errores.

## Impact

`crates/workspace` (llamadas a `gh`), `crates/core` (modelo y texto propuesto), `src-tauri` (tres comandos) y `ui/src/lib`. Sin dependencias nuevas. Las ejecuciones guardadas se siguen leyendo.
