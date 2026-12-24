## Context

`projects.rs` guarda por proyecto `ProjectConfig { repo, base_branch, setup, checks, check_timeout_secs }`. Los comandos se ejecutan con `/bin/sh -c` desde la raíz de la copia privada y con `CI=true`. La copia parte del último commit de la rama elegida, así que solo cuenta lo que hay en ese commit, no en la carpeta del usuario.

## Decisions

### 1. Reglas fijas, sin agente

Leer manifiestos basta para los casos habituales, es inmediato, no gasta cuota y no envía código antes de que el usuario haya decidido usar el proyecto. Lo que no se reconoce, el usuario lo escribe.

### 2. Lectura

`harness_workspace::source_files(repo, branch, wanted: &(dyn Fn(&str) -> bool + Sync)) -> Result<SourceTree, WorkspaceError>` (async): lista las rutas del commit de la rama con los argumentos seguros que ya usa `inspect_source`, sin escribir nada en el repositorio, y carga el contenido de las que acepta `wanted`, solo archivos normales (no enlaces) de hasta 1 MiB. `SourceTree { paths: Vec<String>, files: BTreeMap<String, Vec<u8>> }`.

`harness_core::suggest(tree: &SourceTree) -> Suggestion { setup: Vec<String>, checks: Vec<Check> }`, función pura, y `harness_core::suggest_wants(path) -> bool`: `package.json`, `Cargo.toml` y `go.mod` en la raíz o en el primer nivel, y `.github/workflows/*.yml|*.yaml`.

### 3. Reglas

Se miran la raíz y después las carpetas de primer nivel en orden alfabético; dentro de cada una, Node, Rust y Go. Se omiten las carpetas `e2e`, `example`, `examples`, `fixtures`, `docs` y `demo`, las que empiezan por punto o guion y las que tengan algo distinto de letras ASCII, cifras, `.`, `_` y `-`: así ningún nombre puede colar una orden. Para una carpeta, el comando va precedido de `cd <carpeta> && `.

**Node** (`package.json`). Si el de la raíz tiene `workspaces` o existe `pnpm-workspace.yaml` en la raíz, solo cuenta la raíz.

| Archivo en la misma carpeta | Preparación | Ejecutar script |
|---|---|---|
| `pnpm-lock.yaml` | `pnpm install --frozen-lockfile` | `pnpm run <script>` |
| `bun.lock` o `bun.lockb` | `bun install --frozen-lockfile` | `bun run <script>` |
| `yarn.lock` con `.yarnrc.yml` | `yarn install --immutable` | `yarn run <script>` |
| `yarn.lock` | `yarn install --frozen-lockfile` | `yarn run <script>` |
| `package-lock.json` | `npm ci` | `npm run <script>` |
| ninguno, con `dependencies` o `devDependencies` no vacías | `npm install` | `npm run <script>` |
| ninguno, sin dependencias | nada | `npm run <script>` |

Se usa la primera fila que coincida. Se proponen como comprobaciones, en este orden, los scripts que existan de `check`, `typecheck`, `lint` y `test`. Se omite un script si contiene `no test specified` o si alguna de sus palabras (separadas por espacios) es `-w`, `--fix` o `--write`, o empieza por `--watch` y no acaba en `=false`: se quedarían esperando o corregirían en vez de comprobar.

**Rust** (`Cargo.toml`). Cuenta el de la raíz. Los de primer nivel cuentan si no hay uno en la raíz, si el de la raíz no tiene `[workspace]`, o si esa carpeta figura en `workspace.exclude`. Comprobaciones:

- Solo para la raíz, formato y clippy **con la orden exacta de su integración continua**: la primera línea de los flujos (en orden alfabético de archivo) que, sin espacios ni los prefijos `- ` y `run: `, empiece por `cargo fmt` o `cargo clippy` y solo contenga letras, cifras, espacios y `-_./=:,`. Si no hay, no se propone: una orden más estricta que la suya fallaría desde el principio.
- `cargo test --workspace`; sin `--workspace` si el manifiesto no tiene `[workspace]`.

**Go** (`go.mod`): `go vet ./...` y `go test ./...`.

**Nombres:** el nombre del script; `formato`, `clippy` y `tests` en Rust; `vet` y `tests` en Go. En una carpeta, `<carpeta>: <nombre>`. Si un nombre ya está en la propuesta, se le añade el primer número libre desde 2: `tests 2`.

Un manifiesto ilegible se ignora: lo demás se propone igual.

### 4. Ventana

- Comando `suggest_commands(id) -> { setup: string[], checks: {name, command}[] }`, con la rama de partida guardada. No guarda nada. Errores como los de `project_branches`.
- La vista `project` de `App.svelte` gana `detectOnOpen: boolean`, verdadero solo tras añadir un proyecto con `existing === false`. Llega hasta `ProjectSettings`, que lo apaga con un callback al lanzar la petición: plegar la configuración o abrirla desde una ejecución no vuelve a detectar.
- Tras añadir un proyecto nuevo se abre su configuración con lo detectado sin guardar y el aviso «Comandos detectados en el repositorio. Revísalos y guarda.» La vista se desplaza hasta la configuración, también al llegar desde una ejecución.
- Botón «Detectar comandos»: añade al final los comandos que no estén ya, comparando el texto sin espacios en los extremos. No quita ni cambia nada. Si un nombre ya existe con otro comando, primer número libre desde 2.
- Si la propuesta viene vacía, siempre «No se han reconocido comandos. Añádelos para que los cambios se verifiquen.» Si trae comandos y todos estaban, «No hay comandos nuevos.»
- Lo detectado cuenta como cambio sin guardar y se conserva como borrador local, igual que lo escrito a mano.
- Una respuesta que llega cuando ya se muestra otro proyecto se descarta. Si el usuario ha escrito mientras tanto, se añade a lo escrito con la misma regla.
- Un error se muestra junto al botón y no impide configurar a mano.
- **Antes de enviar una petición:** junto al botón «Empezar», si hay un borrador de configuración distinto de lo guardado, «Hay cambios de configuración sin guardar: no se usarán.»; si no hay comprobaciones guardadas, «Este proyecto no tiene comprobaciones: el cambio no se verificará.» Ninguno impide enviar.

## Risks / Trade-offs

- **Propone un comando que tarda mucho o falla.** → No se guarda sin confirmarlo, y al aprobar la propuesta se ven las comprobaciones que ya fallaban (`add-bug-workflow`).
- **Una app Tauri puede necesitar la interfaz construida para compilar.** → Se descubre igual, y el usuario añade la construcción a la preparación.
- **Ejecutar comandos de un repositorio desconocido.** → Detectar no ejecuta nada, y el aviso de riesgos está en la misma pantalla.
