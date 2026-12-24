## Why

Para elegir el modelo de cada función hay que escribir su identificador exacto. Es fácil equivocarse y no se sabe qué modelos ofrece cada CLI. Las CLI ya lo saben.

## What Changes

- El modelo se elige en un desplegable con los modelos que declara la CLI instalada, en la configuración del proyecto y en «Cambiar modelos».
- Detectar los modelos no gasta cuota ni envía nada del proyecto.
- Si una CLI no responde, se explica y se puede reintentar o escribir el modelo a mano.
- La app estrena icono.

Fuera de alcance: trabajar con Codex y Copilot. La app todavía no ejecuta agentes con ellos; llegarán con sus adaptadores (`add-model-routing`).

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `agent-detection`: modelos disponibles de cada CLI con la que se puede trabajar.
- `projects`: elegir el modelo de una lista.

## Impact

- `crates/agents`: módulo `models`.
- `src-tauri`: comando `list_models`, iconos.
- `ui`: componente `ModelFields`, configuración, `HelpDecision` y bienvenida.
