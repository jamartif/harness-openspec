# Tasks

**Para todas las tareas**

- Leer antes `design.md` y `specs/agent-detection/spec.md` de este cambio: definen el contrato, las reglas, los textos y las versiones.
- Tocar solo los archivos que nombra la tarea. No editar `openspec/`, `docs/`, ni archivos de otro grupo.
- No marcar casillas ni hacer commits: lo hace el orquestador tras verificar.
- Los grupos 1 y 2 pueden avanzar en paralelo. El 3 necesita ambos.

## 1. Detección en Rust

- [x] 1.1 Crear `Cargo.toml` (workspace con `members = ["crates/agents"]`), `Cargo.lock`, `rust-toolchain.toml`, `rustfmt.toml`, `crates/agents/Cargo.toml`, `crates/agents/src/lib.rs` y `crates/agents/src/locate.rs` con `SearchDirs` y `locate`; verificar con `cargo test -p harness-agents`, con tests de orden y duplicados en `from_parts`, app abierta desde el Finder, archivo no ejecutable, carpeta con el mismo nombre, enlace simbólico y programa ausente
- [ ] 1.2 Añadir `AgentReport` y sus enumerados en `crates/agents/src/report.rs`, y las reglas de interpretación como funciones puras en `crates/agents/src/parse.rs` (más `lib.rs` y `Cargo.toml` del paquete); verificar con `cargo test -p harness-agents`, con un test por cada regla del diseño y otro que compare el JSON serializado con el contrato
- [ ] 1.3 Añadir `detect_all` en `crates/agents/src/detect.rs` con `ariadna-process` (más `lib.rs`, `Cargo.toml` del paquete y `Cargo.lock`); verificar con `crates/agents/tests/detect.rs`, usando CLI falsas que llamen a programas por ruta absoluta (`exec /bin/sleep 30`) y un límite de 2 s: las cuatro presentes, ninguna, una bloqueada, una que termina dejando `/bin/sleep 30 &` abierto, una con error, y datos de cuenta que no aparecen en el JSON

## 2. Interfaz

- [ ] 2.1 Crear en `ui/` el proyecto Svelte 5 con TypeScript, Vite (puerto 5183) y Vitest, los scripts `dev`, `build`, `check` y `test`, `src/App.svelte` mínimo, y `src/lib/api.ts` con el tipo `AgentReport` y `detectAgents()`, con un test que sustituya `invoke`; verificar que `npm run check`, `npm test` y `npm run build` terminan bien
- [ ] 2.2 Crear `ui/src/lib/AgentPanel.svelte` y mostrarlo en `ui/src/App.svelte`; verificar en `ui/src/lib/AgentPanel.test.ts` cada texto de la tabla del diseño, el orden de las entradas, la carga inicial, el botón desactivado durante la comprobación, la repetición, y el error completo con y sin resultados anteriores

## 3. Aplicación

- [ ] 3.1 Crear `src-tauri/` y el `package.json` de la raíz según «Configuración de Tauri», añadir `src-tauri` al workspace y registrar el comando `detect_agents`; verificar, tras construir la interfaz, que `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` y `npm run tauri build -- --debug --no-bundle` terminan bien
- [ ] 3.2 Añadir `.github/workflows/ci.yml`: en `macos-latest`, para cada pull request y cada push a `main`, construir la interfaz y ejecutar los comandos de verificación de 2.1 y 3.1 salvo el build de Tauri, con permisos `contents: read`; verificar con `actionlint` si está disponible y ejecutando en local los mismos comandos en el mismo orden
- [ ] 3.3 Documentar en `README.md` qué es la app y cómo prepararla, ejecutarla y probarla, y en `AGENTS.md` las reglas de «Para todas las tareas», los comandos de verificación y las reglas para código en producción de `docs/PLAN.md`; verificar ejecutando en local cada comando documentado, salvo los que abren la app
