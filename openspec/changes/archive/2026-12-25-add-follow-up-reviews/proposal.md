## Why

Cada vez que se rehace una propuesta, el revisor de diseño vuelve a leer todo desde el principio: hasta 30 archivos enteros. En una petición real de Ariadna hubo cinco rondas, y las rondas 2 a 5 de ese revisor costaron 8,22 $ equivalentes de 17,45 $. Además repite en cada ronda los mismos hallazgos menores.

## What Changes

- Desde la segunda ronda, el revisor de diseño recibe también lo que ha cambiado desde la versión que ya se revisó y los hallazgos de esa revisión, con el encargo de comprobar si se han resuelto y de centrarse en lo que cambia y en lo que eso afecta.
- Sigue teniendo a mano la propuesta entera, el código y las especificaciones vigentes.
- Los hallazgos que sigan abiertos los conserva la app: no dependen de que el revisor los repita. La ventana dice desde qué ronda están pendientes y cuáles se han resuelto.
- La primera ronda, los demás revisores y la revisión del código no cambian.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: revisión de seguimiento a partir de la segunda ronda.
- `run-window`: hallazgos pendientes y resueltos a la vista.

## Impact

`crates/core` (modelo, hallazgos, prompts y motor de revisión) y `ui/src/lib` (`api.ts`, `Reviews.svelte`, `FindingPicker.svelte`). Sin dependencias nuevas. Las ejecuciones guardadas se siguen leyendo.
