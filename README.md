<img src="assets/icon.svg" width="64" height="64" alt="">

# Harness OpenSpec

Aplicación de escritorio para macOS que usa las CLI de agentes instaladas en el equipo y OpenSpec para llevar una petición de cambio desde el contrato hasta una rama revisada. El plan completo está en [docs/PLAN.md](docs/PLAN.md).

## Qué hace hoy

Muestra un diagnóstico de los agentes instalados: **Claude**, **Codex**, **GitHub Copilot** y **OpenCode**, siempre en ese orden. Para cada CLI indica si se ha encontrado, la ruta, la versión y el estado de la sesión. Un botón permite repetir la comprobación.

La ventana no ejecuta trabajos con los agentes, no inicia sesión, no elige modelos ni guarda datos.

## Qué está planificado

Con la misma base de Tauri 2, Rust y Svelte 5, la app añadirá proyectos y carpetas de documentos, ejecutará cambios completos con OpenSpec y EGM, verificará los cambios y pedirá aprobación en los puntos clave. Consulta [docs/PLAN.md](docs/PLAN.md) para el alcance y las fases.

## Limitaciones actuales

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

## Estructura

```text
crates/agents/     detección de agentes, sin dependencia de Tauri
src-tauri/         ventana de la app y comando detect_agents
ui/                Svelte 5, TypeScript y Vite
openspec/          cambios y especificaciones
docs/PLAN.md       plan de la aplicación
scripts/           script de preparación para OpenSpec y EGM
```
