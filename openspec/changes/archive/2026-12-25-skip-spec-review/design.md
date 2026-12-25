## Contexto

`Engine::decide` con `RequestChanges` en `AwaitingSpec` pasa a `Drafting`; al terminar, `draft.rs` pasa siempre a `ReviewingSpec`, y `reviewing_spec` termina en `AwaitingSpec` o, con bloqueantes y `redrafted = false`, en otra redacción. La revisión de seguimiento compara con `Review.commit`, el commit que leyó la última revisión, no con la versión anterior.

## Decisiones

1. **`Run.spec_unreviewed: bool`** (`#[serde(default, skip_serializing_if = "is_false")]`, `specUnreviewed` en JSON). En `Drafting` significa «al terminar, no la revises»; en `AwaitingSpec` y después, «la propuesta actual no se ha revisado». Un solo campo, así que pausar, reintentar o reabrir la app no lo pierde.
2. **`Decision::RequestChanges` gana `skip_review: bool`.** En `AwaitingSpec`, `run.spec_unreviewed = skip_review`. En `AwaitingResult`, `skip_review = true` devuelve `WrongPhase` sin cambiar nada: tras escribir código no se ofrece.
3. **Al terminar de redactar**, `draft.rs` pasa a `AwaitingSpec` si `spec_unreviewed`, y si no a `ReviewingSpec`. La validación de OpenSpec, las comprobaciones de la redacción y todo lo demás no cambian. Con `spec_unreviewed` se añade el suceso `Info` «Propuesta sin revisar, como pediste».
4. **`Decision::Review { tree }`**: solo en `AwaitingSpec` con `spec_unreviewed`; si no, `WrongPhase`. Comprueba la huella como las demás decisiones. Pone `spec_unreviewed = false`, `redrafted = false`, fase `ReviewingSpec` y el suceso `Info` «Revisión de la propuesta pedida». A partir de ahí es una ronda normal, con su corrección automática de bloqueantes.
5. **Vuelve a `false`** también en `Engine::revise`, y al pedir cambios de lo especificado desde el resultado. Aprobar no lo cambia.
6. **Ronda siguiente.** No cambia nada: el revisor de diseño recibe la diferencia desde lo último que se revisó, así que ve juntos todos los cambios sin revisar.
7. **Puente.** `DecisionInput::RequestChanges` acepta `skipReview` (falso si falta) y hay un `kind: "review"` con `tree`. `decide_run` no cambia: ya lanza el avance.
8. **Ventana.**
   - En «Pedir cambios» de la propuesta, bajo el comentario, casilla «No volver a revisarla» con el texto «Para retoques: es más rápido y gasta menos, pero nadie comprobará la propuesta nueva.» Desmarcada siempre al abrir el formulario y no se guarda. Enviar respuestas a las dudas sin abrir el formulario revisa, como hoy.
   - Con `specUnreviewed` en `awaitingSpec`: aviso junto al botón de aprobar «Nadie ha revisado esta versión de la propuesta.», y botón secundario «Revisarla ahora» en la barra de decisión, mientras el formulario está cerrado y no hay respuestas por enviar.
   - En «Revisión», bajo el título: «Estas revisiones son de una versión anterior de la propuesta.» si hay revisiones. Se muestra siempre que `specUnreviewed` y se estén viendo las de la propuesta.
   - El aviso de bloqueantes sin resolver, con `specUnreviewed`, termina en «en la última revisión, que es de una versión anterior.».
   - Los hallazgos anteriores se siguen pudiendo marcar y descartar.

## Riesgos

- Aprobar algo sin revisar. Es decisión de quien usa la app, está desmarcado por defecto y se avisa donde se aprueba. La revisión del código no se salta nunca.

## Descartado

- Que la app decida sola cuándo un cambio es pequeño: un número cambiado puede ser lo más importante de la propuesta.
- Recordar la casilla marcada: se acabaría saltando la revisión sin querer.
