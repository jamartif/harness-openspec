## Why

Al añadir un proyecto, la configuración está vacía: sin comandos, los cambios no se verifican y sin preparación las comprobaciones fallan por falta de dependencias. En Ariadna, por ejemplo, hay que saber que la interfaz está en `ui/`, que necesita `npm ci` y cuáles son sus scripts. La app puede leerlo del repositorio y proponerlo.

## What Changes

- Al añadir un proyecto, la app lee sus manifiestos (`package.json`, `Cargo.toml`, `go.mod`) y propone comandos de preparación y comprobaciones en el formulario de configuración, sin guardarlos.
- En la configuración, «Detectar comandos» repite la propuesta y añade solo lo que falta.
- No se ejecuta nada al detectar.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `projects`: propuesta de comandos.

## Impact

- `crates/core`: módulo `suggest`.
- `crates/workspace`: lectura del repositorio de origen en un commit.
- `src-tauri`: comando `suggest_commands`.
- `ui`: configuración del proyecto y alta.
