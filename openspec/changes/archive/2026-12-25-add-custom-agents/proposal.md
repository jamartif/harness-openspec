## Why

Las skills dan consejos a los agentes de siempre, pero no permiten tener a un especialista: alguien con su propio papel, su modelo y sus skills que se ocupe de la interfaz, o que revise la seguridad de cada cambio.

## What Changes

- Cada proyecto puede tener **agentes propios**: nombre, instrucciones, modelo y skills.
- Dos usos: **implementar** las tareas que toquen ciertas rutas, en lugar del implementador habitual, o **revisar** la propuesta, el resultado o ambos, además de los revisores de serie.
- Se crean en la app o se parte de uno instalado en Claude, Codex, Copilot u OpenCode, del repositorio o de otro proyecto.
- Cada petición muestra los agentes del proyecto y permite dejar fuera alguno.
- Una skill puede quedar sin función, para que solo la usen los agentes que la elijan.

## Capabilities

### New Capabilities

- `custom-agents`: definir agentes propios y usarlos para implementar o revisar.

### Modified Capabilities

- `skills`: una skill puede activarse solo para los agentes que la elijan.
- `run-window`: elegir los agentes de la petición, verlos trabajar y cambiarlos si fallan.
- `agent-isolation`: un agente propio tiene los permisos de su función y nada más.

## Impact

- `crates/skills`: buscar definiciones de agentes. `crates/core`: reparto de tareas y revisores añadidos. `src-tauri`: comandos y arranque. `ui`: pantalla «Agentes», petición, ejecución y ayuda.
- Los proyectos y ejecuciones guardados se siguen leyendo. Sin agentes propios, nada cambia.

## Fuera de alcance

- Sustituir al redactor o a los revisores de serie.
- Que la app decida por su cuenta qué agente conviene.
- Dar a un agente herramientas, servidores o terminal.
