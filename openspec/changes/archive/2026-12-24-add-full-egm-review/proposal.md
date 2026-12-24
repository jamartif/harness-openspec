## Why

Hoy toda petición pasa por una sola propuesta y dos revisores. Para un cambio grande es poco: el usuario conoce las dudas cuando ya se ha redactado todo, y nadie se pregunta si hay una forma más simple. Además, los hallazgos menores se leen pero hay que volver a escribirlos a mano para pedir que se corrijan.

## What Changes

- Al pedir un cambio se elige la **revisión**: «Rápida» (la de hoy, por defecto) o «Completa».
- En la completa hay una decisión más, antes de redactar: el **alcance**. Un agente explora el proyecto y presenta qué haría, qué dejaría fuera, las alternativas y sus dudas. El usuario elige, responde y aprueba o pide otro alcance.
- La propuesta completa la revisan cuatro agentes independientes en lugar de dos: comprensión, simplicidad, diseño y preparación para implementar.
- En las dos revisiones, al pedir cambios se pueden **marcar hallazgos** para que se corrijan, sin copiarlos.

Fuera de alcance: revisión completa para bugs (ya tienen diagnóstico y reproducción), que la app elija el tamaño, más de una ronda de corrección automática y los revisores de estilo y estructura.

## Capabilities

### Modified Capabilities

- `change-run`: revisión completa, con alcance aprobado y cuatro revisores.
- `run-window`: elegir la revisión, decidir el alcance y marcar hallazgos.

## Impact

- `crates/core`: fases nuevas, prompts, revisores y datos de la ejecución.
- `src-tauri`: inicio y decisión del alcance.
- `ui`: petición, vía, decisión del alcance, revisiones y petición de cambios.
