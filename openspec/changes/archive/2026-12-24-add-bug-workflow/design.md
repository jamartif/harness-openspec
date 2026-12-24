## Context

El motor (`crates/core/src/engine`) recorre `Preparing → Drafting → ReviewingSpec → AwaitingSpec → Implementing{task, attempt} → ReviewingDiff → AwaitingResult → Delivering → Delivered`. Cada tarea la edita un agente sin terminal; el motor ejecuta después las comprobaciones del proyecto (`Check {name, command}`), compara con las de partida (`run.baseline`) y crea el commit si no hay regresiones (`checks::regressions`). `implement.rs` da dos intentos por tarea; tras el segundo, `NeedsHelp`.

«Comprobación de partida» es el resultado de cada `Check` antes de tocar nada.

## Decisions

### 1. Sin fases nuevas: la reproducción es la primera tarea

No se añade ninguna variante a `Phase`. `Task` gana `reproduces: Vec<String>`: los nombres de las comprobaciones que deben fallar; vacío en una tarea normal. La tarea de reproducción ocupa el índice 0, así que `tasks.md`, los commits, la reanudación y el marcado siguen igual.

Alternativa descartada: reproducir antes de aprobar el diagnóstico, como decía `docs/PLAN.md`. Obligaría a ejecutar código de agentes antes de la primera aprobación y a fases nuevas.

### 2. Modelo

Todo en camelCase y con `#[serde(default)]`: las ejecuciones guardadas se siguen leyendo.

- `RunKind { Change, Bug }` (`"change"`/`"bug"`, por defecto `Change`) en `Run.kind` y `NewRun.kind`.
- `Change.diagnosis: Option<Diagnosis>`, con `Diagnosis { expected, observed, cause }`.
- `Change.noReproductionReason: Option<String>`.
- `Task.reproduces: Vec<String>` y `Task.mayEditReproduction: bool`.
- `Run.reproduction: Option<Reproduction>`, con `Reproduction { checks: Vec<CheckResult>, commit: String, testFiles: Vec<String>, files: Vec<String> }`. `checks` son los resultados en rojo de las comprobaciones indicadas; `files`, las rutas que existen tras el commit y que este cambió, sin contar `openspec/`, que escribe el motor; `testFiles`, las de `files` que `is_test_path` reconoce o que el commit añadió. Lo rellena solo el motor, en el mismo `store.save` que avanza de tarea.
- `ResultSummary.reproductionChanged: bool`: algún `testFiles` falta o tiene otro contenido que en `reproduction.commit`. Lo calcula `build_result` comparando los identificadores de git en `run.head`.
- `CheckResult.timedOut: bool`.

### 3. Borrador de un bug

`draft_schema(kind)`. Para `Change` no cambia nada. Para `Bug` añade, todos obligatorios en el esquema:

- `diagnosis`: `{expected, observed, cause}`, textos.
- `reproduction`: `null` o `{checks: string[], instructions: string, files: string[]}`.
- `noReproductionReason`: texto o `null`.

`DraftOutput` los lee con `#[serde(default)]`. `check_draft(draft, rules)`, donde `DraftRules { kind, passing_checks: Vec<String>, stage }` y `stage` es:

| `stage` | Cuándo | Exige |
|---|---|---|
| `Fresh` | `run.result` es `None` | exactamente uno: `reproduction`, o `noReproductionReason` no en blanco |
| `Reproduced` | hay `run.reproduction` | los dos `null` |
| `CodeDone` | hay `run.result` y no `run.reproduction` | `reproduction` `null` y `noReproductionReason` no en blanco |

En un bug, además, las tres partes del diagnóstico no pueden estar en blanco, y `reproduction` necesita instrucciones y al menos una comprobación, sin repetir, todas de `passing_checks`: las que **pasaban** al empezar. El mensaje de error las enumera. `write_draft` recibe las mismas reglas.

Plantilla nueva `prompts/draft-bug.md`: la misma base que `draft.md`, con estas diferencias:

- Busca la causa raíz siguiendo el código desde el síntoma; `cause` cita archivos y funciones y distingue lo comprobado de lo supuesto.
- `reproduction.instructions` describe solo un test que falla con el código actual por el síntoma: archivo, preparación, llamada y aserción exacta. El test usa la interfaz actual: si no compila, no demuestra nada. No incluye el arreglo. Mejor en un archivo de test propio que dentro de un archivo de código, si el proyecto lo permite.
- `reproduction.checks` son **todas** las comprobaciones que ejecutarán ese test: si dos lo incluyen, van las dos.
- La primera tarea de `tasks` arregla el bug con el cambio mínimo y deja en verde la reproducción. No repite la reproducción en `tasks`. Si pide más tests, van en otro archivo: el de la reproducción queda protegido.
- `skipSpecs: true` si una especificación vigente ya exige lo esperado. Si ninguna cubre el caso, añade el requisito.
- `noReproductionReason` solo si ninguna comprobación disponible puede detectarlo (por ejemplo, un defecto visual).
- Marcas: `{{request}}`, `{{checks}}` (`format_checks` de las que pasaban), `{{stage}}` y `{{feedback}}`. `{{stage}}` es vacío en `Fresh`; en `Reproduced`, «El bug ya está reproducido por un test en esta copia: reproduction y noReproductionReason deben ser null.»; en `CodeDone`, «El arreglo ya está empezado en esta copia: reproduction debe ser null; explica en noReproductionReason por qué no hay reproducción.»

`write_draft` añade al final de `proposal.md` una sección `## Diagnosis` con `**Expected:** …`, `**Observed:** …` y `**Cause:** …`, separados por líneas en blanco, y `**No automated reproduction:** …` si hay motivo. La tarea de reproducción se escribe en `tasks.md` como tarea 1, con el título fijo «Reproducir el bug con un test», y el motor la pone en el índice 0 de `Change.tasks`.

Si al redactar ya existe `run.reproduction`, todas las tareas del borrador llevan `mayEditReproduction: true`: solo se llega ahí porque el usuario ha pedido cambios después.

### 4. Tarea de reproducción

`attempt_task` cambia cuando `task.reproduces` no está vacío:

1. Usa `prompts/reproduce.md`: añade solo el test, no arregles el bug ni cambies código de producción; se espera que fallen las comprobaciones indicadas. Marcas: `{{title}}`, `{{changeId}}`, `{{expected}}`, `{{observed}}`, `{{cause}}`, `{{instructions}}`, `{{files}}`, `{{failing}}` (nombres), `{{checks}}` y `{{failure}}` (`implement_failure` en el segundo intento).
2. Igual que hoy: sanea, exige algún cambio, prepara el índice y ejecuta **todas** las comprobaciones; después descarta lo que hayan generado.
3. Valora, en este orden:
   - falla una comprobación que pasaba al principio y no está indicada → intento fallido con `failure_text` de esas;
   - alguna indicada pasa → intento fallido: «El test nuevo pasa con el código actual en «<nombre>»: no reproduce el bug.»;
   - alguna indicada agotó el tiempo → intento fallido con su salida;
   - fallan todas las indicadas → revisor de reproducción.
4. El **revisor de reproducción** usa `run_reviewer` con el modelo `reviewer`. Carpeta `reviews/<n>-reproduccion`, con `n` = 1 + carpetas `*-reproduccion` existentes. Contiene los archivos del cambio, `reproduccion.diff` (índice contra `HEAD`, pasado por `strip_env_sections`), `salida.txt` (nombre y salida de cada comprobación indicada) y `codigo/`: los archivos tocados, **leídos del índice**, y los de la primera tarea del arreglo, de `HEAD`, con los límites y exclusiones de `collect_code_files`.
   Plantilla `prompts/review-reproduction.md`: ¿se ve en salida.txt que falla el test nuevo? Si no se ve, es bloqueante. ¿Falla por el síntoma del diagnóstico y no por compilación, preparación o un dato inventado? ¿La aserción describe lo esperado? ¿Cambia código de producción?
   **Cualquier hallazgo que el revisor marque como bloqueante hace fallar el intento, aunque su cita no sea válida.** Es la única barrera contra un fallo por otro motivo, así que ante la duda no se acepta. El texto del intento fallido son esos hallazgos. No se guarda en `specReviews` ni en `diffReviews`; su llamada sí en `run.calls`.
5. Si todo va bien: `mark_task`, commit y `run.reproduction`. `run.result` se rellena como hoy y contiene las comprobaciones en rojo.

Salida de las comprobaciones: `run_command` junta salida estándar y de error y guarda los últimos 6000 caracteres; con `cargo test`, los avisos de compilación pueden expulsar el nombre del test. Cambia para todas: si no caben, la de error se recorta a sus últimos 1500 caracteres y la estándar ocupa el resto; si a una le sobra espacio, lo aprovecha la otra. El orden no cambia. Antes se quitan las secuencias de color del terminal, que gastan espacio y ensucian la lectura.

Funciones nuevas de `Workspace`, con las protecciones de `diff` (`--attr-source` y demás):

- `staged_diff() -> Result<DiffSummary, WorkspaceError>`: índice contra `HEAD`; `commit` es `HEAD`.
- `commit_diff(commit) -> Result<DiffSummary, WorkspaceError>`: ese commit contra su primer padre, o contra el árbol vacío si no tiene.
- `read_staged(path) -> Result<Option<Vec<u8>>, WorkspaceError>`: contenido del índice.
- `restore_paths(paths) -> Result<(), WorkspaceError>`: deja esas rutas como en `HEAD`, en el índice y en la copia, también si se borraron.
- `blob_at(commit, path) -> Result<Option<String>, WorkspaceError>`: identificador del contenido y modo.

### 5. Corregir la propuesta desde «Necesita ayuda»

Una tarea que falla dos veces acaba en `NeedsHelp`, y hoy solo se puede reintentar o descartar. Si el diagnóstico o el test son erróneos, reintentar repite el fallo. Se añade una salida para cualquier petición:

`Engine::revise(id, comment: &str)`: válida si la fase es `NeedsHelp` y `help.resume_phase` es `Implementing`; si no, `WrongPhase`. Con el mismo bloqueo que `retry`. Guarda `spec_feedback` con el texto «<comentario>\n\nLa implementación se detuvo: <reason>\n<detail>» (sin la primera parte si el comentario está en blanco) y `after_code = run.result.is_some()`; pone `redrafted = false`, `diff_fixed = false`, `help = None` y `phase = Drafting`, y registra «Corrección de la propuesta solicitada». `drafting` ya vuelve a `run.head`, así que las ediciones fallidas desaparecen. La propuesta nueva se revisa y se aprueba otra vez.

### 6. El arreglo

`regressions` ya exige que las comprobaciones de la reproducción vuelvan a pasar, porque pasaban al principio.

Antes de ejecutar las comprobaciones, si la tarea no tiene `mayEditReproduction` y hay `run.reproduction`: si `staged_diff` incluye alguna ruta de `testFiles` (como ruta nueva o anterior), el motor la restaura con `restore_paths` y el intento falla con «El arreglo no puede cambiar el test que reproduce el bug: <rutas>. Ya se ha restaurado. Si hacen falta más tests, ponlos en otro archivo.» Se compara con `HEAD`, es decir, con lo que cambia esta tarea: así una corrección posterior a un ajuste pedido por el usuario no falla por lo que hizo el ajuste.

`mayEditReproduction` es `true` en «Ajuste pedido» y en lo descrito en la decisión 3; en «Corregir la revisión», `false`.

Marca nueva `{{reproduction}}` en `implement.md`, vacía si no hay `run.reproduction`. Si la hay: «El bug se reprodujo con un test en «<nombres>», en estos archivos: <files>.»; si alguna de esas comprobaciones está en rojo en `run.result.checks`, « Ahora falla:» y su salida; y si la tarea no puede editarlo, « No cambies ese test.» y, si hay `testFiles`, « No toques estos archivos, ni para añadir otros tests: <testFiles>. Si la tarea pide más tests, ponlos en otro archivo.»

Revisor del diff: si hay reproducción, su carpeta incluye `reproduccion.diff` (`commit_diff`, sin secciones `.env`), y la plantilla añade: «Si hay reproduccion.diff: ¿sigue ese test comprobando lo mismo y ejecutándose (configuración de tests, scripts, exclusiones)? Si no, es bloqueante.»

### 7. Ventana

- `start_run(projectId, request, kind)`; `RunSummary` gana `kind`; comando nuevo `revise_run(id, comment)`, que después avanza como `retry_run`.
- **Petición:** dos opciones, «Cambio» y «Bug», con «Cambio» por defecto. Con «Bug», la etiqueta es «¿Qué falla?» y la ayuda «Di qué esperabas, qué ocurre y cómo provocarlo. Pulsa Cmd+Intro para empezar.» El tipo se guarda en el borrador local junto al texto y vuelve a «Cambio» al enviar con éxito.
- **Lista de ejecuciones:** «Bug · » delante del estado.
- **Aprobar la propuesta:** «Diagnóstico» encima de las dudas, con «Se espera», «Ocurre» y «Causa».
- **Sin reproducción:** aviso junto al botón al aprobar la propuesta y el resultado: «No hay un test que demuestre el arreglo: <motivo>».
- **Comprobaciones que ya fallaban** (también en «Cambio»): si alguna de `run.baseline` no pasó, aviso junto al botón de aprobar la propuesta: «Estas comprobaciones ya fallaban antes de empezar, así que no detectarán errores nuevos. Si el comando está mal, corrígelo en la configuración, descarta esta ejecución y pídelo de nuevo.», con cada nombre, su salida desplegable y el botón «Abrir configuración del proyecto».
- **Progreso:** en la tarea de reproducción, «Paso: Implementar · Tarea 1 de 3: Reproducir el bug», con «· Intento 2» si toca.
- **Aprobar el resultado y entrega:** «Reproducción», con «Antes del arreglo fallaba «<nombre>»:», su salida desplegable y el estado final de esa comprobación. Con `reproductionChanged`, en su lugar destaca «El test cambió después de reproducir el bug: esta salida ya no demuestra el arreglo.» Con `testFiles` vacío añade «El test está dentro de un archivo de código: comprueba en el diff que el arreglo no lo cambia.»
- **Ayuda:** si `help.resumePhase` es `implementing`, además de «Reintentar», un comentario opcional y el botón «Corregir la propuesta». El comentario se conserva como borrador local.
- **Programa de terminal** (`crates/core/examples/run.rs`): `--bug`, y la orden `p [comentario]` para corregir la propuesta cuando necesita ayuda.

## Risks / Trade-offs

- **Que falle por el motivo correcto lo juzga un modelo.** → El motor exige antes que fallen justo las comprobaciones indicadas, cualquier bloqueante del revisor detiene el intento y el usuario ve la salida guardada.
- **El arreglo podría dejar de ejecutar el test** cambiando la configuración. → Lo pregunta expresamente el revisor del diff; el motor no lo detecta por sí mismo.
- **Una comprobación agrupa muchos tests:** si un test existente falla a la vez, el motor no lo distingue del nuevo. → Lo ve el revisor en `salida.txt`.
- **Compilaciones completas más veces.** Es el coste de demostrarlo; la copia conserva lo ignorado por git (`target`, `node_modules`) entre tareas.
