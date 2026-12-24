## Why

Hoy el motor trata un bug como cualquier cambio: redacta, implementa y comprueba que nada empeora. Que las comprobaciones pasen no demuestra que el bug esté corregido, porque el test nuevo pudo pasar también con el código viejo. La fase 2 de `docs/PLAN.md` exige corregir un bug real con un test que fallaba antes y pasa después.

## What Changes

- Al pedir algo se elige entre «Cambio» y «Bug».
- En un bug, la propuesta incluye un diagnóstico: qué se espera, qué ocurre y la causa con referencias al código.
- La primera tarea de un bug solo añade un test que lo reproduce. El motor ejecuta las comprobaciones y exige que fallen las que se indicaron y ninguna otra; después, un revisor confirma que falla por el síntoma descrito y no por otra causa.
- El arreglo no puede cambiar los archivos de test de la reproducción.
- Cuando una tarea falla dos veces, en cualquier petición, el usuario puede corregir la propuesta en vez de solo reintentar o descartar.
- Si un test automático no es posible, la propuesta lo dice con su motivo y el usuario decide al aprobarla.
- La ventana muestra el diagnóstico, la evidencia del fallo y, en cualquier petición, las comprobaciones que ya fallaban antes de aprobar la propuesta.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: tipo de petición, diagnóstico, reproducción, protección del test y corrección de la propuesta desde la ayuda.
- `run-window`: elegir el tipo, ver el diagnóstico y la evidencia, y ver las comprobaciones que ya fallaban.

## Impact

- `crates/core`: modelo, prompts, redacción, implementación y revisión.
- `crates/workspace`: leer y comparar lo preparado y un commit concreto, y restaurar archivos.
- `src-tauri`: `start_run` recibe el tipo y hay un comando `revise_run`.
- `ui`: petición, aprobaciones, progreso y ayuda.
- `docs/PLAN.md` 3.2: la reproducción pasa a ir después de aprobar el diagnóstico.
