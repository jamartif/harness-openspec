# Instrucciones para agentes

## Dónde está la verdad

- `openspec/` contiene los cambios en curso y las especificaciones del repositorio. Cada cambio tiene `proposal.md`, `design.md`, `tasks.md` y `specs/<capacidad>/spec.md`.
- `docs/PLAN.md` describe qué se construye, la arquitectura, las fases y las reglas del harness.

Antes de empezar una tarea, lee `docs/PLAN.md` en lo que afecte a la tarea y, del cambio correspondiente, `proposal.md`, `design.md`, `tasks.md` y `specs/<capacidad>/spec.md`. El `design.md` y la spec definen el contrato, las reglas, los textos y las versiones.

## Reglas para todas las tareas

- Lee `design.md` y la spec del cambio antes de tocar nada.
- Toca solo los archivos que nombra la tarea. No edites `openspec/`, `docs/` ni archivos de otro grupo.
- No marques casillas ni hagas commits: lo hace el orquestador tras verificar.
- Respeta las dependencias entre grupos de `tasks.md`. Cuando `tasks.md` permita avanzar en paralelo a dos grupos (en `add-agent-detection`, los grupos 1 y 2), pueden trabajar a la vez; un grupo que dependa de otros (el 3 en ese cambio) necesita que ambos hayan terminado.

## Verificación

Ejecuta los comandos desde la raíz. Si `cargo` no está en el `PATH`, añade `~/.cargo/bin`:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
```

Prepara la CLI de Tauri en la raíz una vez (`npm ci`). Después, los mismos comandos que la integración continua, en el mismo orden, más el build de Tauri:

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

La interfaz se construye antes de compilar Rust porque Tauri lee `ui/dist` al compilar `src-tauri`. El build de Tauri sin empaquetado comprueba que la ventana compila con la interfaz ya generada.

## Reglas para código en producción

Estas reglas describen lo que el harness debe cumplir al trabajar sobre proyectos de usuarios; no son funciones ya implementadas en la app.

- Nunca se trabaja sobre la copia del usuario ni sobre la rama principal, siempre en un clon privado con una rama propia.
- Los commits los hace el harness. Ningún push sin que el usuario lo pida para esa rama; nunca se fuerza. No hay merge ni despliegue.
- Los agentes no reciben credenciales de producción, y los archivos `.env` quedan excluidos por defecto.
- Los comandos fuera de la lista del proyecto piden permiso. Un clon separa archivos, pero **no es un sandbox**: los agentes trabajan sin terminal, y las comprobaciones se ejecutan sin secretos en el entorno.
- Si un agente modifica o elimina tests existentes, se destaca en la revisión.
