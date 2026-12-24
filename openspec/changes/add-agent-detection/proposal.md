## Why

La app se apoyará en las CLI de agentes que el usuario ya tiene instaladas. Antes de lanzar ningún trabajo debe saber cuáles hay y si tienen sesión iniciada, porque una app abierta desde el Finder no hereda el PATH del terminal.

## What Changes

- Primera versión ejecutable de la app: una ventana de escritorio con un diagnóstico de agentes.
- El diagnóstico muestra Claude, Codex, GitHub Copilot y OpenCode: si están instalados, dónde, qué versión tienen y el estado de su sesión.
- Un botón permite repetir la comprobación.
- Se crea la base del proyecto (núcleo, interfaz, aplicación e integración continua) que usarán los cambios siguientes.

Fuera de alcance: ejecutar tareas con los agentes, iniciar sesión desde la app, elegir modelos, guardar datos, Windows y Linux.

## Capabilities

### New Capabilities

- `agent-detection`: detecta las CLI de agentes instaladas y el estado de su sesión, y lo muestra al usuario.

### Modified Capabilities

Ninguna.

## Impact

- Código nuevo en `crates/agents`, `src-tauri` y `ui`.
- Dependencia nueva: `ariadna-process`, del repositorio público de Ariadna, fijada a un commit.
- Integración continua en GitHub Actions.
