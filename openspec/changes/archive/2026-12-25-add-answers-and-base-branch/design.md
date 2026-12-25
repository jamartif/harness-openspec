## Decisiones

### Rama de partida (Rust)

- `start_run` recibe `base_branch: Option<String>` (en el puente, `baseBranch`), último parámetro. `None` usa la del proyecto. Si llega un valor y no está en las ramas locales del repositorio (misma fuente que `project_branches`), error `Invalid`: «La rama «X» ya no existe en el repositorio.», sin crear nada. La comprobación va antes de reservar el repositorio.
- La ejecución guarda su propia copia de la configuración, así que basta con cambiar `base_branch` en ella. El proyecto no se modifica.
- En el reintento con configuración nueva (`retry` con `project`), se conserva `run.project.base_branch` si esa rama sigue existiendo; si no, vale la del proyecto. Se resuelve en `src-tauri/src/runs.rs`, antes de llamar al motor.

### Prompts

- Marca nueva `{{base}}` en `draft.md`, `draft-bug.md` y `scope.md`, justo después de la petición y antes de `{{feedback}}`:

  ```text
  RAMA DE PARTIDA
  {{base}}
  La copia contiene solo esa rama. Si la petición habla de partir de otra rama, de otro commit o de una pull request, dilo lo primero en <openQuestions|questions>: no supongas que la copia los incluye.
  ```

- Valor: `«<rama>», commit <12 primeros caracteres>`; sin el commit si todavía no se conoce.
- En `draft.md` y `draft-bug.md`, a la línea de `openQuestions` se añade: «Una duda por elemento. No repitas las que el usuario ya ha respondido.»
- `{{base}}` lo sustituye `render` como las demás marcas: un nombre de rama con llaves no se vuelve a sustituir.

### Respuestas (interfaz)

- El motor no cambia: las respuestas viajan como comentario por `requestChanges`, igual que las del alcance.
- `ui/src/lib/answers.ts`: `loadAnswers(runId, questions): string[]`, `saveAnswers`, `clearAnswers` y `commentWithAnswers(comment, questions, answers)`. Se guardan en `drafts.ts`, campo `answers:spec`, como objeto JSON cuya clave es el texto de la duda: si la propuesta se rehace y la duda cambia, la respuesta vieja no aparece en otra. Un borrador ilegible cuenta como vacío.
- Texto enviado: el comentario, si hay, una línea en blanco y

  ```text
  Respuestas a tus dudas:
  - Duda: <texto en una línea>
    Respuesta: <texto>
  ```

  Las líneas siguientes de una respuesta se sangran con dos espacios. Las vacías no se envían.
- `SpecSummary` muestra bajo cada duda un `textarea` con etiqueta visible «Tu respuesta» y ayuda «Vacía: vale lo que he supuesto». La etiqueta accesible incluye el número de la duda. Solo cuando se espera la decisión sobre la propuesta: al ver la propuesta en otras fases, la sección queda como hoy. `RunView` guarda el estado y lo pasa también a `SpecDecision`, como hace con el alcance.
- `SpecDecision`, con alguna respuesta no vacía y el formulario cerrado:
  - título «Has respondido a N duda(s)» («una duda» / «N dudas») y nota «La propuesta se rehace con tus respuestas. Para aprobarla tal cual, bórralas.»;
  - acción principal «Enviar respuestas»; «Aprobar propuesta» no se muestra; «Pedir cambios» sigue y sus envíos incluyen también las respuestas.
- Al enviarse con éxito se borran las respuestas y el comentario; si falla, se conservan. Mientras se envía, los cuadros quedan deshabilitados.
- La sección de dudas va antes que «Cambios en las reglas» y «Documentos» si los hay, justo después de «Qué se va a hacer»: es lo que el usuario tiene que contestar.

### Rama (interfaz)

- En `ProjectView`, un `select` con etiqueta visible «Partir de» en el pie de la petición. Carga `projectBranches(id)` al montar y al cambiar de proyecto, descartando respuestas atrasadas. Mientras carga, o si falla, ofrece solo la del proyecto y la petición se puede enviar.
- La del proyecto va primera; las demás, en el orden recibido, sin repetir. La elección se guarda como borrador (`requestBranch`) y, si ya no está en la lista, vuelve a la del proyecto. Al empezar una ejecución se borra.
- El texto «Parte de la rama X, con N comprobaciones» pasa a «Rama habitual: X. N comprobaciones» para no contradecir al selector.
- `startRun` añade un quinto argumento `baseBranch`, y solo lo envía si difiere de la del proyecto (`null` si no).
- Cabecera de la ejecución: «Cambio en Ariadna desde `main`, pedido hace 6 minutos». Un nombre de rama largo se corta con puntos suspensivos y se lee entero en `title`.
- El pie de la petición debe seguir cabiendo sin desplazamiento horizontal a 640 px de ancho.

- `ui/src/lib/branches.ts` busca en el texto el nombre de otra rama local y avisa bajo la petición, con un botón para partir de ella. No impide empezar. Se añadió tras el recorrido real: con la rama en el prompt, el agente no avisó de la diferencia.

## Descartado

- Deducir la rama del texto de la petición: es ambiguo y un error pasa desapercibido.
- Aprobar enviando a la vez las respuestas: la propuesta aprobada no las recogería.
