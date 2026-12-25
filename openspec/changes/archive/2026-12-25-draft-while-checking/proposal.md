## Why

En Ariadna, cada petición pasa entre 172 y 194 segundos preparándose antes de que empiece a trabajar el redactor, que después tarda otros 124 a 156. Casi todo ese tiempo son las comprobaciones de partida, y el redactor de un cambio no usa su resultado. Además, un modelo ligero falló dos veces seguidas por un límite de OpenSpec que su encargo no menciona, y la ejecución se detuvo.

## What Changes

- En un cambio, las comprobaciones de partida se ejecutan mientras un agente prepara el alcance o redacta la propuesta. La aprobación sigue llegando con las dos cosas terminadas.
- Los comandos de preparación (por ejemplo, `npm ci`) siguen yendo antes: si fallan, no se gasta ninguna llamada.
- En un bug no cambia nada: el redactor necesita saber qué comprobaciones pasan.
- El encargo del redactor dice que el texto de un requisito no puede pasar de 500 caracteres.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: el estado de partida se comprueba a la vez que se redacta.
- `run-window`: se ve que las comprobaciones siguen en marcha.

## Impact

`crates/core` (modelo, motor y encargos) y `ui/src/lib` (`api.ts`, `ChecksList.svelte`, `RunView.svelte`). Sin dependencias nuevas. Las ejecuciones guardadas se siguen leyendo.
