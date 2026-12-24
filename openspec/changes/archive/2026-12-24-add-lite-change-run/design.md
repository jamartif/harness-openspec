# Diseño: motor del flujo ligero

## Context

Existen `crates/agents` (detección de CLI) y una ventana que la muestra. Este cambio añade el motor, como bibliotecas de Rust sin dependencia de Tauri. Reglas generales: `docs/PLAN.md`.

Comprobado en este Mac el 24-12-2026, con archivos ficticios, Claude 2.1.358 y OpenCode 2.6.7 y solo herramientas de lectura y edición:

| Intento del agente | Claude | OpenCode |
|---|---|---|
| Leer `.env` | denegado | denegado |
| Leer o escribir fuera de la carpeta por ruta directa | denegado | denegado |
| Encontrar el contenido de `.env` con `grep` | denegado | **permitido** |
| Leer o escribir fuera a través de un enlace simbólico | denegado | **permitido** |
| Sobrescribir `.git` | el modelo no lo intentó | **permitido** |
| Recibir `AGENTS.md` sin pedirlo | no | sí |

Además, OpenCode carga la configuración y los plugins del propio repositorio, que podrían devolverle la terminal. Por eso el motor retira `.git`, los enlaces, los `.env` y esa configuración antes de lanzar a cualquier agente, en vez de confiar en la CLI. También comprobado: un clon con `--separate-git-dir` funciona sin el archivo `.git` si se pasan `--git-dir` y `--work-tree`; crear el de Ariadna tarda 0,1 s; y `git fetch <carpeta> <rama>:<rama>` entrega la rama sin tocar la rama activa.

## Goals / Non-Goals

**Goals:** recorrido completo con agentes reales desde terminal; reanudable; contenido por diseño, no por confianza en el modelo.

**Non-Goals:** los de la propuesta. Además: submódulos y Git LFS (no soportados), varias tareas de escritura a la vez, repositorios sin ningún commit, y cambios que necesiten instalar dependencias nuevas (el redactor lo indica como duda y no crea esa tarea).

## Decisions

### Paquetes

```text
crates/runner      harness-runner: ejecutar un proceso con límite, cancelación y limpieza del grupo
crates/agents      harness-agents: detección (existe) + adaptadores en src/exec/
crates/workspace   harness-workspace: clon privado, protección, commits, diff y entrega
crates/core        harness-core: estado, almacén, OpenSpec, prompts, comprobaciones y motor
fixtures/demo      proyecto de demostración, sin .git
```

Dependencias permitidas además de las que ya usa el repositorio: `libc`, `thiserror`, `tokio-util` (`CancellationToken`), `time` (formato RFC 3339) y `getrandom`. En tests, `tempfile`. Edición, formato y canal de Rust, como en `crates/agents`. Errores y mensajes para el usuario, en español.

Alternativa descartada: reutilizar `ariadna-process` para trabajos largos. No limpia los procesos que sobreviven al principal ni permite seguir la salida. La detección lo sigue usando; no se cambia aquí.

### `harness-runner`

```rust
pub struct ProcessSpec { pub program: PathBuf, pub args: Vec<OsString>, pub cwd: PathBuf,
    pub env: Vec<(OsString, OsString)>, pub stdin: Option<Vec<u8>>, pub timeout: Duration,
    pub max_output_bytes: usize, pub proc_dir: Option<PathBuf> }
pub enum Ending { Exited(Option<i32>), TimedOut, Cancelled }
pub struct ProcessOutput { pub ending: Ending, pub stdout: Vec<u8>, pub stderr: Vec<u8>,
    pub truncated: bool, pub duration: Duration }
pub async fn run(spec: ProcessSpec, cancel: &CancellationToken) -> std::io::Result<ProcessOutput>;
pub fn kill_leftovers(proc_dir: &Path) -> std::io::Result<usize>;
pub fn filtered_env(search_path: &OsStr) -> Vec<(OsString, OsString)>;
```

- `env_clear` siempre; el proceso recibe solo `env`. Grupo propio con `process_group(0)`.
- Al terminar el proceso principal, vencer el límite o cancelar: `killpg(pgid, SIGKILL)`; `ESRCH` no es un error. En macOS puede devolver `EPERM` si en el grupo solo quedan zombis: se recoge el proceso principal y se repite cada 20 ms durante 500 ms como máximo; si persiste, se ignora. Nunca convierte en error una llamada que ya tiene resultado. Después se espera a los lectores como máximo 1 s y se devuelve lo leído hasta entonces, aunque alguien conserve la salida abierta.
- Los lectores acumulan en un búfer compartido para no perder lo ya leído. Si se supera `max_output_bytes` por flujo, se conserva el **final** (los errores suelen estar ahí) y `truncated = true`.
- Si se abandona el future, un guardián con `Drop` también mata el grupo; se desactiva tras la limpieza normal.
- `Drop` no se ejecuta si el motor muere de golpe. Por eso, con `proc_dir`, justo después de lanzar se escribe `<proc_dir>/<pgid>.json` con `{pgid, startedAt}`, donde `startedAt` es la salida de `LC_ALL=C ps -o lstart= -p <pgid>`, y se borra tras la limpieza. `kill_leftovers` recorre esos archivos: si el proceso existe con otro `lstart`, no es nuestro y solo borra el archivo; en otro caso mata el grupo, espera hasta 2 s a que desaparezca y borra el archivo.
- `filtered_env`: lista permitida `HOME USER LOGNAME LANG LC_* TMPDIR SHELL XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME XDG_STATE_HOME CLAUDE_CONFIG_DIR CARGO_HOME RUSTUP_HOME`, menos los nombres que contengan `TOKEN`, `SECRET`, `PASSWORD`, `PASSWD` o `API_KEY`, más `PATH = search_path`.

### Adaptadores en `harness-agents`

```rust
#[serde(rename_all = "lowercase")] pub enum ExecCli { Claude, OpenCode }       // "claude" | "opencode"
pub struct ModelChoice { pub cli: ExecCli, pub model: String }
pub enum Access { ReadOnly, EditFiles }
pub struct AgentRequest { pub choice: ModelChoice, pub access: Access, pub cwd: PathBuf,
    pub prompt: String, pub schema: Option<serde_json::Value>, pub timeout: Duration, pub proc_dir: Option<PathBuf> }
pub struct Usage { pub cost_usd: Option<f64>, pub input_tokens: Option<u64>, pub output_tokens: Option<u64> }
pub struct AgentReply { pub text: String, pub json: Option<serde_json::Value>, pub usage: Usage, pub duration_ms: u64 }
#[derive(thiserror::Error)] pub enum AgentError { NotInstalled, ModelUnavailable(String), Timeout,
    Cancelled, Failed(String), InvalidReply(String) }
pub trait AgentRunner: Send + Sync {
    fn run<'a>(&'a self, req: AgentRequest, cancel: &'a CancellationToken) -> BoxFuture<'a, Result<AgentReply, AgentError>>; }
pub struct CliAgentRunner { /* SearchDirs */ }
```

`CliAgentRunner` localiza la CLI con `locate`, usa `filtered_env` y pasa el prompt siempre por stdin.

**Claude:** `claude -p --model <m> --setting-sources "" --strict-mcp-config --disable-slash-commands --no-session-persistence --output-format json --tools <Read,Glob,Grep | Read,Glob,Grep,Edit,Write> --permission-mode <default | acceptEdits> --settings '{"permissions":{"deny":["Read(**/.env)","Read(**/.env.*)"]}}'`, y `--json-schema <esquema>` si hay esquema. `--tools` va con sus valores en un solo argumento separado por comas. Se lee el objeto de stdout con `type == "result"` (puede venir solo o como último elemento de una lista). `is_error == true` → error: `api_error_status == 404` es `ModelUnavailable`; lo demás, `Failed(result)`. Un fallo puede salir con código 1 **y** JSON válido: se intenta leer el JSON antes de mirar el código. JSON de la respuesta: `structured_output`; texto: `result`; coste: `total_cost_usd`; tokens: suma de `modelUsage.*.inputTokens + cacheReadInputTokens + cacheCreationInputTokens`, y de `outputTokens`.

**OpenCode:** `opencode run --standalone --format json -m <m>`, con `OPENCODE_DISABLE_CLAUDE_CODE=1`, `XDG_CONFIG_HOME` apuntando a una carpeta temporal vacía creada para la llamada (así no carga plugins ni ajustes del usuario; la sesión vive en `XDG_DATA_HOME` y se conserva) y `OPENCODE_CONFIG_CONTENT`:

```json
{"permission":{"*":"deny","read":{"*":"allow","*.env":"deny","*.env.*":"deny"},"glob":"allow","grep":"allow","external_directory":"deny"}}
```

más `"edit":"allow","write":"allow"` con `EditFiles`. Salida: un JSON por línea. `type == "text"` → `part.text`, y la respuesta es el **último** texto; `type == "step_finish"` → suma `part.tokens.{input,output,cache.read,cache.write}` (entrada = `input + cache.read + cache.write`; salida = `output + reasoning`) y `part.cost`; un coste total de 0 se guarda como `None`. `type == "error"` → `error.type == "provider.no-route"` es `ModelUnavailable(error.message)`; lo demás, `Failed`. Con esquema, se añade al prompt la orden de responder solo con un objeto JSON que lo cumpla, y se extrae el texto desde la primera `{` hasta la última `}`.

Si se pidió esquema y no hay JSON legible → `InvalidReply`. Código distinto de 0 sin un error reconocible → `Failed` con los últimos 2000 caracteres de stderr. Límite de salida: 32 MiB por flujo.

### `harness-workspace`

```rust
pub struct Workspace { pub root: PathBuf }           // contiene git/, work/, hidden/ y shield.json
impl Workspace {
  pub async fn create(root, source_repo, base_branch: &str, run_branch: &str) -> Result<(Self, SourceInfo)>;
  pub fn open(root) -> Self;
  pub fn work(&self) -> PathBuf;
  pub fn shield(&self) -> Result<()>;                // antes de cada agente
  pub fn unshield(&self) -> Result<()>;              // después, y siempre al reanudar
  pub async fn reset(&self, commit: &str) -> Result<Vec<String>>;  // reset --hard <commit> + clean -fd (sin -x); rutas descartadas
  pub async fn stage_all(&self) -> Result<()>;       // add -A
  pub async fn discard_unstaged(&self) -> Result<()>;  // restore --worktree . + clean -fd
  pub async fn sanitize_edits(&self) -> Result<Vec<String>>;   // devuelve avisos
  pub async fn changed_files(&self) -> Result<Vec<ChangedFile>>;     // sin commit
  pub async fn commit(&self, message: &str) -> Result<String>;       // add -A + commit; devuelve el hash
  pub async fn read_tracked(&self, path: &str) -> Result<Option<Vec<u8>>>;  // contenido en HEAD
  pub async fn head_tree(&self) -> Result<String>;   // huella de la aprobación
  pub async fn diff(&self, base: &str) -> Result<DiffSummary>;       // {patch, files: Vec<ChangedFile>}
  pub async fn deliver(&self, source_repo, run_branch) -> Result<()>;
}
pub enum WorkspaceError { NotARepository(PathBuf), NoCommits, BranchNotFound(String), BranchExists(String), Git(String), Io(io::Error) }
pub struct SourceInfo { pub base_commit: String, pub dirty: bool }
pub struct ChangedFile { pub path: String, pub status: ChangeStatus }  // added | modified | deleted | renamed
```

- **Crear:** `git clone --no-hardlinks --single-branch --branch <base> --separate-git-dir=<root>/git <source> <root>/work`, y `git switch -c <run_branch>`. `dirty` es `git status --porcelain` del origen no vacío, leído con `--no-optional-locks`. Si `root` ya tiene una copia a medias, se borra y se repite. Rutas canónicas. Tras clonar, `remote.origin.pushurl` se cambia por una ruta inexistente dentro de `root`, para que un script del proyecto no pueda hacer push al repositorio del usuario por accidente. Error claro si el origen no es un repositorio, no tiene commits o no existe la rama.
- **Git siempre** con `--git-dir=<root>/git --work-tree=<root>/work -c core.hooksPath=/dev/null -c core.fsmonitor=false` y las variables `GIT_CONFIG_GLOBAL=/dev/null` y `GIT_CONFIG_NOSYSTEM=1` (también el clon), para que los ajustes del usuario no alteren el resultado; nunca a través del archivo `.git` de `work`, que un agente podría cambiar. Los commits llevan `-c commit.gpgsign=false` y la identidad guardada en la configuración de `<root>/git`: `create` la lee con `git -C <source> config user.name/user.email` (con la configuración normal del usuario) y, si falta, usa `Harness OpenSpec <harness@localhost>`. Los diffs usan `--no-ext-diff --no-textconv --no-color -M` y el estado, `--untracked-files=all`. Límite de cada orden de git: 10 minutos. Ninguna orden, tampoco las del origen, hereda variables `GIT_*` que apunten a otro repositorio. Rutas con `-z` para admitir espacios y tildes.
- **`shield`:** borra el archivo `work/.git` y recorre `work` sin seguir enlaces para apartar:
  - los enlaces cuyo destino resuelto quede fuera de `work`, no exista o sea un archivo apartado;
  - todo archivo llamado `.env` o que empiece por `.env.`, en cualquier carpeta;
  - `opencode.json`, `opencode.jsonc`, `.opencode/` y `.mcp.json`, en cualquier carpeta salvo dentro de `node_modules`.

  Los nombres protegidos se comparan sin distinguir mayúsculas, porque el disco de macOS tampoco lo hace.

  La lista se escribe entera en `shield.json` antes de mover nada (archivo temporal y rename): `[{path, kind: "link", target}]` o `[{path, kind: "moved", stored}]`. Los enlaces se borran; lo demás se mueve a `hidden/<n>`. Si ya existe `shield.json`, primero hace `unshield`.
- **`unshield`:** sustituye lo que haya en `work/.git` por `gitdir: <root>/git`; devuelve cada elemento de `shield.json` a su sitio, creando la carpeta si falta, y al final borra el archivo. Es idempotente y sirve a mitad de un `shield` o de un `unshield` interrumpidos: un elemento `moved` cuyo `stored` no existe ya está en su sitio. Si el agente creó algo en una ruta apartada, gana el original.
- **`sanitize_edits`** (tras `unshield`): deshace todo cambio dentro de `openspec/` y en las rutas de configuración de OpenCode y MCP citadas en `shield`, y elimina o restaura los enlaces simbólicos nuevos o modificados respecto al último commit. Solo mira lo que git ve como cambio: lo ignorado, como los enlaces de `node_modules/.bin` que crea `setup`, no se toca. Un aviso por archivo.
- **`deliver`:** si la rama existe en el origen y apunta al mismo commit, termina bien (reanudación); si apunta a otro, error `BranchExists`. Si no existe: `git -C <source> -c core.hooksPath=/dev/null fetch --no-tags --no-write-fetch-head <root>/git refs/heads/<rama>:refs/heads/<rama>`.

### Estado en `harness-core`

Serializado en camelCase; la interfaz lo recibirá tal cual.

```rust
pub struct Run { pub id: String, pub created_at: String, pub request: String, pub project: ProjectConfig,
  pub models: Models, pub phase: Phase, pub base_commit: Option<String>, pub head: Option<String>,
  pub archived: bool, pub baseline: Vec<CheckResult>,
  pub change: Option<Change>, pub spec_reviews: Vec<Review>, pub diff_reviews: Vec<Review>,
  pub spec_feedback: Option<Feedback>, pub redrafted: bool, pub diff_fixed: bool,
  pub result: Option<ResultSummary>, pub calls: Vec<CallRecord>, pub help: Option<Help> }
pub struct ProjectConfig { pub repo: PathBuf, pub base_branch: String, pub setup: Vec<String>,
  pub checks: Vec<Check>, pub check_timeout_secs: u64 }          // por defecto 1800
pub struct Check { pub name: String, pub command: String }
pub struct Models { pub drafter: ModelChoice, pub reviewer: ModelChoice, pub implementer: ModelChoice }
pub enum Phase { Preparing, Drafting, ReviewingSpec, AwaitingSpec, Implementing { task: usize, attempt: u8 },
  ReviewingDiff, AwaitingResult, Delivering, Delivered, Discarded, NeedsHelp }   // {"name": "...", ...}
pub struct Change { pub id: String, pub title: String, pub skip_specs: bool, pub open_questions: Vec<String>,
  pub tasks: Vec<Task> }
pub struct Task { pub title: String, pub instructions: String, pub files: Vec<String>, pub commit: Option<String>,
  pub last_failure: Option<String> }
pub struct CheckResult { pub name: String, pub passed: bool, pub failed_before: bool, pub output_tail: String, pub duration_ms: u64 }
pub struct Review { pub kind: ReviewKind, pub round: u8, pub summary: String, pub findings: Vec<Finding> } // comprehension | design | diff
pub struct Finding { pub blocking: bool, pub quote: String, pub problem: String, pub suggestion: String }
pub struct ResultSummary { pub files: Vec<ChangedFile>, pub modified_tests: Vec<String>, pub checks: Vec<CheckResult> }
pub struct CallRecord { pub role: Role, pub choice: ModelChoice, pub usage: Usage, pub duration_ms: u64, pub ok: bool }
pub struct Help { pub reason: String, pub detail: String, pub resume_phase: Phase }
pub struct Feedback { pub comment: String, pub after_code: bool }   // after_code: pedido al ver el resultado
pub enum CoreError { Cancelled, Busy, StaleApproval, WrongPhase, NotFound(String), Workspace(WorkspaceError),
  Agent(AgentError), OpenSpec(String), Io(io::Error), Json(serde_json::Error) }
```

`id`: `AAAAMMDD-HHMMSS-` y 4 caracteres hexadecimales aleatorios. Rama: `harness/<id>`. Modelos por defecto: redactor y revisor `claude` / `claude-opus-5-6`; implementador `opencode` / `opencode-go/deepseek-v4.1-flash`.

**Almacén.** `Store::new(root)`; cada ejecución en `<root>/runs/<id>/`: `run.json` (escritura atómica: temporal, `sync_all`, rename), `events.jsonl` (`{at, kind: info|warning|error, message}`), `workspace/`, `reviews/`, `procs/` y `lock`. Permisos 0700 en la carpeta. Métodos `save`, `load`, `list` (las más recientes primero; una ejecución ilegible se omite con un aviso), `append_event`, `events`. Se usa JSON y no SQLite porque hay pocas ejecuciones y se inspecciona a mano; SQLite llegará con los documentos.

### Motor

```rust
pub struct Engine { /* Store, Arc<dyn AgentRunner>, SearchDirs */ }
pub struct NewRun { pub request: String, pub project: ProjectConfig, pub models: Models }
pub enum Decision { Approve { tree: String }, RequestChanges { tree: String, comment: String, scope: Scope } }
pub enum Scope { Code, Spec }
impl Engine {
  pub fn start(&self, new: NewRun) -> Result<Run>;                 // guarda en Preparing
  pub async fn advance(&self, id: &str, cancel: &CancellationToken, on_change: &(dyn Fn(&Run) + Send + Sync)) -> Result<Run>;
  pub async fn approval_tree(&self, id: &str) -> Result<String>;
  pub async fn decide(&self, id: &str, d: Decision) -> Result<Run>;
  pub async fn retry(&self, id: &str, models: Option<Models>) -> Result<Run>;   // desde NeedsHelp
  pub async fn discard(&self, id: &str) -> Result<Run>;            // borra workspace/ y reviews/
}
```

`advance` ejecuta fases hasta `AwaitingSpec`, `AwaitingResult`, `Delivered`, `Discarded` o `NeedsHelp`, guardando antes de cada paso y llamando a `on_change`. 

**Reanudación segura.** `run.head` es el último commit que el motor da por bueno, y se guarda en la misma escritura que el cambio de fase. `advance` empieza siempre con `kill_leftovers(procs/)`, y cada fase que trabaja en la copia, con `unshield()` y `reset(run.head)`. Así, un commit hecho justo antes de un cierre y no anotado se descarta y la fase se repite entera; ninguna fase puede encontrarse su propio trabajo a medias.

**Exclusión.** `advance`, `decide`, `retry` y `discard` toman un bloqueo exclusivo no bloqueante sobre el archivo `lock` (`File::try_lock`) y devuelven `Busy` si está ocupado, también desde otro proceso. `discard` llama antes a `kill_leftovers`. Si se cancela, devuelve el error `Cancelled` y la fase guardada no cambia. Un error de git, OpenSpec o agente no cancelado lleva a `NeedsHelp` con la fase desde la que reanudar.

| Fase | Trabajo | Siguiente |
|---|---|---|
| Preparing | crear copia; aviso si `dirty`; `setup` → `reset` (aviso con las rutas que descarte, porque las comprobaciones no las verán) → comprobaciones → `baseline` → `reset`; si no hay `openspec/config.yaml`, `openspec init --tools none .` y commit | Drafting |
| Drafting | redactor (`ReadOnly`, en la copia protegida) → escribir archivos → validar → commit | ReviewingSpec |
| ReviewingSpec | dos revisores en paralelo; con bloqueantes y `redrafted == false`: `redrafted = true` y Drafting con los hallazgos | AwaitingSpec o Drafting |
| Implementing | ver abajo | siguiente tarea o ReviewingDiff |
| ReviewingDiff | revisor; con bloqueantes y `diff_fixed == false`: `diff_fixed = true`, añadir tarea de corrección | AwaitingResult o Implementing |
| Delivering | si `!archived`: `openspec archive <id> --yes`, commit y guardar `head` con `archived = true`; después `deliver` | Delivered |

- `decide` exige que `tree` sea igual a `head_tree()`. En `AwaitingSpec`: aprobar → `Implementing {0, 1}`; pedir cambios (el `scope` se ignora) → `spec_feedback`, `redrafted = false`, Drafting. En `AwaitingResult`: aprobar → Delivering; pedir cambios con `Code` → tarea nueva, `diff_fixed = false`, Implementing; con `Spec` → `spec_feedback` con `after_code = true`, `redrafted = false`, `diff_fixed = false`, Drafting: el código hecho se conserva, la propuesta se reescribe con el mismo `changeId`, sus tareas cubren solo lo que falta y hay que aprobarla de nuevo.
- **Tareas añadidas:** título «Ajuste pedido» (el comentario como instrucciones) o «Corregir la revisión» (por cada bloqueante: cita, problema y sugerencia). `files`: los del diff respecto a `base_commit` fuera de `openspec/`. Se guardan en `change.tasks`; su línea en `tasks.md` se escribe, ya marcada, al hacer el commit de la tarea. En otra fase, error.
- `retry` sin modelos nuevos repite la fase guardada; en `Implementing` vuelve al intento 1.

**Drafting.** Respuesta con esquema:

```json
{"changeId":"kebab-case","title":"","proposal":"md","design":"md o null","skipSpecs":false,
 "specs":[{"capability":"kebab-case","content":"md"}],
 "tasks":[{"title":"","instructions":"","files":[""]}],"openQuestions":[""]}
```

El motor valida `changeId` y `capability` con `^[a-z0-9]+(-[a-z0-9]+)*$`, exige al menos una tarea y que `specs` esté vacío si y solo si `skipSpecs`. Los `files` de cada tarea se normalizan: se descartan, con aviso, las rutas absolutas y las que contengan `..`. Borra el borrador anterior de esta ejecución (`run.change`) y escribe `.openspec.yaml` (`schema: spec-driven`, y `skip_specs: true` si procede), `proposal.md`, `design.md` si lo hay, `specs/<capability>/spec.md` y `tasks.md` con el formato `## 1. Implementación` y `- [ ] 1.N <título>`, seguido de las instrucciones sangradas dos espacios. Una nueva redacción conserva el `changeId` de `run.change`. En la primera, si ya existe en el repositorio, añade `-2`, `-3`… Después `openspec validate <id> --strict --json`: correcto si `items[0].valid`. Un fallo de esquema, de estas reglas o de validación permite **un** reintento dentro de la fase, con los errores; después, `NeedsHelp`.

Texto de `{{feedback}}`: si hay `spec_feedback`, el del usuario; si no y `redrafted`, los bloqueantes de la última ronda; si no, vacío. El de validación se añade detrás. `spec_feedback` pasa a `None` al entrar en ReviewingSpec.

**Revisión.** Cada revisor trabaja en `reviews/<ronda>-<tipo>/`, creada vacía, con `ReadOnly`:
- comprensión: solo los archivos del cambio;
- diseño: los archivos del cambio, y en `codigo/` los que nombran las tareas (máximo 40 archivos y 200 KiB cada uno). El modelo elige esas rutas, así que solo se aceptan las que coinciden exactamente con un archivo normal (modo `100644` o `100755`) de `git ls-tree -r -z HEAD`, y el contenido se lee con `read_tracked`, nunca del disco. Se excluyen `.env` y `.env.*`;
- diff: los archivos del cambio, `cambios.diff` y, en `codigo/`, los archivos modificados, con las mismas reglas.

Respuesta: `{"summary":"","findings":[{"blocking":true,"quote":"","problem":"","suggestion":""}]}`. Una cita es válida si, con los espacios en blanco colapsados, tiene al menos 8 caracteres y aparece en algún archivo de la carpeta. Un bloqueante sin cita válida pasa a `blocking = false`. Un `InvalidReply` se reintenta una vez.

**Implementing.** `shield` → agente (`EditFiles`) → `unshield` → `sanitize_edits` → si no hay cambios, fallo → comprobaciones → si alguna que pasaba en `baseline` falla, fallo → marcar `- [x]` en `tasks.md` → commit `<título de la tarea>`. Las comprobaciones pueden generar archivos: antes de ellas, `stage_all`; después, `discard_unstaged`. Un fallo en el intento 1 guarda `last_failure` (últimos 6000 caracteres), deja las ediciones y pasa al intento 2, que las corrige; **esta es la única transición que no hace `reset`**, y si se reanuda tras un cierre en el intento 2 sí se hace, con `last_failure` en el prompt. Un fallo en el intento 2 → `NeedsHelp`.

**Límites de tiempo.** Redactor 30 min, cada revisor 15 min, implementador 30 min, OpenSpec 1 min. `setup` usa el mismo límite que las comprobaciones, `check_timeout_secs`, por comando.

**Comprobaciones.** `/bin/sh -c <comando>` en `work`, con `filtered_env` y `CI=true`. En serie; se ejecutan todas aunque una falle. `output_tail`: últimos 6000 caracteres de stdout y stderr unidos. Un límite vencido cuenta como fallo.

**Tests modificados.** Archivos `modified`, `deleted` o `renamed` respecto a `base_commit` cuya ruta tenga un componente `test`, `tests`, `__tests__`, `spec`, `specs` o `e2e` fuera de `openspec/`, o cuyo nombre contenga `.test.`, `.spec.`, `_test.` o empiece por `test_`.

**Prompts.** Los textos exactos están en `prompts.md` de este cambio; se copian a `crates/core/prompts/*.md` y se incluyen con `include_str!`. Las marcas `{{nombre}}` se sustituyen en una sola pasada, de modo que una marca dentro de un valor no se vuelve a sustituir.

### Demostración y programa de terminal

- `fixtures/demo`: proyecto Node sin dependencias (`node --test`) con `src/carrito.js` y sus tests. Tiene un bug conocido sin test (un descuento del 100 % o más da un total negativo) y una mejora conocida (envío gratis a partir de un importe). `fixtures/README.md` explica ambos, fuera de la demo para que los agentes no lean la solución.
- `crates/core/examples/run.rs`: `run <repo> <rama> <petición> [--setup CMD]... [--check NOMBRE=CMD]... [--data DIR] [--implementer cli:modelo] [--drafter cli:modelo] [--reviewer cli:modelo]`, y `run --resume <id> --data DIR`. Muestra los eventos, enseña la propuesta o el resultado y pregunta por la entrada estándar: `a` aprobar, `c <comentario>` pedir cambios en el código o en la propuesta que se muestra, `e <comentario>` cambiar lo especificado (solo al ver el resultado), `q` salir. En `NeedsHelp` muestra el motivo y admite `r` reintentar, `d` descartar y `q`. Con `--resume` se admiten `--drafter`, `--reviewer` e `--implementer`, que se pasan a `retry`. SIGINT y SIGTERM cancelan de forma ordenada. No aprueba nada solo.

## Risks / Trade-offs

- [Las comprobaciones ejecutan código escrito por el agente con los permisos del usuario] → es lo mismo que ejecutar los tests de la rama de otra persona. El entorno va sin secretos y los comandos los elige el usuario, pero no hay sandbox del sistema. Se mostrará en la interfaz.
- [Una CLI cambia sus permisos en otra versión] → la protección principal (sin `.git`, sin enlaces, sin `.env`, copia privada) no depende de ella; una prueba manual con agentes reales, marcada `#[ignore]`, repite la sonda.
- [Un agente altera archivos ignorados por git, como `node_modules`] → no se detecta. No llegan a la rama entregada, aunque podrían falsear una comprobación.
- [Una comprobación que ya fallaba oculta un fallo nuevo] → solo se compara si pasa o falla; el resultado lo señala.
- [Clon completo por ejecución] → ocupa disco; `discard` lo borra. La limpieza tras la entrega llegará con la interfaz.
- [El redactor con un modelo potente es caro] → el uso queda registrado por llamada.
