## Contexto

`implementing` vacía la copia (`reset_worktree`) salvo que `keep_edits`, que solo vive en memoria, venga del intento anterior. `Engine::retry` pone `attempt: 1`, así que el reintento manual siempre descarta. `attempt_task` llama al agente, deja preparados los cambios en git, comprueba que no toca archivos protegidos, lanza `run_checks` y descarta lo que no está preparado.

## Decisiones

1. **`Check.fix: Option<String>`** (`#[serde(default, skip_serializing_if = "Option::is_none")]`).
2. **Arreglo.** Después del agente y de comprobar que ha cambiado algo, y **antes** de preparar los cambios en git y de mirar los archivos protegidos, se ejecutan en orden las órdenes `fix` de las comprobaciones que no fallaban en el estado de partida (si ya fallaba, arreglarla cambiaría código ajeno a la tarea). Mismo entorno, límite de tiempo, registro de procesos y cancelación que las comprobaciones. Lo que cambien pasa por las mismas protecciones que lo del agente (`openspec/`, test de la reproducción).
   - Si una orden falla o agota el tiempo, se registra un `Warning` «No se pudo arreglar «formato» automáticamente» y se sigue: deciden las comprobaciones.
   - Si cambió archivos, `Info` «Arreglado automáticamente: formato».
   - Vale igual en la tarea de reproducción y en los ajustes pedidos.
3. **Reintento que conserva.** `Run.retry_edits: bool` (se omite si es falso). `Engine::retry` lo pone a verdadero solo si la ayuda viene de un intento comprobado y fallido: fase de vuelta `Implementing { task }`, sin `token_limit`, y `tasks[task].last_failure == Some(help.detail)`. Así sirve también para las ejecuciones detenidas con una versión anterior. Si la ayuda viene de un error del agente, se descarta como hoy, porque puede haber ediciones a medias.
4. **`implementing` con `retry_edits`:** no vacía la copia. Primero arregla y comprueba lo que hay, sin llamar a ningún agente:
   - Si pasa, la tarea se completa por el camino de siempre (incluida la revisión de la reproducción si toca), con un `AttemptRecord` pasado y el suceso `Info` «Tarea N: lo que había ya pasa las comprobaciones».
   - Si falla, se actualiza `last_failure` y se llama al agente en el intento 1, con las ediciones y con ese fallo en el encargo.
   - `retry_edits` vuelve a falso, guardado en disco, antes de llamar al agente: tras un cierre a mitad se descarta como siempre.
   - Cancelar durante esa comprobación previa lo deja en verdadero, para que al continuar se repita.
   - Si la copia no tiene cambios que comprobar, se llama al agente directamente.
5. **Órdenes añadidas después.** `Engine::retry` acepta ahora `project` en cualquier fase de vuelta: desde `Preparing` lo sustituye, como hoy; en las demás solo copia `fix` a las comprobaciones de la ejecución con el mismo nombre y la misma orden, y no toca nada más. Exige el mismo repositorio. `retry_run`, en el puente, manda siempre la configuración actual del proyecto.
6. **Configuración.** Bajo cada comprobación, «Orden para arreglarla (opcional)». Vacía se guarda como ausente. Se valida como el comando (sin saltos de línea y con su mismo límite, si lo tiene).
7. **Propuesta de arreglo**, `ui/src/lib/checkFix.ts`, `knownFix(command) -> string | null`, puro. Solo formateadores, que no cambian el significado del código:
   - `cargo fmt … --check` → sin `--check` (ni un `--` que quede al final).
   - `prettier --check …` y `prettier -c …`, también con `npx`, `pnpm exec`, `yarn` o `bunx` → `--write`.
   - `black --check …`, `ruff format --check …`, `dart format --set-exit-if-changed …` y `terraform fmt -check …` → sin esa opción.
   - Se admite un prefijo `cd <carpeta> && `. Con cualquier otro operador (`|`, `;`, `&`, `$(`, comillas invertidas, redirecciones) no se propone nada.
   - Si el campo está vacío y se reconoce, botón «Usar «cargo fmt --all»», que solo rellena el campo. Al proponer comandos para un proyecto, se rellenan ya con su arreglo; se guardan al confirmar, como el resto.
8. **Ayuda.** Cuando la ejecución pide ayuda por un intento fallido (`help.detail` igual al `lastFailure` de la tarea a la que vuelve):
   - Junto a «Reintentar»: «Se conserva lo hecho en esta tarea.»
   - Si entre las comprobaciones que fallan (líneas `nombre:` del detalle que coinciden con una comprobación de la ejecución) alguna no tiene `fix` y `knownFix` la reconoce: «La app puede arreglar «formato» sin agente: añade «cargo fmt --all» en Configuración, en esa comprobación, y pulsa Reintentar.»

## Riesgos

- Una orden de arreglo escrita por el usuario puede cambiar más de lo esperado. Se ejecuta solo en la copia privada, lo que cambie se ve en el diff y pasa por la revisión.
- Conservar ediciones malas lleva al agente por mal camino. Quedan «Corregir la propuesta» y cambiar de modelo al reintentar.

## Descartado

- Dejar que el agente ejecute comandos: rompe la separación entre quien edita y quien comprueba.
- Activar el arreglo sin preguntar: ejecutar órdenes que el usuario no ha escrito ni confirmado va contra las reglas del harness.
- Arreglos de *linters* (`eslint --fix`, `clippy --fix`): pueden cambiar el comportamiento. El usuario puede escribirlos si quiere.
