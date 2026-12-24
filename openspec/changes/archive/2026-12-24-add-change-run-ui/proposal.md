# Ventana para pedir, seguir y aprobar cambios

## Why

El motor (`crates/core`) ya lleva una petición hasta una rama revisada, pero solo se puede usar desde un programa de terminal. La ventana de la app únicamente muestra qué agentes hay instalados. Este cambio conecta ambos, para que el usuario trabaje con sus proyectos sin terminal.

## What Changes

- **Proyectos:** añadir una carpeta con repositorio git, elegir la rama de partida, los comandos de preparación y comprobación, y el modelo de cada función. Quedan guardados.
- **Peticiones:** escribir una petición y ver el progreso mientras los agentes trabajan. Se puede pausar, cerrar la app y continuar después.
- **Aprobaciones:** leer la propuesta y sus revisiones, o el resultado con su diff, y aprobar o pedir cambios.
- **Ayuda:** cuando el motor se detiene, ver el motivo y reintentar, con otro modelo si hace falta, o descartar.
- **Motor:** ofrece de una vez lo que hay que mostrar en cada aprobación; distingue los tests existentes a los que solo se añaden líneas de los que cambian o pierden alguna; y borra la copia de trabajo tras la entrega.

**Fuera de este cambio:** detectar los comandos del proyecto, flujo de bugs, documentos, notificaciones del sistema, elegir modelos de una lista, editar la propuesta a mano y hacer push o merge.

## Capabilities

### New Capabilities

- `projects`: proyectos que la app recuerda y cómo se trabaja en ellos.
- `run-window`: pedir un cambio, seguirlo, aprobarlo y retomarlo desde la ventana.

### Modified Capabilities

- `change-run`: aviso de tests modificados más preciso y limpieza tras la entrega.

## Impact

- `src-tauri`: pasa a depender de `harness-core` y `harness-workspace`; dependencia nueva `tauri-plugin-dialog`, para el selector de carpetas de macOS.
- `ui`: navegación, vistas de proyecto y de ejecución. Sin dependencias nuevas.
- `crates/core` y `crates/workspace`: funciones nuevas; un `run.json` anterior se sigue leyendo.
- El repositorio del usuario sigue sin modificarse hasta aprobar el resultado.
