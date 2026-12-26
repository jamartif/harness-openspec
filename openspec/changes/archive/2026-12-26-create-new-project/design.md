## Contexto

`RunKind` distingue `Change` y `Bug`. Una ejecución usa `run.project` (copia de `ProjectConfig`): `prepare` ejecuta su `setup` y las comprobaciones de partida, y `finish_attempt` ejecuta sus `checks` tras cada tarea. En un proyecto nuevo no existen todavía ni el código ni los comandos.

## Decisiones

### 1. Repositorio local (`crates/workspace/src/new_repo.rs`)

`pub async fn create_repo_folder(parent: &Path, name: &str) -> Result<PathBuf, NewRepoError>`.

- `name`, recortado: de 1 a 100 caracteres, sin `/`, `\`, `:` ni controles, y sin empezar por `.` o `-`.
- `parent`: carpeta existente que no esté dentro de un repositorio git.
- `<parent>/<name>` no existe o es una carpeta vacía (un `.DS_Store` no cuenta).
- Crea `README.md` (`# <name>` y salto de línea) y `.gitignore` con: `.DS_Store`, `.env`, `.env.*`, `!.env.example`, `node_modules/`, `dist/`, `build/`, `target/`, `.venv/`, `__pycache__/`, `*.pyc`, `coverage/`.
- `git init`, rama `main` (con `symbolic-ref`, para no depender de la versión de git) y un commit «Crear el proyecto», sin hooks ni firma. Autor: el de la configuración de git o, si falta, `Harness OpenSpec <harness@localhost>`, igual que en la copia privada.
- Si algo falla, borra solo lo que ha creado; nunca una carpeta que ya existía.
- `NewRepoError`: `InvalidName`, `ParentMissing`, `InsideRepository(PathBuf)`, `NotEmpty(PathBuf)`, `Io(io::Error)`, `Git(String)`. Devuelve la ruta canónica.

### 2. Repositorio en GitHub (`crates/workspace/src/{github.rs,push.rs}`)

- `pub async fn create_github_repo(cli: &GhCli, repo: &Path, name: &str, cancel, proc_dir) -> Result<(), GhError>`: `gh repo create <name> --private --source=<repo> --remote=origin`, sin `--push`. `name`: de 1 a 100 caracteres de `[A-Za-z0-9._-]`, sin empezar por `-` ni `.`; si no, `GhReason::Other`. Nuevo `GhReason::NameTaken` si la salida contiene «already exists».
- `pub async fn push_base_if_empty(repo: &Path, remote: &str, branch: &str, cancel, proc_dir) -> Result<bool, PushError>`: comprueba el remoto en la lista, `git ls-remote --heads -- <remote>`; si ya tiene ramas devuelve `false` sin subir nada; si no, sube `refs/heads/<branch>:refs/heads/<branch>` sin forzar y devuelve `true`. `branch` pasa la misma validación que `target` en `push_branch`. `push_branch` no cambia: sigue aceptando solo `harness/`.

### 3. Motor (`crates/core`)

- `RunKind::Project` (`"project"`). Respeta la profundidad elegida, como `Change`.
- **Preparación**: no ejecuta `setup` ni comprobaciones, no avisa de que falten, `baseline` vacío y sin comprobaciones pendientes. Lo demás, igual.
- **Herramientas** (`engine/tools.rs`): `installed_tools(dirs) -> String`, una línea `- nombre: versión` por cada una encontrada: `node`, `npm`, `pnpm`, `yarn`, `bun`, `deno`, `python3`, `uv`, `cargo`, `go`, `java`, `mvn`, `gradle`, `dotnet`, `ruby`, `bundle`, `php`, `composer`, `swift`. La versión es la primera línea no vacía de `--version` (`go version` para `go`), con 5 s de límite y todas a la vez; si falla, solo el nombre. `/usr/bin/java` no cuenta: en macOS es un aviso para instalar Java. Sin ninguna: «- Ninguna conocida». `node` y `cargo` solo cuentan si su versión responde.
- **Borrador**: `DraftOutput.commands: Option<DraftCommands>`, con `setup: Vec<String>` y `checks: Vec<Check>`. El esquema lo pide (obligatorio, estricto, `fix` de tipo `string` o `null`) solo para `Project`. Reglas, solo para `Project`: `commands` presente, entre 1 y 8 comprobaciones, hasta 5 comandos de preparación, nombres no vacíos ni repetidos, y cada orden no vacía y en una sola línea. Debe haber al menos una tarea y `skipSpecs` es `false`. En otros tipos, `commands` presente es un error.
- Un borrador válido sustituye `run.project.setup` y `run.project.checks` (recortados; un `fix` vacío pasa a `None`).
- `write_draft` añade a `proposal.md` la sección `## Commands`: los comandos de preparación y las comprobaciones con su orden y su arreglo, en bloques de código con una valla más larga que cualquier serie de comillas invertidas del texto. Así los ven los revisores. Si el texto del agente ya trae esa sección, se sustituye.
- Prompts nuevos `draft-project.md` y `scope-project.md`, ya escritos, con las marcas `request`, `feedback`, `documents`, `scope` (solo el primero) y `tools`. Los usan `drafting` y `scoping` si el tipo es `Project`.
- **Implementación**: en `finish_attempt`, antes de `apply_fixes`, un `Project` ejecuta en orden `run.project.setup` con `check_timeout_secs`. Los archivos que creen, como el de versiones bloqueadas, pasan a formar parte de la tarea; los que `.gitignore` excluye, no. Después se aplica `sanitize_edits`. Si un comando falla, el intento falla con «La preparación «<comando>» falló:» y su salida, y el agente lo corrige como cualquier otro fallo.
- El prompt del implementador recibe, en la marca `reproduction`, una nota para `Project`: es un proyecto nuevo, los comandos de preparación que se ejecutarán antes de comprobar, que cree los manifiestos con las dependencias que pide la tarea y que no escriba a mano los archivos de versiones bloqueadas.
- **Reintento**: `Engine::retry` no aplica la configuración recibida si el tipo es `Project` y no se reintenta desde la preparación.

### 4. Puente (`src-tauri`)

- `Project.fresh: bool` (ausente si es `false`): creado por la app y sin su primera versión entregada.
- `create_project(parent, name)`: crea el repositorio y lo da de alta con `fresh`. 
- `start_run`: en un proyecto `fresh` solo admite `project`; en los demás, `project` se rechaza.
- Al entregarse una ejecución `Project`, si el proyecto sigue `fresh`: guarda sus `setup` y `checks` y quita `fresh`. Se repasa también al arrancar, por si la app se cerró en ese momento.
- `create_repository(id, name)`: solo para una ejecución `Project` entregada cuyo repositorio no tenga remotos. Crea el de GitHub, sube la rama principal y después la entregada, con la misma ocupación y los mismos errores que `push_run`.
- `push_run` de una ejecución `Project`: `push_base_if_empty` antes de subir la rama. Así un fallo a medias se resuelve con «Subir rama».

### 5. Ventana (`ui`)

- **Alta**: en la barra lateral, «Crear proyecto» debajo de «Añadir proyecto». En la bienvenida, los dos botones. Abre `NewProject.svelte`: título «Crear proyecto», campo «Nombre», «Carpeta donde crearlo» con el botón «Elegir carpeta», la ruta final («Se creará <carpeta>/<nombre>») y los botones «Crear proyecto» y «Cancelar». Explica: «La app crea la carpeta y un repositorio git con un primer commit. Después cuentas qué quieres construir.». Un error se muestra en el formulario y conserva lo escrito.
- **Petición**: con `project.fresh`, `ProjectView` no enseña Cambio/Bug, «Partir de» ni los avisos de comprobaciones; el texto de ayuda es «Cuenta qué quieres construir, para quién y qué debe hacer la primera versión. Si tienes decidida la tecnología, dila.», la etiqueta «¿Qué quieres construir?», la revisión empieza en «Completa» si no hay borrador, y envía `project`. Debajo: «Propondrá la tecnología, la estructura y los comandos. No se ejecuta nada hasta que lo apruebes.». El resumen del proyecto dice «Proyecto nuevo» en lugar del número de comprobaciones.
- **Etiqueta** de tipo en listas: «Proyecto nuevo».
- **Propuesta**: en `SpecSummary`, si el tipo es `project`, sección «Comandos que ejecutará la app» con «Preparación» y «Comprobaciones» (nombre, orden y arreglo) y la nota «Al aprobar, se ejecutarán en tu Mac con tus permisos. Quedarán guardados en el proyecto.». No se enseña «Al empezar».
- **Entrega**: `DeliveredSummary` añade para `project`: «Hasta que fusiones la pull request, tu rama <base> sigue casi vacía. Después de fusionarla, actualízala con git pull antes de pedir más cambios; o pide el siguiente partiendo de esta rama.».
- **Repositorio**: en `DeliveredDecision`, si es `project`, no se ha subido y no hay remotos, el botón «Crear repositorio en GitHub» abre un formulario con el nombre (el de la carpeta, con los caracteres no admitidos cambiados por `-`) y la nota «Será privado. Se subirán <base> y harness/<id>.». «Crear y subir» llama a `createRepository`. Al terminar, la barra sigue con «Crear pull request» como siempre. Un error se muestra igual que el de la subida.
- Con remotos y sin subir, un `project` añade a la barra: «Si el remoto está vacío, se subirá también <base>.».
- `api.ts`: `RunKind` gana `'project'`; `Project.fresh?: boolean`; `createProject(parent, name): Promise<Project>` (`create_project`, `{ parent, name }`); `createRepository(id, name): Promise<void>` (`create_repository`, `{ id, name }`).

## Riesgos

- **Comandos propuestos por un agente, con tus permisos.** Se muestran enteros antes de aprobar y no se ejecuta ninguno antes. El riesgo de fondo es el que ya tiene ejecutar las comprobaciones.
- **Versiones de dependencias inventadas.** El agente no puede consultarlas: las declara sin comprobar, y si no existen falla la preparación y lo corrige.
- **Un `.gitignore` incompleto** puede meter archivos generados en el commit. El inicial cubre los habituales.
- **Pedir cambios antes de fusionar**: parten de una rama principal casi vacía. Se avisa en la entrega.

## Descartado

- Plantillas por tecnología: hay que mantenerlas y limitan lo que se puede pedir.
- Ejecutar un generador (`npm create`…): exige lanzar órdenes antes de aprobar.
- Fusionar en `main` desde la app: descartado por el usuario.
- Crear el repositorio de GitHub al empezar: publicaría algo antes de que haya resultado.
