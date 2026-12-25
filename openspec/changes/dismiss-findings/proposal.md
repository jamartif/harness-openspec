## Why

En una petición real de cinco rondas, dos avisos menores que ya se habían decidido ignorar volvieron a salir en casi todas. No hay forma de decir que algo no es un problema: cada ronda hay que volver a leerlo, y un bloqueante equivocado sigue contando como bloqueante.

## What Changes

- Cada hallazgo de la última revisión, de la propuesta o del código, se puede marcar como «No es un problema», y deshacerlo.
- Un hallazgo descartado deja de contar, de poder marcarse y de enviarse a corregir. Queda en «Descartados».
- En las rondas siguientes, los revisores saben qué se ha descartado y, si alguno lo repite, la app lo coloca directamente en «Descartados».
- Si un aviso menor descartado vuelve como bloqueante, sí se muestra.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: hallazgos descartados por quien decide.
- `run-window`: descartar y recuperar hallazgos.

## Impact

`crates/core` (modelo, hallazgos, encargos y motor), `src-tauri` (un comando nuevo) y `ui/src/lib`. Sin dependencias nuevas. Las ejecuciones guardadas se siguen leyendo.
