## Why

Un mismo modelo puede razonar más o menos. Hoy la app usa siempre el nivel de partida: no se puede pedir menos para una tarea sencilla ni más para diseñar o revisar.

## What Changes

- Junto al modelo de cada función se puede elegir el esfuerzo, entre los niveles que la CLI declara para ese modelo.
- Sin elegir nada, todo sigue igual que ahora.
- El refuerzo puede ser el mismo modelo que implementa con otro esfuerzo.
- Cada llamada guarda el esfuerzo pedido y «Uso» lo distingue.

Fuera: elegir el esfuerzo por la app o cambiarlo de forma automática.

## Impact

`crates/agents` (elección, argumentos y detección), `crates/core` (refuerzo y uso), `src-tauri` (validación) y `ui` (selector, «Uso» y resúmenes). Los proyectos y ejecuciones guardados se leen sin migración.
