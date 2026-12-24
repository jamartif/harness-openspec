## Why

Los modelos ligeros resuelven bien la mayoría de las tareas, pero cuando una se les resiste la ejecución se detiene y espera. Además no hay forma de limitar lo que gasta una ejecución ni de saber si repartir el trabajo sale a cuenta: el uso solo se ve ejecución por ejecución.

## What Changes

- Cada proyecto puede elegir un **modelo de refuerzo**. Si una tarea falla dos veces la verificación, ese modelo hace un tercer y último intento con la salida del fallo. Es opcional: sin él, todo sigue igual.
- Cada proyecto puede poner un **límite de tokens por ejecución**. Al alcanzarlo, la ejecución se detiene antes de la siguiente tarea o fase y el usuario decide si sigue.
- Una pantalla **Uso** por proyecto compara los modelos: tareas hechas, cuántas a la primera, cuántas con refuerzo, bloqueantes encontrados, tokens y coste.

Fuera de alcance: elegir modelo según la dificultad de la tarea, límites en dinero (Codex y Copilot no informan del coste) y límites por mes.

## Capabilities

### New Capabilities

- `usage`: uso y resultados de los modelos en cada proyecto.

### Modified Capabilities

- `change-run`: tercer intento con el modelo de refuerzo y límite de tokens.
- `projects`: modelo de refuerzo y límite en la configuración.
- `run-window`: continuar una ejecución que alcanzó su límite.

## Impact

- `crates/core`: modelos, intentos de una tarea, límite e informe de uso.
- `src-tauri`: validación, informe por proyecto y reintento.
- `ui`: configuración, ayuda y pantalla de uso.
