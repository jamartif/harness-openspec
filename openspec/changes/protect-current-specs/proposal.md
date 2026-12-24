## Why

Al modificar un requisito, OpenSpec sustituye el bloque entero. En una prueba, el redactor cambió el dato pedido y de paso resumió el resto: se perdieron reglas vigentes. Un revisor avisó de que no podía comprobarlo, porque no recibe la especificación actual, y la ventana no enseña qué se quita. El usuario aprobó sin saberlo.

## What Changes

- Los revisores que leen el código reciben también la especificación vigente de cada capacidad que toca el cambio, y deben señalar como bloqueante cualquier regla que desaparezca sin que la propuesta lo diga.
- La aprobación enseña, requisito a requisito, qué líneas se quitan y cuáles se añaden.
- Se pide al redactor que no resuma ni reescriba lo que no cambia.

## Impact

`crates/core` (materiales de revisión, prompts, vista de aprobación) y `ui` (resumen de la propuesta).
