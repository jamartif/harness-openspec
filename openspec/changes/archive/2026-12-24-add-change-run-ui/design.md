# Diseño: ventana para pedir, seguir y aprobar cambios

## Context

- `crates/core` ofrece `Engine` (`start`, `advance`, `approval_tree`, `decide`, `retry`, `discard`), `Store` (`load`, `list`, `events`…) y el tipo `Run`, serializado en camelCase. Requisitos en `openspec/specs/change-run/spec.md`. `advance` avanza hasta que necesita al usuario; toma un bloqueo por ejecución y se cancela con un `CancellationToken`.
- `crates/core/examples/run.rs` ya enseña cada aprobación en la terminal: sirve de referencia de qué mostrar.
- `src-tauri` tiene un comando, `detect_agents`. `ui` tiene un panel, `AgentPanel.svelte`, con los colores del tema claro y oscuro.
- Una **ejecución** es el recorrido de una petición. **Trabajando** significa que `advance` está en curso en esta app; ese dato no está en `run.json`.

## Goals / Non-Goals

**Goals:** hacer desde la ventana todo lo que hace el programa de terminal; no perder nunca texto ni trabajo; no dejar agentes vivos al salir.

**Non-Goals:** los de la propuesta. Tampoco: varias ventanas, resaltado de sintaxis, ver diffs lado a lado, traducciones, ni borrar ejecuciones del historial.

## Decisions

### `harness-workspace`

```rust
pub struct SourceRepo { pub root: PathBuf, pub branches: Vec<String>, pub current: Option<String> }
pub async fn inspect_source(path: &Path) -> Result<SourceRepo, WorkspaceError>;
pub struct ChangedFile { pub path: String, pub status: ChangeStatus, pub old_path: Option<String>,
    pub only_additions: bool, pub binary: bool }
pub struct DiffSummary { pub commit: String, pub patch: String, pub files: Vec<ChangedFile> }
pub async fn create(root, source_repo, base_branch, run_branch, cancel: &CancellationToken, proc_dir: Option<&Path>) -> …;
pub async fn read_at(&self, commit: &str, path: &str) -> Result<Option<Vec<u8>>, WorkspaceError>;
pub async fn list_at(&self, commit: &str, folder: &str) -> Result<Vec<String>, WorkspaceError>;  // archivos normales
```

`inspect_source` solo lee, con las mismas protecciones que las demás órdenes sobre el origen. `root` es la raíz canónica (`rev-parse --show-toplevel`); `branches`, las locales en orden alfabético; `current`, `None` con HEAD suelto. Errores `NotARepository` (también para un repositorio *bare*) y `NoCommits`.

- **`diff(base)`** pasa a comparar dos commits, `base` y `HEAD`, resuelto una sola vez y devuelto en `commit`. Hoy compara con los archivos de la carpeta, que un proceso suelto podría cambiar sin que cambie la huella. Todas las llamadas actuales ocurren justo tras un commit o un `reset`, así que el resultado es el mismo. `changed_files` sigue mirando la carpeta.
- Las órdenes de diff llevan `-c core.quotePath=false` (rutas con tildes legibles) y `--attr-source=<árbol vacío>`, con el árbol vacío calculado por `git hash-object -t tree /dev/null`. Sin esto, un `.gitattributes` del repositorio con `*.js -diff` ocultaría cambios. Comprobado con el git de este Mac.
- `old_path`: la ruta anterior de un renombrado. `binary`: `--numstat -z` da `-`. `only_additions`: `modified`, al menos una línea añadida, ninguna quitada y el mismo modo de archivo.
- Los tres campos nuevos llevan `#[serde(default)]`, porque hay `run.json` guardados sin ellos.
- `create` pasa el token y `proc_dir` al `clone`, que puede tardar minutos en un repositorio grande: así se cancela al pausar y se limpia tras un cierre forzado. Cancelado: `WorkspaceError::Cancelled`, que el motor trata como cancelación. El resto de órdenes de git son cortas y no cambian.

### `harness-core`

```rust
pub struct ApprovalView { pub run: Run, pub tree: String, pub documents: Vec<Document>, pub patch: Option<String> }
pub struct Document { pub path: String, pub content: String }
impl Engine {
  pub async fn approval_view(&self, id: &str) -> Result<ApprovalView, CoreError>;
  pub async fn clean(&self, id: &str) -> Result<(), CoreError>;   // solo en Delivered; si no, WrongPhase
  pub fn recover(&self) -> Vec<String>;                            // al arrancar; devuelve las entregadas con copia
  pub async fn retry(&self, id: &str, models: Option<Models>, project: Option<ProjectConfig>) -> Result<Run, CoreError>;
}
// ResultSummary gana: #[serde(default)] pub extended_tests: Vec<String>
```

- `approval_view`: solo en `AwaitingSpec` y `AwaitingResult`; en otra fase, `WrongPhase`. No toma el bloqueo, para no provocar falsos `Busy`: carga la ejecución, comprueba que `HEAD` es `run.head`, lee todo de ese commit y vuelve a cargar la ejecución; si ha cambiado entre medias, `StaleApproval`. Incluye `run` para que los hallazgos, las tareas, las comprobaciones y los tests modificados que se muestran sean los de esa misma lectura. `documents`: los archivos de `openspec/changes/<id>/` en este orden: `proposal.md`, `specs/…`, `design.md`, `tasks.md` y el resto por orden alfabético; `path` es relativa a esa carpeta. `patch`: solo en `AwaitingResult`, el diff completo respecto a `base_commit`.
- `modified_tests` deja fuera los archivos con `only_additions`, que pasan a `extended_tests`, y mira también `old_path`: un test renombrado fuera de las carpetas de tests deja de ejecutarse y debe destacarse.
- `clean` toma el bloqueo y borra `workspace/` y `reviews/`; es idempotente. `advance`, que ya tiene el bloqueo, llama a la misma función interna sin volver a tomarlo, justo después de guardar `Delivered`: si el borrado falla, añade un suceso de aviso y devuelve la ejecución entregada.
- `recover` recorre las ejecuciones. En las que están en una fase de trabajo y tienen el bloqueo libre, `kill_leftovers`: tras un cierre forzado, un agente puede seguir gastando cuota aunque nadie pulse Continuar. Con el bloqueo ocupado no toca nada, porque es de otra copia de la app. No cambia ninguna fase.
- `retry` con `project`: solo si la fase a reanudar es `Preparing` y el repositorio es el mismo; si no, `WrongPhase`. Permite corregir un comando de preparación mal escrito sin empezar otra petición.
- `examples/run.rs` usa `approval_view` y muestra `extended_tests` aparte.

### `src-tauri`

Módulos `projects.rs` (lista de proyectos), `runs.rs` (ejecuciones en marcha), `commands.rs` (comandos finos) y `main.rs`. `projects.rs` y `runs.rs` no dependen de Tauri: reciben carpetas, `Arc<dyn AgentRunner>` y `SearchDirs`, y así se prueban sin ventana.

**Datos** en `app_data_dir()`: `projects.json` y `runs/` (el `Store`). `projects.json` se escribe con archivo temporal y rename, permisos 0600. Un mutex cubre leer, comprobar duplicados y escribir; las consultas a git se hacen antes de tomarlo. Si no se puede leer, no se sobrescribe: los comandos de proyectos devuelven el error con la ruta del archivo.

```rust
pub struct Project { pub id: String, pub name: String, pub config: ProjectConfig, pub models: Models }
```

`id` con `new_id()`. `config.repo` es la raíz canónica y no cambia tras el alta. Las ejecuciones de un proyecto son las que tienen `run.project.repo` igual.

**`RunManager`**: guarda, bajo un único mutex que nunca se mantiene durante un `await`, las reservas (`repo → {id opcional, CancellationToken, since, working}`), el último error de cada ejecución y la marca `closing`.

- Toda acción que cambia una ejecución (`start`, `resume`, `decide`, `retry`, `discard`, `clean`) y `remove_project` **reservan primero** el `repo`; si está ocupado o `closing` es cierto, `busy`. Así hay como mucho una por proyecto. `start_run` completa la reserva con el `id` que devuelve `Engine::start`.
- Un guardián con `Drop` libera la reserva en cualquier salida, también con pánico.
- Tras `start`, `resume`, `decide` o `retry` con éxito, la reserva pasa a una tarea en segundo plano que llama a `advance`; mientras dura, `working` es cierto. Un error que no sea `Cancelled` se guarda como último error **en la misma sección crítica** que libera la reserva. El último error se borra al empezar otra acción.
- `get_run`, `list_runs` y `approval_view` no reservan. `get_run` y `list_runs` leen `working` **antes** que el disco: si era falso, lo leído ya es definitivo. Al revés, la ventana podría quedarse en «En pausa» con el trabajo terminado.
- `retry_run` pasa la configuración actual del proyecto cuando la fase a reanudar es `Preparing`.

**Arranque.** Antes de mostrar la ventana, `recover`. Después, en segundo plano, `clean` de las que devuelva.

**Comandos**

| Comando | Argumentos | Devuelve |
|---|---|---|
| `list_projects` | — | `Project[]`, por nombre |
| `pick_folder` | — | ruta o `null` si se cancela; abre el selector de macOS desde Rust |
| `add_project` | `path` | `{project, existing}`; sin comprobaciones, modelos por defecto y rama activa (o la primera) |
| `project_branches` | `id` | `{branches, current}` |
| `update_project` | `project` | `Project`; valida |
| `remove_project` | `id` | —; `busy` si hay una ejecución trabajando |
| `list_runs` | `projectId` | `{items, warnings}`; cada elemento, `{id, createdAt, request, title, phase, working}`, recientes primero. `warnings`: ejecuciones que no se pueden leer |
| `get_run` | `id` | `{run, working, workingSince, lastError}` |
| `run_events` | `id, after` | `{events, total}`: los sucesos desde la posición `after` |
| `approval_view` | `id` | `ApprovalView` |
| `start_run` | `projectId, request` | `id` |
| `resume_run` | `id` | — |
| `pause_run` | `id` | cuando el trabajo ha terminado de verdad |
| `decide_run` | `id, decision` | — |
| `retry_run` | `id, models` (o `null`) | — |
| `discard_run` | `id` | — |

`decision`: `{kind: "approve", tree}` o `{kind: "requestChanges", tree, comment, scope: "code" | "spec"}`. Una petición o un comentario en blanco, `invalid`.

Los errores son `{code, message}`, con `code` entre `busy`, `stale`, `wrongPhase`, `notFound`, `invalid` y `other`, y `message` en español listo para mostrar. `invalid` de `update_project` añade `fields: {[campo]: mensaje}`, con claves `name`, `baseBranch`, `checks.<n>.name`, `checks.<n>.command`, `setup.<n>`, `checkTimeoutSecs` y `models.<función>`. `checkTimeoutSecs` va de 10 a 14400. También son `invalid`: `add_project` con una carpeta sin repositorio, sin commits o sin ninguna rama local, y `retry_run` con un modelo vacío, con las claves `models.<función>` en `fields`.

**Cierre.** En `RunEvent::Exit`, que llega tanto con Cmd+Q como al cerrar la ventana, se marca `closing`, se cancelan todas las ejecuciones y se espera bloqueando hasta 8 s a que terminen. Si no da tiempo, `recover` los limpia en el siguiente arranque. Cerrar la ventana cierra la app.

### `ui`

Sin librerías nuevas y sin `{@html}`. Archivos: `lib/api.ts` (tipos y llamadas), `lib/phases.ts` (textos de fase), `lib/diff.ts` (separar el diff por archivos), `lib/Sidebar.svelte`, `lib/ProjectView.svelte`, `lib/ProjectSettings.svelte`, `lib/RunView.svelte`, `lib/SpecApproval.svelte`, `lib/ResultApproval.svelte`, `lib/HelpPanel.svelte`, `lib/Reviews.svelte`, `lib/ConfirmDialog.svelte`; los colores se mueven de `AgentPanel.svelte` a `app.css`.

- **Barra lateral:** proyectos, «Añadir proyecto» y «Agentes». Sin proyectos, la vista inicial explica qué hace la app y ofrece añadir el primero.
- **Proyecto:** campo «¿Qué quieres cambiar?», botón «Empezar», lista de ejecuciones con su estado, y la configuración en una sección plegable, abierta tras el alta.
- **Ejecución:** petición, estado, tiempo del trabajo actual y, según la fase:

| Situación | Se ve | Acciones |
|---|---|---|
| Trabajando | paso actual y sucesos, el último a la vista. Junto a Pausar: «Se conservan las tareas terminadas; el paso actual empezará de nuevo» | Pausar, que pasa a «Pausando…» hasta que termina |
| Fase de trabajo sin trabajar | «En pausa», y el último error si lo hay | Continuar, Descartar |
| `awaitingSpec` | propuesta | Aprobar, Pedir cambios, Descartar |
| `awaitingResult` | resultado | Aprobar y crear la rama, Ajustar el código, Cambiar lo especificado, Descartar |
| `needsHelp` | motivo, detalle y modelos editables. Si falló la preparación: «Se usará la configuración actual del proyecto», con un enlace a ella | Reintentar, Descartar |
| `delivered` | rama, órdenes, resumen y uso | Copiar |
| `discarded` | aviso | — |

- **Pasos visibles:** Preparar · Proponer · Revisar propuesta · **Tu aprobación** · Implementar (tarea n de m, intento) · Revisar resultado · **Tu aprobación** · Entregar.
- **Actualización:** por consulta, no por eventos de Tauri: cada segundo mientras la ejecución abierta trabaja, y la lista cada 3 s si alguna trabaja. Una consulta no empieza hasta que acaba la anterior, y se descarta su respuesta si el usuario ya está en otra ejecución. Cuando `working` pasa a falso se piden los sucesos una vez más. Es más simple que sincronizar eventos y no puede perder avisos.
- **Aprobar:** la pantalla se pinta solo con la `ApprovalView`, incluido su `run`, y envía su `tree`. Con `stale`, se recarga la vista, se avisa y el usuario decide de nuevo. Mientras se envía, los botones se desactivan.
- **Diff:** un bloque plegable por archivo con sus líneas `+` y `-` distinguidas por color y por el propio signo. Los de `openspec/` empiezan plegados, detrás de los del código. Un archivo de más de 2000 líneas empieza plegado; si el total pasa de 5000, todos. Lo plegado no se dibuja hasta abrirlo y muestra su número de líneas. Los cambios de permisos y los renombrados se ven siempre. Un archivo `binary` indica que su contenido no se puede mostrar, y se avisa de ello junto a los botones. Nunca se recorta en silencio.
- **Destacados:** `modifiedTests` en un aviso junto a los botones de aprobar; `extendedTests`, como línea informativa; las comprobaciones que ya fallaban, señaladas; los hallazgos bloqueantes sin resolver, junto a los botones. Sin comprobaciones: «Este resultado no se ha verificado».
- **Texto escrito por el usuario** (petición, comentarios, configuración): se conserva si la acción falla, al cambiar de vista y al cerrar la app. Se guarda en `localStorage` por proyecto y por ejecución, y se borra al enviarse con éxito.
- **Accesibilidad:** elementos nativos, foco visible, `role="status"` para el progreso y `role="alert"` para los errores, diálogo con `<dialog>`, y ningún significado transmitido solo con color. Contraste AA en ambos temas.

## Risks / Trade-offs

- [Consultar cada segundo relee `events.jsonl`] → son pocos cientos de líneas; se paginará si crece.
- [La app no encuentra `node` o `cargo` al abrirse desde el Finder] → las comprobaciones usan `SearchDirs`, que añade las carpetas habituales. Los gestores de versiones de Node no están cubiertos; la salida del fallo se muestra y se resolverá en el alta asistida.
- [Dos copias de la app abiertas] → el bloqueo por ejecución devuelve `busy`.
- [Las comprobaciones se escriben a mano] → la detección llega en `add-project-onboarding`.
- [Tests que se añaden pueden anular otros, por ejemplo con `test.only`] → se listan en `extendedTests` y el diff está a la vista.
