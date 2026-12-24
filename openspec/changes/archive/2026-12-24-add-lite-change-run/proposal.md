# Motor del flujo ligero

## Why

La app solo detecta agentes. Falta lo que la hace útil: convertir una petición en una rama revisada. Este cambio construye el motor, sin interfaz, y lo prueba de extremo a extremo con agentes reales. La ventana llegará en `add-change-run-ui` y el flujo de bugs en `add-bug-workflow`; los tres juntos forman el MVP que se probará con Ariadna.

## What Changes

- Un motor que lleva una petición por estas fases: preparar una copia privada, redactar el cambio de OpenSpec, revisarlo, esperar aprobación, implementar tarea a tarea, verificar, revisar el diff, esperar aprobación y entregar una rama local.
- Adaptadores para lanzar trabajos con Claude y OpenCode, eligiendo CLI y modelo para cada función: redactar, revisar e implementar.
- Aislamiento: los agentes no tienen terminal, no ven `.git` ni enlaces que salgan de la copia, y los revisores solo reciben los archivos que se les dan.
- Los tests los ejecuta el motor, nunca el agente.
- Cada paso se guarda en disco: se puede cerrar y reanudar.
- Un repositorio de demostración y un programa de terminal para probar el motor.

**Fuera de este cambio:** interfaz, bugs con test de reproducción, detección automática de los comandos del proyecto, documentos, Codex y Copilot como ejecutores, y cambio automático a un modelo más potente.

## Capabilities

### New Capabilities

- `change-run`: recorrido de una petición desde el texto hasta la rama, con sus aprobaciones, verificación y reanudación.
- `agent-isolation`: qué pueden leer, escribir y ejecutar los agentes, y qué reciben los revisores.

### Modified Capabilities

Ninguna.

## Impact

- Paquetes nuevos: `crates/runner`, `crates/workspace` y `crates/core`. `crates/agents` gana los adaptadores.
- Requiere `git` y `openspec` 2.4.x instalados en el equipo.
- El repositorio del usuario no se modifica hasta que aprueba el resultado; entonces recibe una rama nueva. No cambia su rama actual ni sus archivos.
- Se envía código del proyecto a los proveedores de los modelos elegidos.
