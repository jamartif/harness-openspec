Dependencias: 1.1 y 1.2 pueden ir a la vez; 2.1, después de las dos.

## 1. Implementación

- [x] 1.1 Rust (secciones 1 a 7): `crates/runner` (`run_until`), `crates/agents` (`exec/schema.rs`, `exec/codex.rs`, `exec/copilot.rs`, `exec/mod.rs`, `models.rs`), `crates/workspace` (`shield.rs` y lo que use sus listas) y lo que deje de compilar o enumere `ExecCli`, `Ending` o `Usage` en `crates/core` (`openspec.rs`, `engine/calls.rs`, `examples/run.rs`), `crates/workspace/src/git.rs` y `src-tauri`. Tests con CLI falsas de argumentos, entorno, permisos según el acceso, cada tipo de salida, modelos, limpieza de carpetas temporales y restauración de la configuración retirada; `exec_real.rs` incluye las dos CLI nuevas, con un `AGENTS.md` centinela en la copia, y sigue ignorado
- [x] 1.2 `ui` (sección 8), con tests de las cuatro CLI, sus nombres, `usage.model` y que una CLI sin instalar no repite la consulta

## 2. Cierre

- [x] 2.1 (Orquestador) `exec_real.rs` con las CLI reales; en la ventana, una ejecución que use Codex y Copilot; actualizar `README.md` y `docs/PLAN.md`
