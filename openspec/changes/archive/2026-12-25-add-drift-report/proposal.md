## Why

Las especificaciones solo ayudan si dicen la verdad. Cuando alguien cambia el código fuera de la app, dejan de coincidir y las propuestas siguientes parten de datos falsos. Hoy nada lo avisa.

## What Changes

- Cada proyecto tiene una pantalla **Especificaciones** con un botón «Comprobar». Un agente de solo lectura compara cada capacidad de `openspec/specs/` con el código de la rama de partida.
- El informe lista solo las diferencias, con el requisito, la prueba en el código, la prioridad y qué convendría cambiar.
- Desde una diferencia se prepara una petición: corregir el código o corregir la especificación. El usuario la revisa y la envía como cualquier otra.
- El informe dice con qué commit se hizo y si la rama ha avanzado desde entonces.

Fuera de alcance: comprobar solo o de forma periódica, corregir sin petición, buscar comportamiento del código que ninguna especificación describe y otros documentos.

## Capabilities

### New Capabilities

- `drift`: comparar las especificaciones de un proyecto con su código.

### Modified Capabilities

- `change-run`: un cambio puede corregir solo especificaciones.
- `projects`: quitar un proyecto con una comprobación en marcha.
- `usage`: las comprobaciones también cuentan.

## Impact

- `crates/core`: comprobación, prompt e informe guardado.
- `src-tauri`: trabajo en segundo plano, cierre y recuperación.
- `ui`: pantalla nueva y petición preparada.
