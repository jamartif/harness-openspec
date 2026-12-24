# Tasks

**Para todas las tareas**

- Leer antes `design.md`, `prompts.md` y las specs de este cambio: definen los tipos, las reglas y los textos.
- Tocar solo los archivos que nombra la tarea, más `src/lib.rs` y `Cargo.toml` del paquete de la tarea, `Cargo.toml` de la raíz y `Cargo.lock`. No editar `openspec/` ni `docs/`.
- No marcar casillas ni hacer commits: lo hace el orquestador tras verificar.
- Verificación común: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` y `cargo test --locked --workspace`. Los tests no usan CLI de agentes reales, red ni la carpeta personal.

## 1. Piezas independientes

- [x] 1.1 Crear `crates/runner`; verificar con tests de código de salida, stdin, límite de tiempo, cancelación, proceso en segundo plano con la salida abierta (termina a tiempo, conserva la salida y el proceso muere), abandono del future, `kill_leftovers` con un grupo vivo, uno ya terminado y uno con otra hora de inicio, cancelación justo al terminar repetida 50 veces, salida recortada por el principio y entorno filtrado
- [x] 1.2 Crear `crates/workspace`; verificar con repositorios temporales cada regla del diseño: origen intacto (HEAD, rama, archivos y configuración) tras crear y entregar, origen sucio, rama inexistente, `.git` sustituido por un agente, enlaces hacia fuera, internos, rotos y hacia un `.env`, `.env` con y sin seguimiento, configuración de OpenCode, `unshield` repetido y con `shield` interrumpido en cada paso, push desde la copia rechazado, ajustes globales de git hostiles (`diff.external`, `status.showUntrackedFiles=no`), cambios en `openspec/`, enlace nuevo, rutas con espacios y tildes, y entrega nueva, repetida y con la rama ocupada
- [x] 1.3 Crear `fixtures/demo`; verificar que `node --test` pasa y que el bug descrito en `fixtures/README.md` se reproduce a mano

## 2. Agentes y estado

- [x] 2.1 Añadir los adaptadores en `crates/agents/src/exec/` (`mod.rs`, `claude.rs`, `opencode.rs`); verificar con CLI falsas que guarden sus argumentos, entorno y stdin: argumentos exactos por acceso, respuesta con y sin esquema, modelo no disponible, JSON con código 1, coste 0, límite, cancelación y CLI ausente; y añadir una prueba `#[ignore]` que repita la sonda de permisos con las CLI reales, incluido buscar con `grep` en un `.env`
- [x] 2.2 Crear `crates/core` con `model.rs` (tipos), `store.rs`, `prompts.rs` y `prompts/*.md`; verificar la serialización exacta de `Run` y de cada fase, la escritura atómica, la lista con una ejecución dañada y la sustitución en una sola pasada
- [x] 2.3 Añadir a `crates/core` `openspec.rs` (iniciar, escribir el borrador, validar, marcar tarea, archivar), `checks.rs` y `findings.rs` (validez de citas, tests modificados); verificar con funciones puras, con un `openspec` falso y con una prueba `#[ignore]` que use el real

## 3. Motor

- [x] 3.1 Añadir `crates/core/src/engine/` con las fases hasta `AwaitingSpec` y `decide`, `retry` y `discard`; verificar con un `AgentRunner` falso y un `openspec` falso cada escenario de las specs hasta esa fase, incluidas la cancelación, la reanudación tras un cierre entre el commit y el guardado, el bloqueo ocupado y rutas de tareas fuera del repositorio
- [x] 3.2 Completar el motor desde `Implementing` hasta `Delivered`; verificar igual el resto de escenarios, incluidos el cierre en cada intento, el test roto, la rama ocupada, liberada y reintentada, y la petición de cambios en el código y en lo especificado

## 4. Demostración

- [x] 4.1 Crear `crates/core/examples/run.rs` y documentar su uso en `README.md`; verificar que compila, muestra su ayuda y rechaza argumentos incorrectos
- [ ] 4.2 (Orquestador) Recorrer la mejora de la demostración con agentes reales, cerrar y reanudar a mitad, y anotar en `docs/PLAN.md` el resultado, el uso y los fallos encontrados
