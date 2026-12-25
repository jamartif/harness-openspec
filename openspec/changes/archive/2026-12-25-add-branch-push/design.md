## Git: `crates/workspace/src/push.rs`

- `list_remotes(repo) -> Vec<Remote { name, url }>`: `git remote` y `git remote get-url --push -- <nombre>`. `url` es la dirección limpia: sin usuario ni contraseña si es `scheme://…@…`; en la forma `git@host:ruta` se conserva `git@`. Un remoto sin dirección se omite. `origin` va primero; los demás, por nombre.
- `push_branch(repo, remote, branch, cancel, proc_dir)`:
  - `branch` debe empezar por `harness/`, y `remote` debe estar en `list_remotes`. Si no, error sin ejecutar nada.
  - Orden: `git -C <repo> push --porcelain --no-follow-tags --recurse-submodules=no -- <remote> refs/heads/<branch>:refs/heads/<branch>`, con el entorno de `run_source` (configuración, credenciales y *hooks* del usuario; `GIT_TERMINAL_PROMPT=0`). Nunca `+`, `--force` ni `--set-upstream`: no se toca la configuración del repositorio.
  - Sube la rama tal como está en el repositorio del usuario, aunque le haya añadido commits.
  - Límite: 10 minutos, porque un *hook* puede ejecutar tests.
- Error propio `PushError { reason, detail }`, con `reason`: `Auth`, `Rejected`, `Refused`, `Network`, `Hook`, `BranchMissing`, `TimedOut`, `Cancelled`, `Other`. Se deduce del texto de git y, en la duda, `Other`. `detail` son las últimas 20 líneas de la salida, como mucho 2000 caracteres, con toda aparición de `scheme://usuario:clave@` limpiada, también dentro de los mensajes de git. La orden completa no aparece en el error.

## Enlaces: `crates/workspace/src/hosting.rs`

`web_links(url, branch, base) -> Option<WebLinks { branch, pull_request }>`, función pura. Admite `https://`, `ssh://` y `git@host:ruta`, con o sin `.git`, solo para estos hosts exactos:

| Host | Rama | Pull request |
|---|---|---|
| `github.com` | `https://github.com/O/R/tree/B` | `https://github.com/O/R/compare/BASE...B?expand=1` |
| `gitlab.com` (con subgrupos) | `https://gitlab.com/G/R/-/tree/B` | `https://gitlab.com/G/R/-/merge_requests/new?merge_request[source_branch]=B&merge_request[target_branch]=BASE` |
| `dev.azure.com/ORG/PROY/_git/R`, `ssh.dev.azure.com:v3/ORG/PROY/R` y `ORG.visualstudio.com/PROY/_git/R` | `https://dev.azure.com/ORG/PROY/_git/R?version=GBB` | `https://dev.azure.com/ORG/PROY/_git/R/pullrequestcreate?sourceRef=B&targetRef=BASE` |

Cada componente se codifica: en la ruta se conserva `/`; en la consulta se codifica también. En Azure, `ORG/PROY/R` pueden venir ya codificados (`%20`): no se codifican dos veces. Cualquier otro host, `None`.

## Modelo

`Run.pushed: Option<Pushed { remote, commit, at, links }>`, con `#[serde(default)]`: las ejecuciones guardadas siguen leyéndose. `commit` es el que tenía la rama al subirla.

## Puente (`src-tauri`)

- `push_targets(id) -> Vec<Remote>`: vacío si no hay remotos. `WrongPhase` si la ejecución no está entregada.
- `push_run(id, remote)`: solo entregadas. No usa la reserva del repositorio, para poder subir mientras trabaja otra ejecución del proyecto. Un registro en memoria por ejecución impide dos subidas a la vez (`Busy`) y guarda su cancelación; `shutdown` las cancela y las espera, como hace con las comprobaciones de especificaciones.
- Al terminar bien, carga la ejecución bajo `store.lock`, guarda `pushed` y añade el suceso «Rama subida a <remoto>». Si el candado está ocupado por la limpieza, reintenta durante unos segundos. Si no se puede guardar, la subida cuenta como hecha y se avisa.
- Al fallar, suceso de aviso con el motivo y `AppError` con un mensaje propio por `reason`, más el detalle de git en otra línea. Textos:
  - `Auth`: «Git no ha podido iniciar sesión en «X». Comprueba tu sesión y vuelve a intentarlo.»
  - `Rejected`: ««X» ya tiene esa rama con otro contenido. No se ha sobrescrito.»
  - `Refused` (reglas, permisos o un *hook* del servidor): ««X» no ha aceptado la rama.»
  - `Network`: «No se ha podido conectar con «X».»
  - `Hook`: «Un hook de tu repositorio ha impedido subir la rama.»
  - `BranchMissing`: «La rama ya no está en tu repositorio.»
  - `TimedOut`: «La subida ha tardado demasiado y se ha detenido.»
  - `Cancelled`: «La subida se ha cancelado.»
  - `Other`: «No se ha podido subir la rama.»
- `RunDetails.pushing: bool`, para que la pantalla lo refleje al salir y volver.
- `open_pushed(id, target: "branch" | "pullRequest")`: abre con `/usr/bin/open` el enlace guardado en la ejecución. La interfaz nunca envía una dirección, y antes de abrir se comprueba que empieza por `https://`.

## Interfaz

En la barra de la entrega, junto a «Copiar órdenes»:

| Estado | Título y nota | Acciones |
|---|---|---|
| Hay remotos y no se ha subido | «¿Subo también la rama?» · «`harness/<id>` irá a <remoto> (<dirección>). No se hace merge.» | con varios, un `select` «Remoto»; «Subir rama» como principal |
| Subiendo | «Subiendo la rama…» · remoto | «Subir rama» deshabilitado |
| Falló | la misma pregunta, con el error como aviso encima | «Reintentar» |
| Subida | «Rama subida» · «`harness/<id>` en <remoto>» | «Ver la rama» y «Crear pull request» si hay enlaces |
| Sin remotos, o no se han podido leer | «Entregada», como hoy | — |

- No subir no es una decisión pendiente: no cambia el grupo de la ejecución, ni el icono del Dock ni el color de «te toca».
- El texto «No se hace push ni merge.» de `DeliveredSummary` pasa a «Nada se sube ni se fusiona sin que lo pidas.»; si ya se subió, «La rama está también en <remoto>.».
- «Crear pull request» abre la página del servicio ya rellenada; no crea nada por sí solo.

## Descartado

- `gh`/`glab` para crear la PR: depende de otra herramienta y otra sesión; el enlace sirve sin ellas.
- Subir siempre al entregar: saca código del equipo sin una decisión.
- Fijar el remoto de seguimiento de la rama: cambiaría la configuración del repositorio.
