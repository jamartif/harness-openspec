<img src="assets/icon.png" width="128" height="128" alt="">

# Harness OpenSpec

Aplicación de escritorio para macOS que usa las CLI de agentes instaladas en el equipo y OpenSpec para llevar un cambio o un bug desde el contrato hasta una rama revisada. El plan completo está en [docs/PLAN.md](docs/PLAN.md).

## Qué hace hoy

1. Añades una carpeta con un repositorio git. La app lee sus manifiestos y su integración continua y propone los comandos de preparación y las comprobaciones (por ejemplo, `npm test`); los revisas y guardas, junto con la rama de partida y el modelo de cada función, que eliges entre los que ofrece cada CLI instalada. Si el modelo admite varios niveles de esfuerzo, también eliges cuánto razona.
2. Si quieres, indicas carpetas de **documentos** del proyecto (Markdown, texto, PDF con texto y DOCX). La app busca en ellas antes de redactar, la propuesta cita en qué se apoya y te avisa si un documento contradice al código. Los originales no se modifican.
3. Eliges «Cambio» o «Bug» y lo escribes con tus palabras. Parte de la rama de la configuración, salvo que elijas otra en «Partir de» para esa petición. Un agente redacta la propuesta con OpenSpec y otros dos la revisan sin conocer la conversación. En un cambio, tus comprobaciones se ejecutan mientras tanto sobre el código de partida, para saber qué fallaba ya. Para un cambio grande, elige la revisión «Completa»: primero apruebas el alcance y después revisan cuatro agentes (comprensión, simplicidad, diseño y preparación).
4. Apruebas la propuesta o pides cambios, con un comentario o marcando hallazgos de la revisión (si varios revisores señalan lo mismo, aparecen agrupados). Si la propuesta se rehace, el revisor de diseño se centra en lo que ha cambiado, y cada hallazgo pendiente dice desde qué ronda lo está. Si un hallazgo no te importa, márcalo como «No es un problema»: deja de contar y los revisores no lo repiten; puedes deshacerlo. Para un retoque puedes marcar «No volver a revisarla»; la app te recuerda que nadie ha revisado esa versión y puedes pedir la revisión después. Al pedir cambios ves lo que llevas gastado y lo que costó la última ronda. Si el agente ha supuesto algo, puedes responder a cada duda y la propuesta se rehace con tus respuestas; si da por bueno algún dato externo sin haberlo podido comprobar, lo destaca aparte y junto al botón de aprobar. Si el cambio modifica una especificación, ves qué líneas se quitan y cuáles se añaden.
5. Otro agente la implementa en una copia aparte, la app ejecuta tus comprobaciones y un revisor lee el diff. Una comprobación puede llevar una orden que la arregle, como `cargo fmt --all` para el formato: se ejecuta antes de comprobar, sin gastar otro intento del agente. Si una tarea falla dos veces, «Reintentar» conserva lo hecho y lo vuelve a comprobar antes de llamar al agente.
6. Ves el diff completo y decides. Al aprobar se crea la rama `harness/<id>` en tu repositorio, sin merge y sin tocar la rama activa ni tus archivos.
7. Si quieres, subes esa rama al remoto que elijas con tu sesión de git. La app nunca sube nada sin que lo pidas ni fuerza. En GitHub, la app crea además la *pull request* con tu sesión de `gh`: propone el título y la descripción, tú los revisas y confirmas, y después ves su estado, sus comprobaciones y sus revisiones. Si alguien la comenta o falla una comprobación en GitHub, «Corregir» te deja elegir qué arreglar, con el final del registro a la vista, y empieza una petición que parte de esa rama; al terminar, la subes a la misma *pull request*. En GitLab y Azure DevOps abre la página para crearla.

Con un **bug**, la propuesta lleva además el diagnóstico (qué se espera, qué ocurre y la causa). Después de aprobarla, lo primero que se escribe es un test que lo reproduce: la app comprueba que falla con el código actual y otro agente revisa que falle por ese motivo. El arreglo no puede cambiar ese test. Si no se puede automatizar, la propuesta explica por qué y tú decides.

Si una tarea falla dos veces y has elegido un **modelo de refuerzo**, ese modelo la intenta una vez más. Puede ser el mismo que implementa con más esfuerzo. Si no, o si también falla, la app se detiene y te deja reintentar, cambiar de modelo, corregir la propuesta o descartar.

El color rosa señala siempre lo que espera tu decisión, y el icono del Dock muestra cuántas ejecuciones te esperan.

En la pantalla «Skills» de cada proyecto eliges qué **skills** acompañan a los agentes: las que ya tienes en Claude (también de sus plugins), Codex, Copilot u OpenCode, las del repositorio y las que crees o importes. Ninguna se activa sola: ves su contenido, su origen y lo que ocupa, y eliges si es para redactar, implementar o revisar (o sin función, reservada para los agentes propios que la elijan). La app entrega el texto, así que la misma sirve con cualquier CLI y no da permisos nuevos; sus scripts no se ejecutan. Se usa la copia que activaste hasta que decidas actualizarla.

En la pantalla «Agentes» de cada proyecto puedes definir **agentes propios** —o partir de uno instalado en tus CLI, del repositorio o de otro proyecto— con nombre, instrucciones, modelo y las skills que elijas. Pueden implementar las tareas que toquen ciertas rutas en lugar del implementador habitual, o sumar su revisión a la propuesta, al resultado o a ambos, sin sustituir a los revisores de serie ni recibir permisos adicionales. En cada petición puedes dejar fuera alguno y, si falla, cambiar su modelo o seguir sin él.

Puedes conectar un proyecto a **Azure DevOps** (token de solo lectura «Work Items: Read») o a **Jira Cloud** (correo de la cuenta y token de API; si lleva permisos, basta con «read:jira-work»), buscar una tarea o un bug y convertirlo en petición. Los tokens se guardan en el llavero de macOS y los agentes nunca los reciben.

Puedes poner un **límite de tokens** por ejecución (incluidos los que informen las llamadas fallidas): al alcanzarlo se detiene entre tareas y decides si sigue. La pantalla «Uso» de cada proyecto compara los modelos: tareas hechas, cuántas a la primera, tokens y coste.

La pantalla «Especificaciones» de cada proyecto compara, cuando tú lo pides, lo que dicen sus especificaciones con el código. Muestra cada diferencia con su cita y te prepara la petición para corregir el código o la especificación; no cambia nada por su cuenta.

Puedes pausar o cerrar la app a mitad: al volver, «Continuar» repite solo el paso interrumpido. Los datos se guardan en `~/Library/Application Support/es.javiermartinez.harness-openspec`.

Para ejecutar cambios necesitas `git`, `openspec` 2.4.x y las CLI elegidas con la sesión iniciada: **Claude**, **Codex**, **GitHub Copilot** y **OpenCode**. Puedes usar una distinta para redactar, revisar e implementar. Cada cambio gasta cuota de tus cuentas. Para crear *pull requests* en GitHub necesitas también `gh` con la sesión iniciada.

**Riesgo:** las comprobaciones ejecutan código escrito por agentes con tus permisos, sin sandbox, y el código del proyecto se envía a los proveedores de los modelos elegidos.

## Qué está planificado

Publicar comentarios y estados en Azure DevOps y Jira, siempre con confirmación. Consulta [docs/PLAN.md](docs/PLAN.md) para el alcance y las fases.

## Limitaciones actuales

- Una comprobación que ya falla antes de empezar no detecta errores nuevos; la app lo avisa al aprobar la propuesta.
- Los PDF escaneados no se leen: se señalan como no legibles.
- Los fragmentos de documentos relacionados con la petición se envían al proveedor del modelo que redacta.
- Codex y GitHub Copilot no informan del coste; el resumen muestra sus tokens.
- Los modelos de GitHub Copilot dependen de la cuenta: algunas solo ofrecen `auto`. En ese caso, el resumen dice qué modelo respondió. Copilot no publica qué niveles de esfuerzo admite cada modelo, así que ahí no se puede elegir.
- La sesión de GitHub Copilot siempre aparece como desconocida, porque su CLI no ofrece consulta de sesión.
- «Sesión no iniciada» significa que no hay una sesión guardada visible para la app. Si la CLI usa una credencial externa, la app no lo puede saber.
- Las CLI instaladas con un gestor de versiones de Node pueden no encontrarse si quedan fuera de las carpetas de búsqueda conocidas.

## Requisitos

- macOS.
- Node 22.12 o posterior.
- Rust con `rustup` (canal `stable` con `clippy` y `rustfmt`).

Si `cargo` no está en tu `PATH` porque está en `~/.cargo/bin`, añádelo en la terminal antes de ejecutar los comandos de Rust:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
```

## Preparar

Desde la raíz del repositorio:

```sh
npm ci
npm --prefix ui ci
```

Esto instala la CLI de Tauri en la raíz y las dependencias de la interfaz en `ui/`.

### Herramientas opcionales para OpenSpec y EGM

`scripts/setup-dev.sh` solo hace falta si vas a trabajar con OpenSpec y EGM en este repositorio. No es necesario para ejecutar ni construir la app.

El script:

- instala OpenSpec 2.4.2 de forma global con `npm`;
- clona EGM en `~/.local/share/harness-openspec/egm` en un commit fijado y le aplica `patches/egm-openspec-2.patch`;
- registra el marketplace de EGM en Claude Code e instala el plugin `egm@egm` con alcance local.

## Ejecutar en desarrollo

Desde la raíz:

```sh
npm run tauri dev
```

Vite sirve la interfaz en `http://localhost:5183` y Tauri abre la ventana de la app.

## Construir

La interfaz se construye antes de compilar Rust porque Tauri lee `ui/dist` al compilar `src-tauri`; sin ese resultado el build de Rust no tiene la interfaz que empaquetar. Tauri ejecuta `npm run build` en `ui/` antes de compilar, y en la integración continua se construye la interfaz antes de los comandos de Rust.

Desde la raíz:

```sh
npm --prefix ui run build
npm run tauri build -- --debug
```

El resultado de desarrollo queda en `target/debug/bundle/macos/Harness OpenSpec.app`.

### Empaquetar o actualizar la app

```sh
scripts/package-macos.sh
```

Construye la versión final, comprueba su firma y la deja en `target/release/bundle/macos/Harness OpenSpec.app`. Si ya había una, la guarda como `Harness OpenSpec (anterior).app`; solo se conserva una. Si algo falla o la app está abierta, no cambia nada. Tus proyectos y ejecuciones no se tocan.

Para tenerla en otra carpeta: `scripts/package-macos.sh --destino /Applications`.

La firma es local (ad hoc): sirve para tu Mac, no para repartir la app. macOS puede volver a pedir permiso para tus carpetas después de cada actualización. Para distribuirla harían falta una cuenta de desarrollador de Apple, firma con Developer ID y notarización.

## Probar y comprobar

Los mismos comandos que ejecuta la integración continua, en el mismo orden, más el build de Tauri. Desde la raíz:

```sh
npm --prefix ui ci
npm --prefix ui run check
npm --prefix ui test
npm --prefix ui run build
rustup show
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
npm run tauri build -- --debug --no-bundle
```

Los tests de Rust usan CLI falsas en una carpeta temporal y los de la interfaz sustituyen la llamada a Tauri, así que no necesitan cuentas ni CLI reales.

## Probar el motor desde la terminal

El ejemplo `crates/core/examples/run.rs` ejecuta el motor completo sin interfaz. Es un programa de terminal para probar el motor y gasta cuota real de tus cuentas en las CLI que elijas.

Necesita `git`, `openspec` 2.4.x y las CLI de los agentes instaladas y con sesión iniciada. Para probar la mejora de la demo desde la raíz del repositorio:

```sh
tmp=$(mktemp -d)
cp -R fixtures/demo "$tmp/demo"
(
  cd "$tmp/demo"
  git init -q -b main
  git add -A
  git -c user.name=Harness -c user.email=harness@localhost commit -q -m inicial
)
cargo run --locked -p harness-core --example run -- \
  "$tmp/demo" main \
  "Añade envío gratis cuando el importe del carrito tras aplicar el descuento sea de 50 € o más. Mantén el envío de 4,95 € por debajo de ese importe y añade tests que cubran el límite." \
  --check "tests=node --test"
```

Con `--bug`, la petición describe un bug y sigue el flujo de reproducción. Se pueden repetir `--setup "COMANDO"` y `--check "NOMBRE=COMANDO"`, elegir modelos con `--drafter`, `--reviewer`, `--implementer` y `--escalation` (`cli:modelo` o `cli:modelo#esfuerzo`, con `claude`, `codex`, `copilot` u `opencode`) añadir documentos con `--docs CARPETA`, limitar los tokens con `--token-limit N` y usar `--data CARPETA` para cambiar la carpeta de datos. Sin `--data`, los datos quedan en `~/Library/Application Support/harness-openspec-cli`; la rama entregada se llama `harness/<id>` y no cambia la rama activa ni los archivos del repositorio.

Durante la ejecución se ven los eventos con su hora y tipo. Cuando el motor espera aprobación muestra la propuesta o el resultado y admite estas órdenes por la entrada estándar:

- `a`: aprobar lo mostrado.
- `c <comentario>`: pedir cambios en la propuesta o en el código (según la fase).
- `e <comentario>`: pedir cambios en lo especificado, solo al ver el resultado.
- `r`: reintentar cuando el motor necesita ayuda.
- `p [comentario]`: corregir la propuesta cuando la implementación necesita ayuda.
- `d`: descartar cuando necesita ayuda (pide confirmación escribiendo el id).
- `q`: salir sin aprobar ni descartar; el fin de la entrada equivale a `q`.

Al empezar, el programa imprime el id, la carpeta de datos y la orden exacta para reanudar, por ejemplo:

```sh
cargo run --locked -p harness-core --example run -- --resume <id> --data <carpeta>
```

El ejemplo imprime esa orden con la ruta del ejecutable compilado. Al reanudar se pueden indicar modelos; se aplican al reintentar y los no indicados conservan el valor guardado. `Ctrl-C` o `SIGTERM` cancelan los procesos en marcha y dejan la ejecución lista para reanudar.

**Riesgo:** las comprobaciones ejecutan código escrito por el agente con los permisos del usuario, sin sandbox. El entorno no lleva secretos y se ejecutan los comandos que elijas, pero es el mismo riesgo que ejecutar los tests de otra rama. Los agentes tampoco son reales en los tests automáticos: las pruebas usan CLI falsas.

## Estructura

```text
crates/agents/     detección de agentes y adaptadores de ejecución
crates/runner/     ejecución de procesos con límite, cancelación y limpieza
crates/workspace/  copia privada, protección, commits, diff y entrega
crates/knowledge/  lectura y búsqueda en los documentos del proyecto
crates/work-items/ tareas y bugs de Azure DevOps y Jira en modo lectura
crates/core/       estado, almacén, OpenSpec, comprobaciones, motor y ejemplo run
src-tauri/         ventana de la app, proyectos y ejecuciones en marcha
ui/                Svelte 5, TypeScript y Vite
fixtures/demo/     proyecto de demostración sin .git
fixtures/README.md tareas conocidas de la demo
openspec/          cambios y especificaciones
docs/PLAN.md       plan de la aplicación
scripts/           script de preparación para OpenSpec y EGM
```
