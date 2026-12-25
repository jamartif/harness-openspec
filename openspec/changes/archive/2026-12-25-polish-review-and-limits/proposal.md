## Why

Al usar la app en peticiones reales han salido cuatro fricciones evitables: los datos externos que una propuesta supone sin poder comprobar pasan desapercibidos al aprobar; los tokens gastados en llamadas fallidas no cuentan en el límite de la ejecución; varios revisores repiten el mismo hallazgo y alargan la lista y las correcciones; y cuando el redactor marca como modificado o retirado un requisito que no existe en la especificación vigente, se descubre en la revisión gastando una ronda entera.

## What Changes

- El redactor declara aparte en `unverified` los datos técnicos externos al repositorio y a los documentos que da por buenos sin poder comprobarlos; la pantalla de aprobación los muestra en su propio apartado y avisa junto al botón de aprobar.
- Los adaptadores de Claude, Codex, GitHub Copilot y OpenCode conservan los tokens y el coste informados aunque la llamada falle, devuelva una respuesta no válida, agote el tiempo o se cancele, para que cuenten en el límite de tokens y en «Uso».
- Los hallazgos equivalentes de distintos revisores de una misma ronda se agrupan: la interfaz los muestra una vez indicando qué revisores coinciden (con acceso a las demás redacciones) y el motor no duplica el mismo bloqueante al pedir corrección.
- Antes de pasar a los revisores, la fase de redacción comprueba que todo requisito bajo `MODIFIED Requirements` o `REMOVED Requirements` exista en `openspec/specs/<capacidad>/spec.md`, y si no existe pide al redactor que lo corrija indicando los vigentes.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: comprobar requisitos modificados o retirados contra la especificación vigente antes de revisar, conservar tokens y coste informados en llamadas fallidas, guardar datos sin comprobar del cambio y agrupar bloqueantes repetidos entre revisores.
- `run-window`: destacar los datos sin comprobar en el resumen y junto a la decisión de aprobar la propuesta, y agrupar los hallazgos repetidos entre revisores.

## Impact

- `crates/agents`: `AgentCallError`, `AgentRunner::run_with_usage` y lectura de uso parcial o de error en las cuatro CLI.
- `crates/core`: `Change.unverified`, `DraftOutput.unverified`, validación de requisitos vigentes en `spec_changes` y `draft`, uso en llamadas fallidas y agrupación de hallazgos en `findings`, `draft` y `review_diff`.
- `ui`: apartado «Sin comprobar» en `SpecSummary`, aviso en `RunView` y hallazgos agrupados en `findings.ts`, `Reviews`, `FindingPicker`, `SpecDecision` y `ResultDecision`.
- Los proyectos y ejecuciones ya guardados se siguen leyendo sin cambios.
