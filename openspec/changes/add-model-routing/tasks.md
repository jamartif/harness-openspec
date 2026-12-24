Dependencias: 1.1 y 1.2 pueden ir a la vez; 2.1, al final.

## 1. Implementación

- [ ] 1.1 `crates/core` y `src-tauri` (secciones 2 a 6), con `examples/run.rs --escalation cli:modelo` y `--token-limit N`, y tests del motor con agentes falsos: sin refuerzo no cambia nada, refuerzo que acierta y que falla, error del agente sin refuerzo, cierre en el tercer intento, límite alcanzado, seguir y volver a parar, informe y ejecuciones guardadas sin los campos nuevos
- [ ] 1.2 `ui` (sección 7), con tests de la configuración, el borrador antiguo, la ayuda, el resumen y cada estado de la pantalla de uso

## 2. Cierre

- [ ] 2.1 (Orquestador) En la ventana: una tarea que necesita refuerzo, una ejecución que llega al límite y la pantalla de uso; actualizar `README.md` y `docs/PLAN.md`
