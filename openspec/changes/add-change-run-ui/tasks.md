# Tasks

**Para todas las tareas**

- Leer antes `proposal.md`, `design.md` y las specs de este cambio: definen los tipos, los textos y las reglas.
- Tocar solo los paquetes que nombra la tarea y `Cargo.lock`. No editar `openspec/` ni `docs/`, no marcar casillas ni hacer commits: lo hace el orquestador tras verificar.
- Verificación común: la lista de `AGENTS.md`. Los tests no usan CLI de agentes reales, red ni la carpeta personal.

## 1. Motor y comandos

- [x] 1.1 En `crates/workspace`: `inspect_source`, los campos nuevos de `ChangedFile`, `diff` entre commits, `read_at`, `list_at` y la cancelación de `create`, con las adaptaciones mínimas de `crates/core` para compilar; verificar cada regla del diseño, un `.gitattributes` que oculta cambios, rutas con «ñ», un cambio de permisos, un renombrado y la cancelación de un clon en curso
- [x] 1.2 En `crates/core`: `approval_view`, `extended_tests`, `clean`, `recover`, `retry` con proyecto y su uso en `examples/run.rs`; verificar cada regla, un `run.json` antiguo, una ejecución que cambia durante la lectura, el fallo de borrado y un agente huérfano que `recover` termina
- [ ] 1.3 En `src-tauri`: `projects.rs` y sus comandos salvo `remove_project`, con `tauri-plugin-dialog`; verificar con repositorios temporales los escenarios de `projects` que no dependen de una ejecución, cada campo no válido, dos altas simultáneas del mismo repositorio, y un `projects.json` dañado que no se sobrescribe
- [ ] 1.4 En `src-tauri`: `runs.rs`, sus comandos, `remove_project`, el arranque y el cierre; verificar con agentes falsos los escenarios de `run-window` que no son visuales, los de `projects` que faltan, dos acciones simultáneas sobre el mismo proyecto, la pausa que espera al final, la reserva liberada tras un error, el orden de lectura de `get_run` y que no empieza nada durante el cierre

## 2. Ventana

- [x] 2.1 En `ui`: `api.ts`, `app.css`, barra lateral, vista y configuración de proyecto; verificar con la llamada a Tauri sustituida los escenarios de `projects` y que se conserva lo escrito, también tras recargar
- [x] 2.2 En `ui`: vista de ejecución, aprobaciones, ayuda, entrega y diff; verificar igual los escenarios de `run-window`, cada fila de la tabla de situaciones, `stale`, HTML en los textos y respuestas que llegan tarde

## 3. Comprobación

- [ ] 3.1 (Orquestador) Recorrer la demostración en la ventana real con agentes reales, incluidos pausar, cerrar la app y continuar; anotar el resultado en `docs/PLAN.md` y actualizar `README.md`
