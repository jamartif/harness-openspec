## Why

Cuando una comprobación de GitHub falla en una *pull request*, la app solo dice su nombre. Para corregirla hay que abrir GitHub, buscar el error en el registro y copiarlo a mano en una petición, aunque la app ya sabe corregir los comentarios de esa misma *pull request*.

## What Changes

- El formulario que lee los comentarios lee también las comprobaciones que fallan, con el final del registro del paso que falló.
- El usuario elige qué corregir entre comentarios y comprobaciones, ve los textos y la petición completa, y empieza una sola corrección.
- La petición pide arreglar la causa, sin desactivar ni debilitar la comprobación.
- La app no vuelve a lanzar comprobaciones en GitHub ni las cambia.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: leer las comprobaciones que fallan en la *pull request* y su registro.
- `run-window`: elegirlas junto a los comentarios.

## Impact

`crates/workspace` (consulta con `gh`), `src-tauri` (la respuesta de un comando) y `ui/src/lib`. Sin dependencias nuevas ni cambios en lo guardado.
