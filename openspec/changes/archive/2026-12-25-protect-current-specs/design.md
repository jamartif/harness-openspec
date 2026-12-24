## 1. Decisiones

- **La diferencia la calcula la app, no un agente.** Es lo único que no puede fallar por descuido. Los revisores son la segunda barrera.
- **No se rechaza en automático un requisito acortado.** Quitar una regla puede ser justo lo pedido; decide el usuario con la diferencia delante.
- **El revisor de comprensión no recibe la especificación vigente**: su papel es leer solo el cambio.

## 2. Diferencias (`crates/core/src/spec_changes.rs`, nuevo)

```rust
pub struct SpecChange {           // JSON camelCase
    pub capability: String,
    pub requirement: String,
    pub kind: SpecChangeKind,     // "modified" | "removed"
    pub before: String,           // bloque vigente; "" si no existe
    pub after: String,            // bloque nuevo; "" en "removed"
}
pub fn spec_changes(capability: &str, current: &str, delta: &str) -> Vec<SpecChange>
```

- Un bloque va desde su línea `### Requirement: ` hasta la siguiente línea que empiece por `### ` o `## `, sin espacios al final. Lo que esté dentro de un bloque de código (``` o ~~~) no cuenta como encabezado. `parse_requirements` de `drift.rs` pasa a apoyarse en el mismo recorrido.
- Secciones del delta: `## MODIFIED Requirements` y `## REMOVED Requirements`. Los añadidos no salen: no quitan nada. El nombre se compara con espacios de los extremos recortados.
- Un requisito modificado cuyo bloque no cambia se omite. Orden: el del delta.

`ApprovalView` gana `specChanges: Vec<SpecChange>`. Para cada `specs/<capacidad>/spec.md` del cambio, `approval_view` lee la vigente `openspec/specs/<capacidad>/spec.md` del mismo commit; si no existe, `current` es "". Va en las dos aprobaciones, propuesta y resultado.

## 3. Revisión de la propuesta (`engine/review.rs`)

- Se añade `vigente/<capacidad>.md` por cada capacidad del cambio que ya tenga especificación, leída del commit que se revisa. La reciben los revisores que reciben `codigo/`: diseño en la rápida; simplicidad, diseño y preparación en la completa. Sus citas valen como las de cualquier otro archivo de la carpeta. La revisión de la reproducción y la del diff no cambian.
- `review-design.md` y `review-design-full.md`: la frase que describe la carpeta añade «y, en vigente/, las especificaciones actuales de las capacidades que cambia». Un punto nuevo al final de la lista: «Un requisito de «## MODIFIED Requirements» sustituye entero al vigente. Compáralo con vigente/: si desaparece una regla, una condición o un escenario y la propuesta no dice que se quite, es bloqueante; cita el texto nuevo y di en problem qué se pierde.»
- `review-simplicity.md` y `review-readiness.md`: solo la frase que describe la carpeta.
- `draft.md`, tras «copia entero el vigente, con todos sus escenarios, y edítalo»: «Cambia solo lo que pide la petición: no resumas ni reescribas el resto.» Si `draft-bug.md` tiene la misma frase, se cambia igual.

## 4. Interfaz

- `SpecChanges.svelte`, nuevo. Se muestra en `SpecSummary.svelte` después de «Qué se va a hacer» y en el resumen del resultado (`ResultSummary.svelte`) después de «Qué se aprobó», solo si `specChanges` no está vacío. Título: «Qué cambia en las especificaciones».
- Cada requisito es un `<details>`: nombre, capacidad y «se quitan N líneas y se añaden M»; en `removed`, «se quita entero». Singulares donde toque; se omite la parte que sea 0. Abierto de entrada si quita alguna línea, cerrado si solo añade.
- Dentro, las líneas con `-`, `+` o sin marca, y un texto oculto para lectores de pantalla («Quitada:», «Añadida:»). El color no es la única señal. Se usan los colores del diff actual. Es texto, nunca HTML ni Markdown.
- `lineDiff(before, after)` en `diff.ts`: subsecuencia común más larga por líneas, sin dependencias. Las líneas en blanco no se cuentan en N ni en M.
- Si falta `specChanges` en la respuesta, se trata como vacío.
