# Diseño

## Contexto

`mockup.html`, en esta carpeta, es la referencia visual aprobada por el usuario: ábrelo en un navegador. Tiene tres pantallas (aprobar la propuesta, aprobar el resultado, proyecto) en claro y en oscuro. Este documento fija lo que la maqueta no muestra. Si algo se contradice, manda este documento.

Todo lo que exigen `openspec/specs/run-window` y `openspec/specs/projects` sigue vigente salvo lo que cambian los deltas: borradores que se conservan, aprobación caducada, reintento con otros modelos, confirmación al descartar, etc. Los tests actuales de esos comportamientos se adaptan a la pantalla nueva; no se eliminan.

**Fuera de alcance:** notificaciones del Centro de notificaciones (exigen una dependencia y permisos; el Dock basta), textos de los sucesos del registro, resaltado de sintaxis, temas a elegir y cambios en el flujo del motor.

## 1. Resumen en lenguaje llano (`crates/core`)

`Change` y `DraftOutput` ganan `overview: Option<Overview>` con `#[serde(default)]`:

```rust
pub struct Overview { pub why: String, pub what: String } // camelCase
```

- `draft_schema` lo exige para los dos tipos: objeto con `why` y `what` obligatorios y sin propiedades adicionales. En `DraftOutput` se lee de forma tolerante: es texto de presentación y no justifica repetir una llamada. Ausente, `null`, incompleto, de otro tipo o con un texto en blanco se guarda como `None`, sin que falle la lectura del resto.
- No se escribe en `proposal.md` ni en ningún archivo de OpenSpec. Sí lo ve el revisor de comprensión, en `resumen.md` dentro de su carpeta, como un texto más de lo revisado (sus citas valen): el usuario decide sobre todo con él y debe coincidir con la propuesta. Sin `overview` no se crea ese archivo.
- Plantillas `draft.md` y `draft-bug.md`, un punto nuevo en «QUÉ ENTREGAR»:
  - Cambio: «overview: resumen para quien pidió el cambio, que decidirá con él sin leer el código. why: para qué sirve el cambio. what: qué se va a hacer y qué seguirá igual. De una a tres frases cada uno, en lenguaje llano, sin rutas de archivos; un nombre de función solo si es imprescindible. Usa comillas invertidas para el código.»
  - Bug: igual, con «why: por qué ocurre el fallo» y «what: cómo se va a corregir y qué seguirá igual».
- El test de `src-tauri/src/commands.rs` que comprueba las claves exactas del JSON se ajusta en la misma tarea.

## 2. Tauri (`src-tauri`)

- `list_runs` deja de recibir `projectId` y devuelve las ejecuciones de todos los proyectos añadidos, en el orden actual del almacén. `RunSummary` gana `projectId: string`, `taskCount: number` (0 sin propuesta) y `stopped: boolean`: el trabajo terminó con un error que no cambió la fase (hoy, `lastError` en `RunDetails`) y no está trabajando. Se omiten las ejecuciones cuyo repositorio no es de ningún proyecto añadido. `warnings` no cambia.
- **Aviso en el Dock.** Una ejecución *espera* si su fase es `awaitingSpec`, `awaitingResult` o `needsHelp`, o si `stopped`. Un módulo `attention.rs`:
  - `RunManager::subscribe_changes()` expone el canal `changes` que ya existe.
  - Una función pura recibe los identificadores que esperaban y los que esperan, y devuelve el número y si hay alguno nuevo.
  - Una tarea en segundo plano, iniciada en `RunEvent::Ready` (antes no existe la ventana), calcula el número al empezar y tras cada cambio del canal. Con él llama a `set_badge_count(Some(n))` de la ventana, o `None` si es 0. Si hay alguno nuevo, no es el cálculo inicial y su proyecto ya estaba en el cálculo anterior, llama a `request_user_attention(Some(UserAttentionType::Informational))`; macOS lo ignora si la app está activa.
  - Un error al leer o al avisar, o que falte la ventana, no detiene la tarea ni cuenta como aplicado: se intenta otra vez con el siguiente cambio.
  - Hay que comprobar que `changes` se emite después de cada decisión, reintento, descarte y final de trabajo, y al añadir y al quitar un proyecto (`add_project` hoy no lo emite).
- **Ventana:** 1120×760, mínimo 640×480, `titleBarStyle: "Overlay"`, `hiddenTitle: true`. En `capabilities/default.json` se añade `core:window:allow-start-dragging`.

## 3. Sistema visual (`ui`)

Los valores exactos son los de la maqueta. En `app.css`, como propiedades de `:root`, con su variante oscura:

| Propiedad | Uso |
| --- | --- |
| `--lienzo`, `--hoja`, `--linea` | fondo de la ventana, superficies, líneas |
| `--tinta`, `--tenue` | texto, texto secundario |
| `--turno`, `--turno-f`, `--turno-t` | **solo** lo que espera al usuario |
| `--maq`, `--maq-f` | trabajo de los agentes |
| `--bien`, `--bien-f` | hecho, correcto |
| `--ojo`, `--ojo-f` | avisos y errores |
| `--cod` | fondo del código |
| `--mas`, `--mas-f`, `--menos`, `--menos-f` | líneas añadidas y eliminadas en un diff |

`--mas` es `#1d7348` sobre `#e2f3e9`; oscuro `#7fd3a3` sobre `#1c3c2d`. `--menos` es `#94452c` sobre `#f8e9e3`; oscuro `#eda58d` sobre `#442c25`. (En la maqueta las eliminadas usan `--turno`; aquí no, para que ese color signifique una sola cosa.)

- **Texto:** el sistema para la interfaz, 14px/1.5; h1 21px, peso 650. `ui-serif, "New York", Georgia, serif` 15.5px/1.6, con máximo 62ch, para lo que se lee antes de decidir: resumen y documentos. `ui-monospace` para rutas, órdenes y salidas.
- **Botones:** normal (borde), `.primary` (tinta) y `.turn` (`--turno`). `.turn` aparece como mucho una vez por pantalla y solo dentro de la barra de decisión. «Descartar» es un botón normal: la confirmación ya protege. Alto mínimo 32px.
- Sin textos en mayúsculas, sin «·» ni «→» como separadores en texto de la interfaz, sin sombras salvo en el diálogo, y sin tarjeta alrededor de cada bloque: la separación la dan el espacio y las líneas.
- Foco visible con un contorno de 2px en `--tinta`. Contraste AA en los dos temas. Ningún estado se distingue solo por el color: siempre hay forma o texto. La única animación es un pulso suave en el paso que trabaja, y se desactiva con `prefers-reduced-motion`.
- **Marco.** `.app-shell` ocupa 100vh sin desplazamiento. Arriba hay una fila propia de 28px con `data-tauri-drag-region`, sobre la barra lateral y el contenido, que deja sitio a los botones de la ventana; nada se superpone a ella. El contenedor de pantalla no tiene relleno ni ancho máximo y usa `min-height: 0; overflow: hidden`; cada pantalla ocupa `height: 100%` y desplaza su propio cuerpo. Lo deja hecho 1.3 en `app.css` y `App.svelte`, con una clase `.screen-legacy` (relleno y desplazamiento) para las pantallas sin migrar. En el grupo 2, `app.css` solo lo toca 2.2; 2.1 usa estilos de componente.
- Mientras existan pantallas sin migrar, `app.css` conserva las propiedades antiguas (`--bg`, `--surface`, `--text`, `--muted`, `--border`, `--accent`, `--accent-text`, `--problem`, `--error`) como alias de las nuevas. La tarea 3.1 las elimina.
- Los avisos (`.notice`) son texto con una línea lateral, no cajas de color.

### Componentes comunes

Todos en `ui/src/lib`, con tests:

- `markdown.ts` + `Markdown.svelte` (`{ source: string; headingOffset?: number }`). El módulo convierte el texto en un árbol y el componente lo pinta con elementos de Svelte. **Nunca `{@html}`.** Admite encabezados `#` a `####`, párrafos, listas con `-`, `*` o números con un nivel de anidación, casillas `- [ ]`, bloques con ```` ``` ````, `código`, `**negrita**` y tablas simples. Los enlaces se ven como texto con su dirección entre paréntesis. Lo no reconocido, incluido el HTML, se ve tal cual. Un marcador sin cerrar no pierde texto. `headingOffset` (1 por defecto) baja el nivel de los encabezados, con tope en h6.
- `Track.svelte` (`{ phase: Phase; resumePhase?: Phase | null; working: boolean }`): la vía. Pasos: Preparar, Proponer, Tu decisión, Implementar, Revisar, Tu decisión, Entregar. Las decisiones son rombos y los demás círculos. `reviewingSpec` cuenta como Proponer; `needsHelp` se sitúa en el paso de `resumePhase`; `delivered` marca todos hechos; `discarded` no muestra la vía. Es una lista ordenada con `aria-label="Progreso"`, `aria-current="step"` en el actual y texto oculto «hecho» en los anteriores. Colores del actual: `--turno` si espera al usuario o necesita ayuda, `--maq` si trabaja, `--tenue` si está en pausa. Con menos de 560px de ancho propio (consulta de contenedor) solo se ve el nombre del paso actual.
- `Tabs.svelte` (`{ tabs: { id: string; label: string }[]; active: string; onSelect }`): patrón ARIA de pestañas con flechas, Inicio y Fin. Se desplaza en horizontal si no caben. La pantalla pone los paneles con `id="panel-<id>"`.
- `DecisionBar.svelte`: pie fijo con `title`, `note?`, `tone: 'turn' | 'work' | 'done' | 'idle'` y los *snippets* `notices?`, `form?` y `actions`. Ocupa como mucho el 55 % del alto de la pantalla; si no cabe, se desplazan los avisos y el formulario, nunca el título ni los botones. Recibe `noticeCount?`: con más de un aviso, muestra junto a los botones «n avisos antes de decidir», fuera de la zona que se desplaza, y esa zona deja ver que continúa (borde y último aviso cortado). El título se anuncia con `role="status"`; la nota, que lleva el cronómetro, no. Los botones bajan de línea en ventanas estrechas.
- `format.ts`: `relativeTime(iso, now?)` («hace un momento» si no llega al minuto, «hace 9 minutos», «hace 2 horas», «ayer», «el lunes» hasta 6 días, «el 3 de noviembre», «el 3 de noviembre de 2025» si es de otro año), `duration(ms)` («850 ms», «12 s», «4 min 12 s», «1 h 5 min») y `cost(usd)` («0,42 USD»; con menos de un céntimo, cuatro decimales; `null`, «desconocido»). Una fecha ilegible devuelve cadena vacía.
- En `phases.ts`: `isWaiting(run)`, `trackStep(phase, resumePhase)`, `runGroup(run)` y `runLine(run)`, donde `run` es `Pick<RunSummary, "phase" | "working" | "taskCount" | "stopped">`. `runLine` es la línea de cada ejecución en las listas:

| Estado | Texto | Grupo |
| --- | --- | --- |
| `awaitingSpec` | Revisa la propuesta | Te esperan |
| `awaitingResult` | Revisa el resultado | Te esperan |
| `needsHelp` | Necesita tu ayuda | Te esperan |
| `preparing` | Prepara el proyecto | En marcha |
| `drafting` | Redacta la propuesta | En marcha |
| `reviewingSpec` | Revisa la propuesta con otro agente | En marcha |
| `implementing` | Implementa la tarea 2 de 3 | En marcha |
| `reviewingDiff` | Revisa el código con otro agente | En marcha |
| `delivering` | Crea la rama | En marcha |
| trabajo con `stopped` | Se detuvo por un error | Te esperan |
| trabajo sin `working` ni `stopped` | En pausa | En pausa |
| `delivered` | Entregada | Terminadas |
| `discarded` | Descartada | Terminadas |

`RunDot.svelte` (mismas propiedades que `runLine`) pinta el estado, decorativo (`aria-hidden`), con una forma distinta para cada uno: rombo lleno `--turno` si espera, círculo lleno `--maq` si trabaja, dos barras `--tenue` en pausa, marca de hecho `--bien` entregada y aspa `--tenue` descartada.

## 4. Pantalla de una ejecución

`RunView.svelte` conserva el control actual (consultas, aprobación ligada al contenido, acciones y errores) y pasa a ocupar todo el alto: cabecera, pestañas, cuerpo con desplazamiento y barra de decisión.

**Cabecera.** h1: `change.title` o, si aún no hay propuesta, la primera línea de la petición, recortada a dos líneas en pantalla. Debajo: «Bug en Ariadna, pedido hace 9 minutos» o «Cambio en …». A la derecha, «Descartar» cuando se puede. Después, la vía. No hay botón de volver: la barra lateral siempre está; con ella oculta (menos de 760px), `App` muestra «Volver a <proyecto>» junto a «Menú». `RunView` recibe `projectName`.

**Pestañas.** Solo aparecen las que tienen contenido, en este orden:

| Pestaña | Contenido | Cuándo |
| --- | --- | --- |
| Resumen | según el estado, abajo | siempre |
| Tareas (n) | título, estado (Hecha, En curso, Sin terminar si nadie trabaja, Pendiente), archivos e instrucciones con formato | hay propuesta con tareas |
| Cambios (n) | lista y diff completo por archivo | esperando el resultado |
| Comprobaciones (n) | `baseline` en `preparing`, `drafting`, `reviewingSpec` y `awaitingSpec`; después, `result.checks` si existe y, si no, `baseline`. El título dice cuál se ve: «Al empezar» o «Con el cambio». Salida desplegable de las fallidas | hay alguna |
| Documentos | los de la propuesta, con formato, cada uno desplegable; el primero abierto | hay aprobación cargada con documentos |
| Revisión (n) | última ronda, bloqueantes primero; n = hallazgos. La de la propuesta hasta `awaitingSpec`; después, la del código si existe y, si no, la de la propuesta | hay revisiones |
| Registro | la petición completa y los sucesos | siempre |

`run.result` no se borra al volver a la propuesta: por eso manda la fase. En `needsHelp` decide `resumePhase`.

Al cambiar de ejecución o de fase se vuelve a «Resumen», salvo entre dos fases de trabajo seguidas, que conservan la pestaña. Los paneles inactivos no se montan; ningún borrador vive en ellos.

**Carga y errores.** `lastError` (salvo en pausa, abajo) y `queryError` con «Reintentar» van encima del cuerpo, en cualquier pestaña. `actionError` va el primero entre los avisos de la barra. En `awaitingSpec` y `awaitingResult`, sin aprobación cargada, la barra (`idle`) muestra «Cargando propuesta…» o «Cargando resultado…», o el error con «Reintentar», y no ofrece aprobar ni pedir cambios; mientras carga, el resumen queda vacío.

**Foco.** Abrir un formulario lleva el foco a su primer campo; «Cancelar» lo devuelve al botón que lo abrió. Tras enviar una decisión, y solo si el foco estaba en la barra, pasa al título de la barra nueva.

**Resumen y barra según el estado:**

*Esperando la propuesta.* Resumen de un bug: «Qué ocurre» (`diagnosis.observed`), «Qué debería ocurrir» (`diagnosis.expected`), «Por qué» (`overview.why`) con un desplegable «La causa en el código» (`diagnosis.cause`), «Qué se va a hacer» (`overview.what`). De un cambio: «Para qué» y «Qué se va a hacer». Sin `overview`: en un bug, «Por qué» muestra `diagnosis.cause` y «Qué se va a hacer» la lista de títulos de las tareas; en un cambio se muestra `proposal.md` con formato (si no está, los títulos de las tareas). Después, si hay `openQuestions`: «He supuesto una cosa» o «He supuesto n cosas», y cada una marcada con una línea lateral `--ojo`. Todos estos textos se pintan con `Markdown`.
Barra (`turn`): «¿Seguimos con este plan?», «Nadie ha tocado tu código todavía.», botones «Pedir cambios» y «Aprobar propuesta».

*Esperando el resultado.* Si hay reproducción, «La prueba de que está arreglado» con dos columnas: «Antes fallaba» (por cada comprobación, su nombre y las líneas de la salida que explican el fallo o, si no se reconocen, las últimas, con la completa desplegable; `output.ts`) y «Ahora pasa» (las mismas comprobaciones con su estado final; si alguna no pasa, el título es «Ahora» y se dice). Los casos de `ReproductionEvidence` actuales (test cambiado después, sin archivo de test propio) se conservan. Después, una frase con las comprobaciones y la revisión: «Pasan 4 de las 5 comprobaciones. `ui: test` ya fallaba antes de empezar.» y «La revisión no ha encontrado problemas.» o «La revisión ha encontrado n, m de ellos bloqueantes.». Después, «Qué se aprobó» (`overview.what`, si existe; se escribió antes de implementar) y, si las hay, «Ajustes posteriores»: los títulos de las tareas añadidas tras la aprobación, por petición del usuario o por la revisión. Después, «Archivos cambiados», con las líneas añadidas y eliminadas de cada uno, su estado si no es modificado y «solo añade líneas» si procede; los de `openspec/` quedan plegados en una línea (`FileList.svelte`); debajo, los tests existentes ampliados (`extendedTests`) en texto secundario, sin destacarlos. Pulsar uno abre «Cambios» con ese archivo desplegado y a la vista.
Barra (`turn`): «¿Lo entregamos?», «Se crea la rama harness/<id> en tu repositorio. Sin push ni merge.», botones «Pedir cambios» y «Crear la rama».

*Trabajando.* Resumen: la petición y la lista de tareas con su estado, si la hay; sin tareas, una frase con lo que está haciendo y lo que vendrá después («Después podrás leer la propuesta y decidir.»). Debajo, el último suceso.
Barra (`work`): título de `runLine`, con «Segundo intento» si lo es; nota con el modelo, la CLI y el tiempo («deepseek-v4.1-flash con OpenCode, 4 min 12 s»). Botón «Pausar», con «Al continuar se repite el paso actual.» como descripción del botón y texto visible.

*En pausa.* Igual que trabajando. Barra (`idle`): «En pausa», «Se conserva el trabajo terminado.», botón `.primary` «Continuar». Con `lastError`, la barra es `turn`: «Se detuvo por un error», el mensaje como aviso y «Continuar» como `.turn`.

*Necesita ayuda.* Resumen: motivo como título y detalle con formato de salida; el aviso de configuración si falló la preparación, con «Abrir configuración del proyecto».
Barra (`turn`): «Necesita tu ayuda», botones «Cambiar modelos», «Corregir la propuesta» (cuando se puede) y «Reintentar» (`.turn`). Los dos primeros despliegan su formulario en la barra, uno solo a la vez. «Corregir la propuesta» muestra «Cancelar» y «Enviar», con comentario opcional como ahora. «Cambiar modelos» muestra «Cerrar» y «Reintentar». Con modelos cambiados, «Reintentar» los usa aunque el formulario esté plegado, y la nota lo dice: «Se usarán los modelos que has cambiado.». Un error en un campo despliega el formulario.

*Entregada.* Resumen: «La rama está en tu repositorio», nombre de la rama, que la rama activa y los archivos no han cambiado, las órdenes, la prueba si la hay, los archivos y el uso en una tabla, una fila por llamada como ahora, con el total y cuántas llamadas no informan del coste. Barra (`done`): «Entregada», nombre de la rama, botón «Copiar órdenes», el único para copiarlas, que confirma con «Órdenes copiadas».

*Descartada.* Resumen: la petición y que el trabajo se ha borrado. Sin barra.

**Avisos junto a la decisión** (*snippet* `notices`): cada uno es una línea con su texto y, si procede, un botón que abre su detalle. Son los que existen hoy: contenido cambiado, hallazgos bloqueantes, con el texto del problema de cada uno («Ver» abre Revisión), comprobaciones que ya fallaban, con sus nombres y que no detectarán errores nuevos («Ver» abre Comprobaciones, con su salida y «Abrir configuración del proyecto»), sin test que demuestre el arreglo, con su motivo; test de la reproducción cambiado, tests existentes modificados («Ver» abre Cambios), archivos binarios («Ver» abre Cambios) y resultado sin verificar. Se muestran todos, en este orden.

**Pedir cambios** despliega un formulario en la barra y pone el foco en él. En la propuesta, un campo. En el resultado, además, dos opciones: «Ajustar el código» (elegida) y «Cambiar lo especificado» («Vuelve a la propuesta y tendrás que aprobarla otra vez.»), cada una con su borrador, como ahora. «Cancelar» lo pliega y conserva el texto; Cmd+Intro envía. Si hay un borrador guardado, el botón dice «Seguir con tu comentario». Con el formulario abierto, la barra solo muestra «Cancelar» y «Enviar».

Archivos: `RunView` reparte en `SpecSummary`, `ResultSummary`, `WorkSummary`, `HelpSummary`, `DeliveredSummary`, `TaskList`, `ChecksList`, `Documents`, `SpecDecision`, `ResultDecision` y `HelpDecision` (`.svelte`). `SpecApproval`, `ResultApproval` y `HelpPanel` desaparecen y sus tests pasan a los nuevos. `DiffView`, `Reviews`, `ReproductionEvidence` y `ConfirmDialog` se adaptan; las propiedades de `ConfirmDialog` no cambian, porque también lo usa la configuración.

## 5. Navegación, proyecto y lo demás

**App.** `App.svelte` carga las ejecuciones con `listRuns()` al empezar, al volver el foco a la ventana y tras cada acción, y cada 2 s mientras alguna trabaje. Las reparte a la barra lateral y a `ProjectView`, que deja de consultarlas. Un aviso que llega durante una consulta la repite al terminar: la respuesta en curso puede ser anterior a la acción. `RunView` avisa con `onRunChanged: () => void` cuando cambia la fase o si trabaja. Un fallo al consultar conserva la lista anterior y se explica en la pantalla del proyecto. Al abrir la app con proyectos se muestra el de la ejecución más reciente o, sin ninguna, el primero; lo mismo al quitar un proyecto si quedan otros.

**Barra lateral** (`--lienzo`, 220px). Cada proyecto, y debajo sus ejecuciones: todas las que esperan, trabajan o están en pausa, y las tres terminadas más recientes. Cada fila es un botón con `RunDot`, el título en una línea y, como texto accesible, su tipo y su `runLine`. Abajo, «Añadir proyecto» y «Agentes y cuentas». Con menos de 760px se oculta y un botón «Menú» la abre encima; mientras está abierta, el resto es `inert`. Escape la cierra y devuelve el foco a «Menú»; elegir algo la cierra y lleva el foco al título de la pantalla.

**Proyecto.** Título, ruta del repositorio en texto secundario, «Parte de la rama main, con 5 comprobaciones», botón «Configuración». Petición como en la maqueta: el campo sin borde interior, con etiqueta accesible y el texto de ayuda como marcador; dentro, el selector Cambio/Bug (botones de opción nativos), «Cmd+Intro» como pista y «Empezar» (`.primary`). Los avisos actuales de configuración sin guardar y sin comprobaciones van debajo, con «Abrir configuración». Las ejecuciones, en los grupos de la tabla; los vacíos no se muestran. Cada fila: `RunDot`, título, `runLine` y «Bug, pedido hace 9 minutos» o «Cambio, …», y en «Te esperan» el botón «Revisar». Las terminadas, de diez en diez con «Ver más». Sin ninguna: «Aquí verás lo que pidas.».

**Configuración.** Pantalla propia con «Volver a <proyecto>» y el formulario actual, en secciones: Proyecto (nombre, repositorio y rama de partida), Preparación (con «Detectar comandos»), Comprobaciones (con el límite de tiempo y el aviso de riesgo), Modelos (con el aviso de envío a proveedores) y Quitar el proyecto. Ningún campo ni aviso actual desaparece. «Cambios guardados.» se ve arriba tras guardar, como `role="status"`. Se guarda con un botón fijo en una `DecisionBar` (`idle`) que solo aparece con cambios: «Hay cambios sin guardar», «Descartar cambios» y «Guardar». Los borradores de configuración se conservan como ahora al salir. Al añadir un proyecto se abre esta pantalla con la detección en marcha.

**Agentes y cuentas.** Los mismos datos, textos y «Volver a comprobar» de ahora, como lista: nombre y versión, sesión, ruta en secundario y problema si lo hay.

**Bienvenida.** Sin proyectos: una frase que diga qué hace, tres pasos (pides un cambio, apruebas el plan, recibes una rama) y «Añadir proyecto».

## Riesgos

- **Perder un aviso al mover contenido a pestañas.** Los avisos se quedan en la barra y hay un test por cada uno.
- **`{@html}` accidental.** Un test comprueba que ningún `.svelte` lo contiene.
- **Ejecuciones antiguas sin `overview`.** Se cubren con tests y con las ejecuciones reales ya guardadas.
