## 1. Motor (en serie)

- [x] 1.1 `crates/workspace`: las cinco funciones de la decisión 4, con tests (texto, binario, archivo borrado y renombrado, `.gitattributes` que oculta cambios o convierte finales de línea, commit sin padre, índice sin cambios)
- [x] 1.2 `crates/core`: modelo, borrador, plantillas, tarea de reproducción, `revise`, protección del test, revisión del diff y recorte de la salida (decisiones 2 a 6), y el programa de terminal; probar con agentes falsos cada escenario de `change-run`, la reanudación tras un corte en cada paso nuevo y la lectura de ejecuciones guardadas sin los campos nuevos

## 2. Ventana

- [ ] 2.1 `src-tauri`: `kind`, `revise_run` y las formas JSON nuevas
- [x] 2.2 `ui`: decisión 7, con tests de cada escenario de `run-window`

## 3. Comprobación

- [ ] 3.1 (Orquestador) Corregir en un clon de Ariadna, situado antes de su arreglo, el bug de «Preparar todo» con repositorios anidados; comprobar que el test entregado falla con el código viejo; anotar el resultado y ajustar 3.2 en `docs/PLAN.md`
