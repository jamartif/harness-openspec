Dependencias: 1.1 y 1.2 pueden ir a la vez; 2.1, después de las dos.

## 1. Implementación

- [ ] 1.1 Rust (secciones 1 a 6): `crates/runner` (`run_until`), `crates/agents` (`exec/schema.rs`, `exec/codex.rs`, `exec/copilot.rs`, `exec/mod.rs`, `models.rs`), `crates/workspace` (`shield.rs` y lo que use sus listas) y los tests que enumeran `ExecCli` o las claves de `Usage` en `crates/core` y `src-tauri`. Tests con CLI falsas de argumentos, entorno, permisos según el acceso, cada tipo de salida, modelos, limpieza de carpetas temporales y restauración de la configuración retirada; `exec_real.rs` incluye las dos CLI nuevas y sigue ignorado
- [ ] 1.2 `ui` (sección 7 y tabla de uso), con tests de las cuatro CLI, sus nombres y `usage.model`

## 2. Cierre

- [ ] 2.1 (Orquestador) `exec_real.rs` con las CLI reales; en la ventana, una ejecución que use Codex y Copilot; actualizar `README.md` y `docs/PLAN.md`
