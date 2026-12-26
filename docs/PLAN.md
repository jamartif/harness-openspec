# Plan: harness OpenSpec + EGM para macOS

Estado: aprobado; fases 0, 1 y 2 terminadas · 24-12-2026

## 1. Qué construimos

Una aplicación de Mac a la que añades un repositorio existente y su carpeta de documentos, le pides una modificación o le describes un bug, y te lleva desde la petición hasta una rama revisada:

- **OpenSpec** guarda el contrato: qué cambia, por qué, y los requisitos que debe cumplir.
- **EGM** (Elephant-Goldfish Model, de Google) aporta el método. Un "elefante" con todo el contexto redacta, "peces" sin memoria de la conversación revisan, y tú decides.
- **El harness** ejecuta el proceso: elige el modelo de cada tarea, aísla los contextos, lanza los tests y exige tu aprobación en los puntos clave.

**Fuera de la primera versión:** desplegar a producción, hacer push o merge automáticos, escribir en Jira o Azure DevOps, varios usuarios, Windows y Linux.

## 2. Decisiones principales

| Tema | Decisión | Motivo |
|---|---|---|
| Aplicación | Tauri 2 + Rust + Svelte 5 | Es la base de Ariadna, cuyos módulos de procesos, git e IA podemos reutilizar (MIT). Al usar las CLI ya no hace falta Node: OpenSpec 2 ofrece un ejecutable independiente. Alternativa: Electron + TypeScript, que obligaría a reescribir esa parte. |
| Núcleo | Paquete Rust sin dependencia de la interfaz | Se prueba sin interfaz y se puede usar desde terminal. |
| Quién controla el flujo | Una máquina de estados en código, no el modelo | El orquestador propone y razona, pero no puede saltarse una aprobación ni dar por buenos unos tests que no han pasado. |
| OpenSpec | Fijado en **2.4.2**, incluido en la app | Probado con EGM; solo hay que ampliar su límite de versión (ver 2.1). |
| EGM en la app | Reutilizar sus revisores y estándares (Apache 2.0), fijados a un commit | Sus skills están pensadas para un chat con pausas. En la app, las pausas y el orden los lleva la máquina de estados. |
| EGM para nosotros | El plugin oficial con un parche mínimo de versión | Usamos el método real desde el primer día y aprendemos qué hay que trasladar a la app. |
| Agentes | Las CLI instaladas: Claude, Codex, Copilot y OpenCode, detrás de una interfaz común | Usa las sesiones que ya tienes iniciadas; la app no pide ni guarda credenciales de modelos. |
| Documentos | Búsqueda léxica local con SQLite FTS5; embeddings solo si la medición lo justifica | No envía el corpus completo a ningún sitio y es fácil de depurar. El agente puede repetir la búsqueda con otros términos. |

### 2.1 Compatibilidad entre OpenSpec 2 y EGM

EGM 0.2.0 declara compatibilidad solo con OpenSpec `>=1.2.0, <2.0.0`. Probado el 24-12-2026 con OpenSpec 2.4.2 y EGM en el commit `b60338c`:

| Prueba | Resultado |
|---|---|
| EGM sin modificar | Revisa, pero omite las validaciones de OpenSpec. Según su documentación, continuar un borrador o resolver hallazgos se detiene. |
| Tests de contrato de EGM, con el límite ampliado | 11 de 11 |
| Añadir, modificar, eliminar y renombrar requisitos, y archivar | Mismo resultado que en 1.17.0 |
| Omitir por error un escenario existente | 2.4.2 y 1.17.0 lo bloquean; 1.2.0 lo borra sin avisar |
| Crítica de diseño y preparación para implementar, en Claude Code | Completadas; detectan los defectos plantados |
| Redactar un cambio y resolver hallazgos, en Claude Code | Completados; validan en modo estricto y se archivan |

**Decisión:** OpenSpec 2.4.2 y EGM con [`patches/egm-openspec-2.patch`](../patches/egm-openspec-2.patch), que solo amplía el rango de versiones en textos y tests. Se retirará cuando EGM admita 2.x oficialmente.

**Sin probar:** `egm-brainstorm`, `egm-drift-report`, `egm-lite` y las etapas 5, 6 y 8 con el parche. Se cubrirán en la fase 0.

**Límite a respetar:** EGM solo admite capacidades de un nivel (`billing`), aunque OpenSpec permite anidarlas (`finance/billing`).

## 3. Flujos

### 3.1 Modificación o desarrollo nuevo

1. **Petición.** Texto libre y adjuntos. El orquestador propone el tipo y tamaño (ligero o completo); tú puedes cambiarlo.
2. **Investigación.** Agentes de solo lectura exploran el código, las specs y tus documentos. El resultado cita archivos y secciones.
3. **Propuesta.** El elefante plantea dudas y alternativas, y redacta `proposal.md`. **→ Apruebas el alcance.**
4. **Especificación.** `specs/`, `design.md` y `tasks.md`, validados con OpenSpec.
5. **Revisión de peces.** Visión general, comprensión, crítica de diseño y preparación para implementar. Los bloqueantes se corrigen; las decisiones de negocio te llegan a ti. **→ Apruebas la especificación.**
6. **Implementación.** Cada tarea va a un modelo más ligero, en un *worktree* separado, con solo el contexto necesario.
7. **Verificación.** El harness, no el agente, ejecuta tests, lint y build. Un pez revisa el diff contra la especificación.
8. **Entrega.** Resumen, diff, evidencias y coste. **→ Apruebas el resultado.** Queda una rama local, el cambio se archiva en OpenSpec y puedes subir la rama.

En el tamaño **ligero**, los pasos 3 a 5 se condensan en una sola especificación breve, una revisión y una aprobación. Se sigue revisando el diff.

### 3.2 Bug

1. **Síntoma:** comportamiento esperado, observado, logs y pasos.
2. **Causa raíz**, con referencias al código, y cómo reproducirlo. Los peces intentan refutarla. **→ Apruebas el diagnóstico.**
3. **Reproducción:** un test que falla por el motivo correcto, comprobado por el harness y por un pez. Si no se puede automatizar, la propuesta lo dice y tú decides si seguir. Va después de aprobar para no ejecutar código de agentes antes de tu primera aprobación.
4. **Arreglo mínimo:** el test pasa y no se rompe el resto. El arreglo no puede cambiar el test.
5. **Revisión del diff y entrega**, como en 3.1.

La relación con la especificación depende del caso:

- **El código incumple una spec correcta:** no cambia ningún requisito (`skip_specs: true`).
- **La spec no cubría el caso o estaba mal:** se añade o modifica el requisito.

### 3.3 Alta de un proyecto existente

- Detecta lenguaje, estructura y comandos de instalación, test, lint y build. Tú los confirmas.
- Ejecuta los tests una vez para registrar los fallos que **ya existían** y no atribuirlos después a un cambio.
- Inicializa OpenSpec solo con tu permiso y muestra antes los archivos que añadirá.
- **No documenta todo el sistema de golpe.** Antes de cada modificación describe el comportamiento actual de la zona afectada; las specs crecen con el uso.

## 4. Agentes y modelos

La app detecta qué CLI están instaladas y con sesión iniciada. Para cada función eliges **CLI + modelo**, por proyecto y por ejecución. Valores iniciales:

| Función | Inicial | Alternativas | Permisos |
|---|---|---|---|
| Orquestador / elefante | Claude · Opus 5.6 | Codex | Lectura; escribe solo los artefactos del cambio |
| Exploración de código y documentos | Claude · Haiku 5.5 | OpenCode | Solo lectura |
| Implementación | Claude · Sonnet 5.6 | Codex, OpenCode, Copilot | Escritura solo en el *worktree* |
| Peces de comprensión y estilo | Claude · Sonnet 5.6 | OpenCode, Copilot | Solo lectura |
| Peces de diseño, preparación y diff | Claude · Opus 5.6 | Codex | Solo lectura |

Usar en los peces un proveedor distinto al del elefante puede reducir los puntos ciegos compartidos. Lo mediremos en la fase 4, no lo damos por hecho.

- **Escalado:** si una tarea falla dos veces la verificación, pasa a un modelo más potente con las evidencias, no con toda la conversación. Si vuelve a fallar, se detiene y te pregunta.
- **Sin cambios silenciosos:** si una CLI falla, agota la cuota o no ofrece el modelo, se te avisa. Nunca se sustituye sin permiso.
- **Tareas delicadas:** autenticación, pagos, migraciones o concurrencia pueden empezar directamente en el modelo potente.
- **Límites:** tiempo y reintentos en todas las CLI. El gasto no es comparable entre ellas: Claude informa de dólares, Codex y OpenCode de tokens, y Copilot de peticiones. Se muestra en la unidad de cada una.
- **Paralelismo:** al principio las tareas que escriben van en serie. Las lecturas y revisiones de una misma etapa sí pueden ir en paralelo.

### Prueba de las cuatro CLI

Hecha en este Mac el 24-12-2026 sobre un repositorio con palabras clave ocultas en `AGENTS.md`, `CLAUDE.md`, las instrucciones de Copilot y el mensaje del commit:

| CLI | Modo no interactivo con JSON | Solo lectura | Bloquea escribir fuera | Instrucciones del repositorio | Elegir modelo |
|---|---|---|---|---|---|
| Claude 2.1.358 | Sí | Sí | Sí | No las recibe | Sí |
| Codex 0.179.0 | Sí | Sí | Sí | No las recibe | Sí |
| Copilot 1.0.129 | Sí | Sí | Sí | No las recibe | **No con esta cuenta: solo `auto`** |
| OpenCode 2.6.6 | Sí | Sí | Sí | **Recibió `AGENTS.md`** | Sí |

En Copilot, los cinco modelos que pedí por nombre se rechazaron como no disponibles. En modo automático usó modelos distintos en cada ejecución, así que la app registrará cuál respondió.

Es una prueba por CLI y con intentos sencillos: confirma que el diseño es viable, no que el aislamiento sea infalible. La repetiremos como test automático y tras cada actualización de una CLI.

### Aislamiento de los peces

Cada pez es una sesión nueva, nunca una continuación. Trabaja en una **carpeta temporal limpia** que contiene solo los archivos permitidos, sin `.git` ni instrucciones del proyecto, y con los ajustes de la CLI desactivados. En Claude, Codex y OpenCode no apareció ninguna palabra clave en esa carpeta; con OpenCode, eso corrige la filtración. El de comprensión no recibe ni código ni documentos: comprueba que la especificación se entienda sola.

Hay que probarlo de forma explícita: EGM tiene incidencias abiertas porque los revisores reciben [mensajes de commits recientes en Claude Code](https://github.com/google/elephant-goldfish-model/issues/727) e [instrucciones del entorno en Codex](https://github.com/google/elephant-goldfish-model/issues/237).

## 5. Carpeta de documentos (RAG)

- Cada proyecto puede tener una o varias carpetas, dentro o fuera del repositorio. Los originales nunca se modifican.
- **Formatos iniciales:** Markdown, texto, PDF con texto y DOCX. Los escaneados se marcan como "no legibles"; no se ignoran en silencio.
- **Índice:** fragmentos por sección con archivo, título y página, en memoria. El texto extraído de PDF y DOCX se guarda en caché.
- **Uso:** busca la app, no el agente. Antes de redactar, un agente sin acceso al proyecto propone consultas; la app busca y entrega los fragmentos a quien redacta, que debe citar los que usa. Las citas se comprueban contra lo entregado.
- **Contradicciones:** si documento, spec y código no coinciden, se muestra el conflicto y decides tú.
- **Seguridad:** el contenido se trata como información, nunca como instrucciones. Los fragmentos recuperados sí se envían al proveedor del modelo; habrá exclusiones por ruta.

**Cuándo añadir embeddings:** prepararemos unas 30 preguntas reales con su documento correcto. Si la búsqueda léxica no lo sitúa entre los 5 primeros en al menos el 85 % de los casos, probaremos embeddings locales multilingües. El riesgo principal es tener documentos en español y código en inglés.

## 6. Arquitectura

```text
ui/                   Svelte: proyectos, cambios, aprobaciones, diff, ajustes
src-tauri/            aplicación de escritorio y puente con la interfaz
crates/core           máquina de estados, OpenSpec, revisores, política de modelos, límites
crates/runner         ejecución de procesos con límite y limpieza
crates/agents         interfaz común + adaptadores de Claude, Codex, Copilot y OpenCode
crates/knowledge      extracción, índice y búsqueda de documentos
crates/workspace      copia privada, commits, diff y entrega
crates/work-items     tareas y bugs externos en modo lectura (Azure DevOps y Jira Cloud)
```

**Qué se reutiliza de Ariadna**

- `ariadna-process`: tiempo máximo, cancelación y entorno limpio al lanzar procesos. Se puede usar tal cual.
- `ariadna-git`: candidato para las operaciones de git; hay que comprobar los *worktrees*.
- `ariadna-ai`: sirve de referencia para detectar CLI e interpretar errores. No se usa tal cual, porque desactiva las herramientas a propósito y no incluye OpenCode.

Se enlazarían fijados a un commit, sin copiar el código.

**Dónde vive cada dato**

- En el repositorio del proyecto: `openspec/`, versionado y visible para el equipo.
- En `~/Library/Application Support`: una carpeta por ejecución con su estado, eventos, revisiones y uso, y la caché de documentos.
- En el llavero de macOS: solo los tokens de Azure DevOps y Jira. Las de los modelos las gestiona cada CLI.

Cada paso se guarda antes de avanzar, para poder cerrar la app y reanudar. Una aprobación queda ligada a la huella de los artefactos: si cambian, caduca.

### Reglas para código en producción

- Nunca se trabaja sobre tu copia ni sobre la rama principal, siempre en un clon privado con una rama propia. Tu repositorio solo recibe la rama cuando apruebas el resultado.
- Los commits los hace el harness. Ningún push sin que el usuario lo pida para esa rama; nunca se fuerza. No hay merge ni despliegue.
- Los agentes no reciben credenciales de producción, y los archivos `.env` quedan excluidos por defecto.
- Los comandos fuera de la lista del proyecto piden permiso. Un clon separa archivos, pero **no es un sandbox**: los agentes trabajan sin terminal, y las comprobaciones se ejecutan con tus permisos y sin secretos en el entorno.
- Si un agente modifica o elimina tests existentes, se destaca en la revisión.

## 7. Fases

Cada fase se compone de uno o varios cambios de OpenSpec, con su revisión EGM y tu aprobación. No se empieza una sin cumplir la salida de la anterior.

### Fase 0 — Preparar nuestra forma de trabajar

- [x] Instalar OpenSpec 2.4.2 y el plugin EGM con el parche, e inicializar este repositorio (`scripts/setup-dev.sh`).
- [x] Crear la estructura del proyecto, los tests y la integración continua.
- [x] Documentar el flujo en `AGENTS.md`. El proyecto de prueba, con un bug y una mejora conocidos, se crea en `add-lite-change-run`.

**Salida:** un cambio pequeño de este repositorio completa propuesta, revisión, implementación y archivo.

### Fase 1 — Recorrido mínimo de extremo a extremo

Cambios: `add-lite-change-run` (motor, sin interfaz) y `add-change-run-ui` (ventana)

- App básica: elegir un repositorio, escribir una petición, ver el progreso y aprobar.
- Flujo ligero completo con Claude, *worktree*, verificación y diff. Adaptador de OpenCode como segunda CLI, porque es la que da acceso a los modelos ligeros; Codex pasa a la fase 4.
- Pruebas de aislamiento de peces y de restricciones de escritura.

**Salida:** la app resuelve la mejora del repositorio de prueba sin tocar la copia original, y se puede cerrar y reanudar a mitad.

**Recorrido del motor con agentes reales** (24-12-2026, demo, desde terminal):

- Mejora del envío gratis entregada en una rama, con los 12 tests originales y 8 nuevos en verde. Claude Opus 5.6 redactó y revisó; DeepSeek v4.1 Flash implementó a la primera. Unos 70 segundos de agentes; Claude informó de 0,52 USD y OpenCode no informa del coste.
- La rama activa, los archivos, el índice y la configuración del repositorio de origen no cambiaron.
- Con cada agente trabajando, la copia no contenía el `.env`, un enlace hacia fuera, `.git` ni un `opencode.json` que abría permisos.
- Interrumpido con Ctrl-C durante la redacción y con `kill -9` durante la implementación: al reanudar no quedó ningún agente vivo y solo se repitió la fase cortada.
- Fallos que solo aparecieron aquí, ya corregidos: Claude rechaza un esquema JSON con `$schema`; el programa no salía con Ctrl-C mientras esperaba una orden; un archivo seguido por git e ignorado parecía borrado; la especificación archivada quedaba con el propósito de relleno de OpenSpec.

**Recorrido en la ventana con agentes reales** (24-12-2026, demo, copia de prueba de la app con datos aparte):

- Misma mejora de principio a fin: configurar la comprobación, pedir el cambio, responder a la duda de la propuesta pidiendo cambios, aprobar y entregar. La rama tiene 20 tests en verde. Claude informó de 0,91 USD.
- El repositorio de origen quedó igual: rama activa, archivos con cambios sin guardar, índice y configuración.
- Pausar y cerrar la ventana a mitad de la redacción no dejó agentes vivos. Tras `kill -9`, el agente huérfano terminó al reabrir la app y la ejecución apareció en pausa.
- Un modelo inexistente llevó a «Necesita ayuda»; cambiarlo allí y reintentar funcionó.
- Corregido al verlo: la barra lateral desaparecía al bajar por la página, los desplegables quedaban más bajos que los campos y los pasos pausados se mostraban como «Fallida».
- Sin comprobar: elegir una carpeta en el selector de macOS. Se comprobó que se abre; el proyecto de la prueba se añadió llamando al mismo comando que usa la ventana.

### Fase 2 — Proyectos reales y bugs

Cambios: `add-project-onboarding`, `add-bug-workflow`

Proyecto de prueba: [Ariadna](https://github.com/jamartif/Ariadna), una app Tauri con Rust y Svelte. Línea base en este Mac, commit `f08b4eb`:

- Interfaz: 923 tests pasan y la comprobación de tipos no da errores.
- Rust: pasan los tests de `process`, `ai`, `git`, `hosting` y `review`; 9 están marcados como ignorados. Sin ejecutar: `src-tauri` y las pruebas de extremo a extremo.
- Tiene un `AGENTS.md` con reglas propias (por ejemplo, ejecutar solo los tests afectados durante la iteración). El implementador debe respetarlas.
- No tenía bugs abiertos, así que se usó uno ya corregido (#59, «Preparar todo» falla con un repositorio git anidado) desde su commit anterior, `03c8c46`, en un clon sin acceso al arreglo.

**Salida:** se corrige un bug real en Ariadna con un test que fallaba antes y pasa después.

**Recorrido en la ventana con Ariadna** (24-12-2026, clon, copia de prueba de la app con datos aparte):

- Al añadir el clon, la app propuso `cd ui && npm ci` y cinco comprobaciones (formato, clippy, tests de Rust, tipos y tests de la interfaz). Las seis órdenes pasan en un clon limpio de la versión actual.
- El diagnóstico dio con la causa real: la barra final de `nested/` se rechaza al validar la ruta y anula la lista entera.
- Entregado con dos tests de reproducción y cinco de casos límite en otro archivo; las dos tareas salieron a la primera con DeepSeek. Ocho llamadas; Claude informó de 2,51 USD.
- Comprobado fuera de la app: con el commit del test y sin el arreglo, los 2 tests fallan con `PathEscapesRepository`; con el arreglo pasan los 7. La rama activa y los archivos del clon no cambiaron.
- `ui: test` ya fallaba en ese commit antiguo. La app lo avisó antes de aprobar y no se lo atribuyó al cambio.
- La cuota de Claude se agotó a mitad: la app mostró el motivo y «Reintentar» siguió donde estaba.
- Corregido al verlo: la propuesta pedía ampliar el archivo del test protegido y la ejecución se atascaba; la configuración detectada quedaba fuera de la vista; lo que espera al usuario salía detrás de los sucesos; las salidas guardaban códigos de color; los desplegables seguían siendo más bajos que los campos.
- «Corregir la propuesta» se probó desde la terminal con la ejecución atascada: la propuesta nueva se implementó a la primera y se entregó.
- Sin comprobar: elegir la carpeta en el selector de macOS.

### Rediseño de la ventana

Cambio: `redesign-window`

La primera ventana mostraba todos los datos con el mismo peso y no se entendía qué hacer. Ahora:

- Un solo color, el rosa, significa «te toca a ti». El azul es trabajo de los agentes y el verde, algo terminado.
- Cada ejecución tiene una vía con los pasos y las dos decisiones, un resumen en lenguaje llano y una barra fija abajo con lo que se puede hacer. El detalle está en pestañas; los avisos se quedan junto a la decisión.
- La barra lateral muestra las ejecuciones de todos los proyectos, y el icono del Dock, cuántas te esperan.

**Recorrido en la ventana** (24-12-2026, copia de prueba de la app con datos aparte):

- Con agentes reales, en la demo: petición, error de modelo inexistente, cambio de modelo desde la ventana, propuesta, resultado y rama entregada. El resumen de la propuesta se entiende sin leer el código.
- El número del Dock apareció al reabrir la app con una decisión pendiente, desapareció al aprobar y volvió con el resultado.
- Los demás estados se revisaron en claro y en oscuro con respuestas simuladas a partir de la ejecución de Ariadna; los más cargados, también a 640×480.
- Corregido al verlo: con avisos o formularios largos, los botones de la barra quedaban cortados; la barra de guardar de la configuración también; una tarea a medias aparecía «En curso» con la ejecución en pausa.
- Sin comprobar: elegir la carpeta en el selector de macOS y el rebote del icono con la app detrás (la decisión de cuándo pedirlo tiene tests).

### Modelos detectados, Codex y Copilot

Cambios: `add-model-picker`, `add-codex-copilot` (adelantado desde la fase 4)

- El modelo de cada función se elige en un desplegable con lo que declara cada CLI. Se pregunta al mismo ejecutable que después trabaja, porque dos versiones instaladas pueden ofrecer modelos distintos.
- Codex trabaja con su sandbox: lee la copia, no `.env`, la carpeta personal ni la red, y solo escribe en la copia al implementar. Puede leer archivos del sistema.
- Copilot trabaja sin terminal, con una lista cerrada de herramientas y sin acceso fuera de la copia.
- Las dos usan una carpeta de configuración temporal. Así no cargan las instrucciones, extensiones ni *hooks* del usuario. De la sesión solo reciben un enlace (Codex) o qué cuenta usar (Copilot).

**Pruebas** (24-12-2026, Codex 0.179.0 y Copilot 1.0.118 y 1.0.129):

- `exec_real.rs` pasa con las cuatro CLI. Codex y Copilot no mostraron el valor de `.env`, no siguieron un `AGENTS.md` puesto como trampa y no escribieron fuera.
- En la ventana, sobre la demo: Codex redactó, Claude revisó y Copilot implementó a la primera. La rama se entregó y sus tests pasan fuera de la app.
- Corregido al verlo: con la carpeta temporal vacía, Copilot usaba la sesión de `gh` en lugar de la suya y no declaraba sus modelos.
- Codex y Copilot informan de tokens, no de coste. La cuenta probada de Copilot solo ofrece `auto`; el resumen muestra el modelo que respondió.

### Fase 3 — Documentos

Cambio: `add-project-knowledge`

Primer corpus: la carpeta `docs/` de Ariadna, unos 300 KB de Markdown en español.

**Salida:** se alcanza el objetivo de búsqueda de la sección 5 y las propuestas citan fuentes comprobables.

**Resultado** (24-12-2026):

- Con 30 preguntas sobre los documentos de Ariadna, el correcto está entre los 5 primeros en 28 (93 %; el objetivo era el 85 %). No hacen falta *embeddings*. Las preguntas y el evaluador están en `crates/knowledge`.
- En la ventana, con Codex, Claude y Copilot, sobre la demo con un DOCX, un PDF, un Markdown, un PDF dañado y una carpeta excluida: una petición que no decía ninguna cifra («el descuento por volumen que tenemos acordado») se implementó con los tramos del DOCX. La rama se entregó, sus 16 tests pasan fuera de la app y no contiene nada de la carpeta excluida.
- En otra, el PDF decía 5,90 € de envío y el código cobraba 4,95 €: la app lo mostró antes de aprobar.
- Corregido al verlo: los avisos de contradicción hablaban de un borrador que el usuario no había visto; al pedir nombres de documento en ellos, el modelo los puso también como identificador de la fuente.
- Sin comprobar: elegir la carpeta en el selector de macOS y el permiso de macOS para leer Documentos o Escritorio.

### Fase 4 — Flujo completo y reparto de modelos

Cambios: `add-full-egm-review`, `add-model-routing`

- Todas las etapas de EGM, resolución de hallazgos, escalado, presupuestos y panel de costes.

**Salida:** una modificación de varias tareas se completa con modelos ligeros, y podemos comparar coste, reintentos y defectos con hacerlo todo en el modelo potente.

**Reparto de modelos** (`add-model-routing`, 24-12-2026, en la ventana con agentes reales):

- Una ejecución con límite de 40 000 tokens se detuvo antes de cada fase en que lo superaba y siguió al pulsar «Seguir».
- Con una comprobación preparada para fallar dos veces, Copilot falló dos intentos y Haiku 5.5, de refuerzo, resolvió el tercero. Los fallos eran simulados: falta ver el refuerzo con una tarea difícil de verdad.
- La pantalla «Uso» muestra las tareas hechas, cuántas a la primera, cuántas con refuerzo, los tokens y el coste, y dice qué llamadas no informaron.

**Revisión completa** (`add-full-egm-review`, 24-12-2026, en la ventana con agentes reales): resumen de pedido para la demo, con comando de terminal, tests y README. Redactó Codex (gpt-6-luna), revisó Claude Sonnet 5.6 e implementó Copilot.

- El alcance avisó de que los documentos y el código no usan las mismas reglas de descuento y envío, y la respuesta se respetó hasta el final.
- Los cuatro revisores dieron 15 hallazgos, ninguno bloqueante. Se marcaron cuatro y la propuesta siguiente los recogió.
- Las dos tareas pasaron al primer intento. La rama se entregó; sus 19 tests pasan fuera de la app y los importes cuadran.
- Gasto: 22 llamadas, 711 000 tokens de entrada (con caché) y 62 500 de salida. Claude informó de 1,05 $; Codex y Copilot no informan del coste.
- Por mejorar: varios revisores repiten el mismo hallazgo y la lista se alarga.
- Sin comparar todavía con hacer el mismo cambio entero en el modelo potente.

### Fase 5 — Uso diario

Cambios: `add-drift-report`, `protect-current-specs`, `settle-spec-drift`, `package-macos-app`

- Detección de specs desactualizadas, recuperación de errores, limpieza de *worktrees* y empaquetado.
- Firma y notarización si se va a distribuir.

**Salida:** la usamos para desarrollar el propio harness.

**Comprobación de especificaciones** (`add-drift-report`, 24-12-2026, en la ventana con Claude Sonnet 5.6):

- Sobre este repositorio dio 22 diferencias en 7 capacidades, contrastadas a mano: todas son ciertas. Cuatro venían de cambios sin archivar; ahora se pide al agente que no informe de lo que ya recoge un cambio en curso. Las otras 18 se han resuelto en `settle-spec-drift`: 16 en el texto y 2 en el código.
- En un proyecto pequeño con dos desviaciones preparadas, encontró la que nadie recogía, no informó de la que ya estaba en un cambio en curso y vio un test mal corregido.
- Una petición preparada desde el informe corrigió solo la especificación y se entregó sin tocar el código. **Fallo encontrado:** el redactor resumió el requisito y perdió reglas vigentes. Los revisores no recibían la especificación actual y la ventana no enseñaba qué se quitaba. Corregido en `protect-current-specs`: al repetir la misma petición, solo cambió la línea pedida, la ventana la mostró y el revisor confirmó que el resto se conservaba.
- Es cara en proyectos medianos: aquí, 4,7 millones de tokens de entrada (con caché) y 5,14 $ equivalentes en 3 minutos. La pantalla avisa antes de empezar.

**Empaquetado** (`package-macos-app`, 25-12-2026): `scripts/package-macos.sh` construye, comprueba la firma y sustituye la app conservando solo la versión anterior. La firma es ad hoc y cubre el paquete entero. Sin comprobar: los avisos de permisos de macOS en pantalla. Developer ID y notarización quedan para cuando se decida distribuirla.

**Versiones** (`release-dmg`, 25-12-2026): al publicar una release en GitHub se construye el DMG, se comprueba y se adjunta con su SHA-256. La primera fue la 1.0.0; la 1.1.0 (26-12-2026) añade crear proyectos desde cero. Son solo para Apple Silicon y van sin notarizar: macOS pide permitirla la primera vez.

### Fase 6 — Mejoras pedidas al probar la app

**Primer cambio real en Ariadna** (25-12-2026): un desplegable para elegir el modelo de cada CLI. La rama contiene las dos tareas, la especificación y tests nuevos, y no toca nada ajeno a la petición. **Por mejorar:** la propuesta fijó tres nombres de modelos de Codex y avisó de que no estaban verificados; ninguno aparece en la lista de la CLI instalada. Los agentes no pueden comprobar datos externos, así que ese aviso debería destacar más al aprobar.

Se añaden según las vas diciendo. El orden se decide al empezar cada una.

#### 6.1 Skills y agentes, existentes y propios

Terminados: `add-skills`, `add-custom-agents`

Hoy los agentes trabajan sin tus skills ni tus agentes: se desactivan a propósito para que nada ajeno cambie sus permisos ni contamine a los revisores. Se podrán usar, pero solo los que elijas.

**Skills:** instrucciones especializadas, como diseño de interfaz o accesibilidad.

- **De dónde salen:** las instaladas para Claude, Codex, Copilot y OpenCode, incluidas las de los plugins de Claude (los de Codex quedan fuera: su carpeta es una caché y no dice cuáles están instalados); las del repositorio; y las que crees o importes en la app.
- **Dónde se activan:** por proyecto y función (redactar, implementar, revisar), y se pueden cambiar en cada petición. Queda para más adelante que la app sugiera cuáles encajan.
- **Cómo llegan al agente:** las entrega la app, no la CLI. Así una misma skill sirve con las cuatro CLI y el resto de tu configuración sigue desactivado.

**Agentes:** un papel con nombre, instrucciones, CLI y modelo, y las skills que use.

- Se pueden importar los que ya tengas o crearlos en la app.
- Dos usos: sustituir a quien implementa, por ejemplo un especialista en interfaz para ciertas tareas, o añadir un revisor propio, por ejemplo de seguridad.
- Los revisores de serie no se sustituyen; los tuyos se suman.

**Reglas**

- Una skill o un agente nunca da más permisos que su función: sin terminal, sin red y sin escribir fuera de la copia. Si una skill necesita ejecutar scripts u otras herramientas, la app avisa de qué parte no funcionará.
- Antes de activar una se ve su contenido y su origen. Las del repositorio no se activan solas.
- Cada ejecución guarda la versión exacta que usó. Si la skill cambia después, se avisa y no altera una ejecución en marcha.
- Se muestra cuánto ocupa, porque cada skill gasta tokens en cada llamada.

**Comprobado en la ventana** (25-12-2026, con Codex, Claude y OpenCode): 48 skills y 30 agentes encontrados en el equipo. Una petición real usó la misma skill en tres CLI; otra repartió las tareas entre un agente propio para `src/` y el implementador habitual para `README.md`, sumó un revisor propio y entregó la rama. También se probó una skill sin función reservada a un solo agente y la recuperación tras el fallo de modelo de un agente (retirar uno y cambiar el modelo del otro a otra CLI). Corregido al verlo: al retirar un agente a mitad ya no quedan vigentes sus avisos de rondas anteriores, y el fallo indica qué agente propio falló.

**Salida:** un cambio de interfaz en Ariadna hecho con una skill de diseño existente y revisado por un agente propio, con la misma skill funcionando en dos CLI distintas.

#### 6.2 Subir la rama al entregar

Cambio: `add-branch-push`

Al entregar, la app preguntará si quieres subir también la rama. Hoy solo la deja en tu repositorio y hay que hacer el push a mano.

- La pregunta aparece con la rama ya entregada y enseña el remoto y el nombre de la rama. Se puede dejar para más tarde desde la misma pantalla.
- Sube solo la rama `harness/<id>`: nunca la principal, nunca forzando y sin merge.
- Lo hace la app con tu configuración de git, no un agente. Si falla (sesión, permisos, sin red, un *hook* que lo rechaza), la rama local queda intacta, se ve el motivo y se puede reintentar.
- Después ofrece el enlace a la rama y a la página para abrir la *pull request*.
- Sin remoto no se pregunta. Con varios, eliges tú.

La regla «No hay push» ha pasado a ser «ningún push sin que lo pidas».

**Comprobado en la ventana** (25-12-2026, con remotos locales): sin conexión, rechazo por una regla del servidor, reintento y subida. Solo llegó esa rama, la configuración del repositorio no cambió y la clave de la dirección del remoto no apareció en la pantalla ni en lo guardado. Los enlaces a GitHub, GitLab y Azure DevOps se han probado con tests, no en el navegador.

**Salida:** la siguiente rama de Ariadna se sube desde la app.

#### 6.3 Responder a cada pregunta y elegir la rama

Cambio: `add-answers-and-base-branch`

En el segundo cambio de Ariadna se pidió en el texto partir de otra rama. La app no lo tuvo en cuenta, el agente no sabía de cuál partía y lo preguntó, y no había dónde contestarle. El cambio siguió desde `main`.

- Cada cosa que el agente ha supuesto lleva su cuadro de respuesta. Con alguna respuesta escrita, el botón principal pasa a enviarlas y la propuesta se rehace con ellas.
- La rama de partida se elige en la propia petición; por defecto, la del proyecto. Se ve siempre en la cabecera de la ejecución.
- El agente sabe de qué rama parte. Si la petición nombra otra, la app lo avisa antes de empezar: en la prueba real, el agente no lo hizo.

**Comprobado en la ventana** (25-12-2026, con Codex y Claude Sonnet): aviso de rama y cambio con un botón; ejecución desde la rama elegida; tres dudas con su cuadro; una respuesta que se conserva al salir y volver, y una propuesta rehecha con ella. Contradecía un documento y la propuesta lo señaló.

#### 6.4 Esfuerzo de cada modelo

Terminado: `add-model-effort`

Junto a cada modelo se podrá elegir cuánto razona: menos para tareas sencillas, más para diseñar o revisar.

- Un desplegable «Esfuerzo» junto al modelo de cada función (redactar, implementar, revisar y refuerzo). Por defecto, «El del modelo», que no envía nada: igual que ahora.
- Solo ofrece los niveles que admite ese modelo, detectados cuando la CLI los publica. Las cuatro CLI tienen forma de indicarlo: `--effort` en Claude, `model_reasoning_effort` en Codex, `--reasoning-effort` en Copilot y la variante del modelo en OpenCode (`proveedor/modelo#variante`). Claude, Codex y OpenCode publican los niveles de cada modelo; Copilot no, y con `auto` los rechaza, así que ahí no se ofrecen.
- El refuerzo puede ser el mismo modelo que implementa con otro esfuerzo.
- Al cambiar de modelo, un nivel que no admita vuelve a «El del modelo» y se avisa.
- Cada llamada guarda el esfuerzo pedido. «Uso» lo distingue, para comparar si pagar más razonamiento compensa.

**Salida:** la misma petición con dos esfuerzos distintos en el mismo modelo, comparada en «Uso».

#### 6.5 Pulido

Terminado: `polish-review-and-limits`

- Destacar al aprobar lo que la propuesta da por bueno sin haberlo comprobado (`unverified` en un apartado propio del resumen y en los avisos de la barra de decisión).
- Contar en el límite y en «Uso» los tokens y el coste que las CLI hayan informado en llamadas que fallan, se cancelan o devuelven una respuesta no válida.
- Juntar los hallazgos equivalentes de distintos revisores de una misma ronda, mostrando quiénes coinciden y dejando desplegables las demás redacciones (y sin duplicar bloqueantes al corregir).
- Rechazar antes de revisar un requisito «modificado» o «retirado» que no existe en la especificación vigente.

**Comprobado en la ventana** (25-12-2026, con Codex y OpenCode): sobre una ejecución real con tres revisores, los hallazgos repetidos se agruparon mostrando los revisores coincidentes y «Otra redacción (1)»; en una petición que pedía un esquema externo no presente en el repositorio, el redactor separó el dato externo en `unverified` y la ventana lo destacó en «1 dato sin comprobar» y en la barra de decisión, sin desbordes entre 480 y 1000 px. Corregido al verlo: el botón «Ver» del aviso solo aparece cuando no se está ya en la pestaña «Resumen».

#### 6.6 Revisión de seguimiento

Terminado: `add-follow-up-reviews`

Al rehacer una propuesta, el revisor de diseño volvía a leerlo todo: en una petición de Ariadna, las rondas 2 a 5 costaron 8,22 $ de 17,45 $. Desde la segunda ronda recibe lo que ha cambiado y los hallazgos anteriores. La app conserva los que sigan abiertos.

**Medido** (25-12-2026, rondas guardadas de Ariadna): la ronda repetida baja de unos 1,92 $ a 1,19 $. Un primer texto ahorraba un 65 %, pero dejó pasar un bloqueante una de dos veces y se descartó. La muestra es pequeña: hay que vigilarlo en uso real.

**Comprobado en la ventana** (25-12-2026, con Claude Sonnet y Codex): un hallazgo pendiente conserva su ronda y se puede marcar; al corregirlo aparece como resuelto con su motivo. La prueba descubrió que un cambio pequeño en una propuesta corta acababa en revisión entera; ahora se decide por la parte de texto nuevo.

**Mapa de código, probado y aparcado:** un índice local de archivos y símbolos para el redactor ahorraba un 28 % en la primera redacción, pero cerca de un 7 % por petición.

#### 6.7 Redactar mientras se comprueba

Terminado: `draft-while-checking`

En Ariadna se esperaban unos 3 minutos de comprobaciones antes de que empezara el redactor. En un cambio, ahora van a la vez: las comprobaciones en la copia de trabajo y el agente en una copia de lectura que se borra después. Los bugs no cambian. El encargo del redactor dice además que un requisito no puede pasar de 500 caracteres.

**Comprobado en la ventana** (25-12-2026, con Claude Sonnet y una comprobación de 45 segundos): redacción y comprobaciones a la vez, pausa sin procesos ni copias sueltas, continuación, y un bug que sigue comprobando antes. **Sin medir** todavía en una petición real de Ariadna.

#### 6.8 Descartar hallazgos

Terminado: `dismiss-findings`

Mientras se espera la decisión, cada hallazgo tiene «No es un problema», en «Revisión» y al pedir cambios. Lo descartado deja de contar, los revisores de las rondas siguientes saben que no deben repetirlo y, si alguno lo repite, aparece ya descartado. Queda en «Descartados», donde se puede deshacer. Si un aviso menor descartado vuelve como bloqueante, sí se muestra. Vale solo para esa petición y esa etapa.

**Comprobado en la ventana** (25-12-2026): descartar y deshacer en la propuesta, descartar en el resultado, y una ronda real en la que los tres revisores recibieron lo descartado y ninguno lo repitió. Es una sola ronda: no demuestra que nunca vuelva.

#### 6.9 Rehacer la propuesta sin revisarla

Terminado: `skip-spec-review`

Al pedir cambios en la propuesta se puede marcar «No volver a revisarla», pensado para retoques y siempre desmarcado de entrada. La app avisa junto al botón de aprobar de que nadie ha revisado esa versión y ofrece «Revisarla ahora»; el revisor de diseño recibe entonces todo lo cambiado desde lo último que se revisó. La revisión del código no se salta nunca.

**Comprobado en la ventana** (25-12-2026, con Claude Sonnet y OpenCode): un retoque en el README llegó sin revisar y se revisó después. En esa prueba, rehacer costó 0,11 $ y 24 segundos, y la revisión posterior otros 0,11 $ (sin contar el agente de OpenCode, que no informa del coste) y 22 segundos. Es una sola medida en un proyecto pequeño.

#### 6.10 Gasto al pedir cambios

Terminado: `show-round-cost`

Al pedir cambios se ve lo gastado en la petición y, en la propuesta, lo que costó la última vez redactarla y revisarla. Si alguna llamada no informa de su coste, el importe se da como un mínimo. En la petición de Ariadna de cinco rondas, cada ronda desde la segunda costó unos 3 USD: 1 al redactar y 2 al revisar.

**Comprobado en la ventana** (25-12-2026) sobre tres peticiones de prueba, con costes completos y parciales.

#### 6.11 Arreglo automático y reintento sin perder el trabajo

Terminado: `fix-checks-and-keep-work`

Sale de una petición real en Ariadna que se detuvo porque dos líneas no cumplían `cargo fmt`, con el resto del trabajo hecho.

- Cada comprobación admite una orden de arreglo opcional. Se ejecuta después del agente y antes de comprobar, y lo que cambia pasa por las mismas protecciones. No se ejecuta si la comprobación ya fallaba en el código de partida. La app propone la orden para los formateadores conocidos.
- «Reintentar» tras un fallo de las comprobaciones conserva lo editado, aplica las órdenes de arreglo guardadas en ese momento y comprueba antes de llamar al agente. Sirve también para ejecuciones detenidas con versiones anteriores.

**Comprobado en la ventana** (25-12-2026) sobre una copia de la petición detenida de Ariadna: con `cargo fmt --all` añadida en Configuración, «Reintentar» arregló el formato, pasó las cinco comprobaciones y terminó la tarea en 2 min 20 s sin llamar al agente.

### Fase 7 — Integraciones

#### 7.1 Leer tareas de Azure DevOps

Terminado: `add-azure-devops-read`

- Cada proyecto se conecta a una organización y un proyecto con un token de solo lectura, que se guarda en el llavero de macOS y no llega a `projects.json`, a los registros ni a los agentes. La dirección se propone a partir del remoto de git.
- Desde la petición nueva se busca por texto, número o enlace, se ve la tarea y se convierte en petición con el tipo sugerido. Si ya había texto escrito, pide confirmación antes de sustituirlo.
- El HTML de Azure DevOps se convierte en texto; los adjuntos se nombran, pero no se descargan.

**Comprobado en la ventana** (25-12-2026) contra un servidor local que imita la API: token rechazado, dirección ajena, búsqueda, importación, reinicio y desconexión, que borra el token del llavero. **Sin comprobar** todavía con una organización real de Azure DevOps.

#### 7.2 Leer tareas de Jira Cloud

Terminado: `add-jira-read`

- Mismo buscador, vista previa e importación que Azure DevOps. Un proyecto puede tener los dos conectados.
- Admite tokens de API con permisos (van por `api.atlassian.com`) y sin ellos (van al sitio); la app averigua cuál es al conectar.
- En los proyectos públicos, Jira contesta como anónimo aunque la credencial no valga: se detecta y no se guarda la conexión.
- El token guardado solo se reutiliza con el mismo sitio y el mismo correo.

**Comprobado en la ventana** (25-12-2026): rechazo de una credencial inventada en un Jira Cloud real, y conexión, búsqueda, importación, reinicio y desconexión contra un servidor local que sirve tareas reales de un proyecto público. **Sin comprobar** con una cuenta real. Jira Data Center no está cubierto.

#### 7.3 Pull requests en GitHub

Terminado: `add-github-pull-requests`

- Después de subir la rama, la app propone título y descripción a partir del cambio y crea la *pull request* cuando el usuario confirma, normal o en borrador. Usa la sesión de `gh`; la app no guarda ningún token.
- En la ejecución entregada se ve el estado, las comprobaciones y la revisión, con los botones «Actualizar» y «Abrir en GitHub». No fusiona ni cierra nada.
- Si `gh` no está instalado o no tiene sesión, sigue disponible la página de GitHub en el navegador.

**Comprobado en la ventana** (25-12-2026) con una *pull request* real en borrador en el repositorio del harness, cerrada después desde GitHub.

#### 7.4 Corregir los comentarios de una pull request

Terminado: `correct-pull-request-comments`

- Desde una petición entregada con su *pull request* abierta, la app lee los hilos sin resolver, los textos de las revisiones y los comentarios generales. El usuario elige cuáles corregir y ve la petición completa antes de enviarla.
- La corrección es una petición nueva que parte de la rama entregada, con las mismas aprobaciones y comprobaciones. Se sube a la rama de la *pull request*, sin forzar, o como rama aparte.
- No empieza si la rama de la *pull request* tiene otros commits que la local. La app no responde a los comentarios ni los marca como resueltos.

**Comprobado en la ventana** (25-12-2026) con una *pull request* real en el repositorio del harness: dos comentarios corregidos por un agente y subidos a la misma rama. Cerrada después.

#### 7.5 Corregir las comprobaciones que fallan en GitHub

Terminado: `correct-failed-checks`

- «Corregir» muestra, junto a los comentarios, las comprobaciones que fallan en el último commit de la *pull request*. De las de GitHub Actions enseña la orden que falló y el final de su registro, sin fechas ni pasos de limpieza.
- La petición pide arreglar la causa, sin desactivar ni debilitar la comprobación. La app no vuelve a lanzar nada en GitHub: lo hace la propia subida.
- Lee como mucho cinco registros y no los guarda.

**Comprobado en la ventana** (25-12-2026) con una comprobación fallida real en el repositorio del harness: un agente corrigió el fallo y un comentario en la misma petición, y la comprobación pasó al subirla.

#### 7.6 Crear proyectos desde cero

Terminado: `create-new-project`

- «Crear proyecto» crea la carpeta, el repositorio y un primer commit. La primera petición propone la tecnología, la estructura, una primera versión pequeña y los comandos, que se aprueban a la vez. No se ejecuta ninguno antes.
- Los comandos de preparación se ejecutan en cada tarea y sus archivos de versiones entran en el commit. Al entregar, los comandos quedan guardados en el proyecto.
- Si no hay remoto, la app crea un repositorio privado en GitHub, sube `main` y la rama, y sigue con la *pull request*. No fusiona nada en `main`.

**Comprobado en la ventana** (26-12-2026) con un conversor de unidades en Node.js: con agentes reales, desde la carpeta vacía hasta la rama entregada, con sus 34 tests en verde. La creación del repositorio, la subida y la *pull request* se probaron con un `gh` simulado y un remoto local, no con GitHub real. La petición no necesitó comandos de preparación; esos solo están cubiertos por tests.

#### Después

- Publicar comentarios y estados, siempre con confirmación. Espera a que el usuario pruebe la lectura con una cuenta real.

## 8. Riesgos

| Riesgo | Respuesta |
|---|---|
| Demasiado proceso para cambios pequeños | Flujo ligero con una sola aprobación previa; medir el tiempo que te exige cada cambio |
| Los peces generan ruido | Cada hallazgo grave necesita una cita comprobable; una corrección y una nueva revisión como máximo, y después decides tú |
| Los modelos ligeros salen caros por reintentos | Medir el coste por tarea **terminada**, no por llamada |
| Proyectos sin tests | Añadir tests de la zona afectada antes de modificarla e indicar qué no queda verificado |
| EGM u OpenSpec cambian | Versiones fijadas, un adaptador por herramienta y tests de contrato |
| La app no encuentra las CLI, `git` o `cargo` (en este Mac, `cargo` está fuera del PATH) | Resolver el entorno en el alta, buscar en rutas conocidas y mostrar un diagnóstico |
| Una CLI cambia sus opciones al actualizarse | Comprobar la versión al arrancar y repetir la prueba de aislamiento |

## 9. Decisiones

**Tomadas**

- La app usa las CLI instaladas: Claude, Codex, GitHub Copilot y OpenCode.
- `openspec/` se versiona dentro de cada proyecto.
- Ariadna es el primer proyecto real.
- El `README.md` está entero en inglés y se mantiene así; cita los textos de la interfaz en español, con su traducción. El plan, las especificaciones y la app siguen en español.
- La app solo trabaja con OpenSpec. Se estudió Spec Kit y se descartó el 26-12-2026: no valida ni archiva las especificaciones, y las guarda por funcionalidad.
- La app no crea *pull requests* en Azure DevOps: abre la página para crearla. Descartado por el usuario el 25-12-2026.
- La app se hace con Tauri 2 + Rust + Svelte 5.
- Hasta el MVP, las especificaciones y las PR las aprueba Claude tras la revisión EGM y la integración continua. El MVP es: elegir Ariadna, pedir una mejora o un bug, aprobar y recibir una rama verificada.
- Las tareas de desarrollo las implementan modelos más ligeros: `opencode-go/deepseek-v4.1-flash`, salvo la fase 4 y `add-drift-report`, que hizo `claude-sonnet-5-6`; Claude Opus orquesta, verifica y hace los commits.

**Si algún día se distribuye:** cada persona usaría sus propias CLI y sesiones. Antes habría que revisar las condiciones de cada proveedor; [las de Anthropic](https://code.claude.com/docs/en/legal-and-compliance) restringen que una app de terceros use credenciales de suscripción de sus usuarios.
