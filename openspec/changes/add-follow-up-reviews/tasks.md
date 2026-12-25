## 1. Motor

- [ ] 1.1 `crates/core/src/{model.rs,findings.rs,prompts.rs,lib.rs}` y `crates/core/prompts/review-follow-up.md`: `Finding.since`, `Review.commit`, `Review.resolved`, `ReviewOutput.previous`, esquema y encargo de seguimiento, y función que combina hallazgos nuevos y anteriores, con tests
- [ ] 1.2 `crates/core/src/engine/{review.rs,review_common.rs,review_diff.rs}` y `crates/core/tests/engine_spec.rs`: decidir si hay seguimiento, preparar `anteriores.md` y `cambios.diff`, y guardar el resultado, con tests de los escenarios de la spec

## 2. Interfaz (independiente de 1)

- [ ] 2.1 `ui/src/lib/{api.ts,findings.ts,findings.test.ts,Reviews.svelte,Reviews.test.ts,FindingPicker.svelte,SpecDecision.test.ts}`: ronda desde la que está pendiente cada hallazgo y desplegable de resueltos, con tests

## 3. Cierre

- [ ] 3.1 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana
