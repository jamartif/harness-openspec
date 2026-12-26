## Why

La app solo trabaja sobre repositorios con código y comandos configurados. Para empezar un proyecto hay que crear a mano la carpeta, el repositorio, el esqueleto y las comprobaciones.

## What Changes

- «Crear proyecto» crea la carpeta y su repositorio git, y abre el proyecto para contar qué se quiere construir.
- La primera petición es de tipo «Proyecto nuevo»: el agente propone la tecnología, la estructura, una primera versión pequeña y los comandos de preparación y comprobación. Se aprueba todo junto y nada se ejecuta antes.
- Al entregar, esos comandos quedan guardados en el proyecto y se pueden pedir cambios y bugs.
- Si no hay remoto, la app puede crear un repositorio privado en GitHub, subir la rama principal y la entregada, y crear la *pull request* como hasta ahora.

No fusiona nada en la rama principal ni permite elegir otra herramienta de especificaciones.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `projects`: crear un proyecto desde cero.
- `change-run`: petición de proyecto nuevo.
- `run-window`: comandos propuestos y repositorio en GitHub.

## Impact

- `crates/core`: tipo de ejecución, borrador con comandos, preparación, implementación y prompts.
- `crates/workspace`: creación del repositorio local y del de GitHub, y primera subida.
- `src-tauri`: órdenes nuevas y proyecto pendiente de su primera versión.
- `ui`: formulario, petición inicial, comandos en la propuesta y repositorio en la entrega.
