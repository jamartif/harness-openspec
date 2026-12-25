## Why

Cada vez que se piden cambios en la propuesta se vuelve a revisar entera, aunque solo se cambie un nombre o una frase. En una petición real, esa ronda costaba entre 1 y 2 $ y varios minutos.

## What Changes

- Al pedir cambios en la propuesta se puede marcar «No volver a revisarla». Por defecto se revisa, como hasta ahora.
- La propuesta rehecha llega a la decisión sin revisión, y la app lo dice junto al botón de aprobar y en «Revisión».
- Desde ahí se puede pedir la revisión sin cambiar nada más: «Revisarla ahora».

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `change-run`: revisión de la propuesta opcional al pedir cambios.
- `run-window`: elegirlo, saber que la propuesta no se ha revisado y pedir la revisión.

## Impact

`crates/core` (modelo y motor), `src-tauri` (la decisión acepta un dato y un tipo nuevos) y `ui/src/lib`. Sin dependencias nuevas. Las ejecuciones guardadas se siguen leyendo.
