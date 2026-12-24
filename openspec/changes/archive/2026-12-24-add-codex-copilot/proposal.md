## Why

La app detecta Codex y GitHub Copilot, pero no puede trabajar con ellos. Quien los tiene contratados debe poder usarlos en cualquier función.

## What Changes

- Codex y GitHub Copilot se pueden elegir para redactar, revisar e implementar, con sus modelos en el mismo desplegable.
- Trabajan sin la configuración personal del usuario, sin acceso fuera de la copia y sin red propia.
- Codex solo sabe leer archivos con comandos. Se le permiten dentro de un sandbox del sistema operativo que lo limita a la copia; las demás CLI siguen sin terminal.
- Cuando el modelo lo elige Copilot, se ve cuál respondió.

Fuera de alcance: repartir el trabajo automáticamente entre modelos y presupuestos (`add-model-routing`).

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `agent-isolation`: comandos de Codex en un sandbox; configuración de más agentes retirada de la copia.
- `agent-detection`: modelos de las cuatro CLI.
- `change-run`: modelo que respondió.

## Impact

- `crates/agents`: `exec/codex.rs`, `exec/copilot.rs`, `models.rs`.
- `crates/runner`: detener un proceso cuando ya ha respondido.
- `crates/workspace`: archivos de configuración que se retiran.
- `ui`: `ModelFields` y nombres de las CLI.
