## Contexto

`push_run` sube `harness/<id>` y guarda `Run.pushed { remote, commit, at, links }`. `web_links` ya reconoce GitHub en la dirección del remoto. Los ejecutables se buscan con `harness_agents::{SearchDirs, locate}`, porque una app abierta desde el Finder no hereda el `PATH` de la terminal, y se lanzan con `harness_runner`.

## Decisiones

1. **`crates/workspace/src/github.rs`**, sin saber nada de ejecuciones:
   - `GitHubRepo { owner, name }` y `github_repo(url) -> Option<GitHubRepo>`: solo `github.com`, con el mismo análisis que `web_links` (HTTPS, SSH y `git@`). `slug()` da `owner/name`.
   - `GhCli { program: PathBuf, search_path: OsString }`.
   - `find_pull(cli, repo, head, cancel, proc_dir) -> Result<Option<PullRequest>, GhError>`: `gh pr list --repo github.com/<slug> --head <head> --state all --limit 20 --json number,url,state,isDraft,reviewDecision,statusCheckRollup,isCrossRepository`. Descarta las que vienen de un fork; entre las demás prefiere una abierta y, si no, la de número mayor.
   - `create_pull(cli, repo, NewPull { head, base, title, body, draft }, cancel, proc_dir) -> Result<PullRequest, GhError>`: primero `find_pull`; si hay una **abierta**, la devuelve sin crear otra. Si no, `gh pr create --repo … --head=… --base=… --title=… --body-file -` (más `--draft`), con la descripción por la entrada estándar, y vuelve a buscar. Si `gh` crea pero la búsqueda posterior falla, devuelve la PR con el número y la URL que imprimió `gh` y sin comprobaciones: una PR creada nunca se presenta como un fallo.
   - Se rechaza una `head` que no empiece por `harness/`.
   - Carpeta de trabajo temporal y vacía, nunca el repositorio del usuario. Entorno: `filtered_env`, más `GH_CONFIG_DIR` y `XDG_CONFIG_HOME` si existen, `GH_PROMPT_DISABLED=1`, `GH_NO_UPDATE_NOTIFIER=1` y `NO_COLOR=1`. Límite de 60 s.
2. **`PullRequest`** (en `harness-workspace`, `camelCase`): `number: u64`, `url`, `state: open | closed | merged`, `draft: bool`, `review: Option<approved | changesRequested | required>`, `checks: PullChecks { passed: u32, pending: u32, failed: Vec<String> }`. La URL solo se acepta si es exactamente `https://github.com/<slug>/pull/<número>`, sin distinguir mayúsculas en el slug.
   - `statusCheckRollup` mezcla `CheckRun` (`name`, `status`, `conclusion`) y `StatusContext` (`context`, `state`). Pasan `SUCCESS`, `NEUTRAL` y `SKIPPED`; están pendientes las que no han terminado (`status` distinto de `COMPLETED`, o `PENDING`/`EXPECTED`); el resto fallan. Campos desconocidos o ausentes no rompen la lectura.
3. **`GhError { reason, detail }`**, con `reason`: `NotInstalled`, `Auth`, `NoAccess`, `NoChanges`, `BaseMissing`, `Network`, `TimedOut`, `Cancelled`, `Other`. `gh` sale con código 4 si falta la sesión. El detalle pasa por la misma limpieza que el de git y además oculta lo que parezca un token de GitHub (`gh?_…`, `github_pat_…`).
4. **`Run.pull_request: Option<PullInfo>`** (se omite si falta), con `PullInfo { #[serde(flatten)] pull: PullRequest, repo: String, checked_at: String }`. Es lo último que se supo, no una verdad permanente.
5. **Texto propuesto**, `pull_request_text(run) -> (title, body)` en `crates/core/src/pull_request.rs`, puro. Título: el del cambio. Cuerpo en Markdown, omitiendo las secciones vacías:
   - «## Por qué» y «## Qué cambia»: `overview.why` y `overview.what`; sin resumen, el cuerpo de la propuesta no se copia.
   - «## Tareas»: una línea por tarea con su título.
   - «## Comprobaciones»: una línea por comprobación del resultado, `- \`orden\`: pasa | falla | falla, igual que antes del cambio`, según lo que guarda `CheckResult`.
   - «## Para revisar»: «Tests existentes modificados:» y la lista, si los hay.
   - No incluye la petición original, los modelos, los costes, los hallazgos ni rutas de este equipo.
6. **Comandos.**
   - `pull_request_draft { id } -> { title, body, repo, base, head, problem }`. Solo mira datos locales. `problem` es `notInstalled` o nulo.
   - `create_pull_request { id, title, body, draft }`, sin valor de vuelta. Título vacío o de más de 256 caracteres, o cuerpo de más de 60.000: datos no válidos.
   - `refresh_pull_request { id }`, sin valor de vuelta.
   - Solo en `Delivered`, con `pushed` y un remoto de GitHub; si no, error explicado. El repositorio se saca de la dirección actual del remoto al que se subió. Crear y actualizar usan la misma marca de trabajo en curso que la subida (una acción de red por ejecución), se cancelan al cerrar la app y guardan bajo el cerrojo de la ejecución como `save_pushed`. Sucesos: `Info` «Pull request #N de <slug> creada o enlazada», `Warning` con el motivo si falla crear. Actualizar no añade sucesos.
   - Si al actualizar ya no se encuentra ninguna, se conserva lo guardado y se explica.
   - `open_pushed` con `pullRequest` abre la guardada si existe.
   - Ningún agente recibe acceso a estas acciones.
7. **Ventana**, en la barra de «Rama subida»:
   - Remoto de GitHub sin PR guardada: «Crear pull request» abre un formulario en la barra con «Título», «Descripción», la casilla «Crear como borrador» (desmarcada), y la línea «Se publicará en <repo>, de <head> a <base>, con tu sesión de GitHub.». Botones «Cancelar» y «Crear». Lo escrito se conserva si falla o se cancela, mientras no se cambie de ejecución.
   - Con `problem = notInstalled`, en lugar del formulario: «Para crearla desde aquí instala la CLI de GitHub (gh) e inicia sesión con gh auth login.», y «Abrir en el navegador».
   - Con PR guardada: título de la barra «Pull request #N», nota con el estado y las comprobaciones («Abierta · 3 comprobaciones pasan y 1 está en marcha · Aprobada»), y botones «Abrir en GitHub» y «Actualizar». Las comprobaciones que fallan se listan en un aviso con sus nombres. Se actualiza sola al abrir la ejecución, una vez, si está abierta; un fallo de esa actualización automática no se muestra.
   - En otros servicios, todo como ahora.
   - Un error de `gh` se muestra como los de la subida, con «Detalle de gh», y «Abrir en el navegador» sigue disponible.

## Riesgos

- Publicar algo que no debía verse. Se enseña el texto entero y el repositorio antes, y no se copia la petición original.
- Se crean dos PR por pulsar dos veces: la marca de trabajo en curso y la búsqueda previa lo evitan.
- Repositorio que es un fork: la PR se crea en el propio fork, que es donde está la rama. Para el repositorio original queda el navegador.

## Descartado

- API de GitHub con un token propio: obligaría a crear y guardar otro secreto cuando `gh` ya tiene la sesión.
- Fusionar desde la app: es una regla del harness no hacerlo.
- GitHub Enterprise: se puede añadir cuando haga falta.
- Traer los comentarios de la revisión para corregirlos: es el siguiente paso natural y va aparte.
