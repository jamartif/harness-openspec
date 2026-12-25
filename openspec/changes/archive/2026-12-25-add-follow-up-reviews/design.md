## Medición previa (25-12-2026, Claude Opus 5.6)

Se repitieron con el encargo de seguimiento las rondas 2 a 5 guardadas de una petición real de Ariadna.

| | Coste por revisión | Bloqueante conocido de la ronda 2 |
|---|---|---|
| Revisión entera | 1,79-2,14 $ | 3 de 3 |
| Seguimiento, primer texto (8 pruebas) | 0,48-0,91 $ | 1 de 2 |
| Seguimiento, texto final (2 pruebas, solo ronda 2) | 1,17 y 1,22 $ | 2 de 2 |

El primer texto ahorraba más, pero dejó pasar un bloqueante una vez. El texto final pide recorrer enteros los flujos que cambian. Se espera un ahorro de cerca del 38 % por ronda repetida. La muestra es pequeña.

El bloqueante de la ronda 4 ya constaba como menor desde la 3. Lo marcaron como bloqueante 1 de 2 revisiones enteras; las 2 de seguimiento no lo subieron, pero sigue pendiente y a la vista.

## Decisiones

1. **Solo el revisor de diseño** (rápido y completo). Es el único medido. El de comprensión debe leer como alguien que llega de nuevas.
2. **El código se entrega igual que ahora.** Leer es lo que cuesta, no tener el archivo en la carpeta; así el revisor puede ampliar si duda.
3. **`Review` guarda el commit revisado** (`commit: Option<String>`, `run.head` al revisar). La diferencia es `ws.diff(<commit anterior>)`, filtrada a `openspec/changes/<id>/`, con las rutas relativas a la carpeta del cambio.
4. **Cuándo hay seguimiento.** Se busca la última revisión con `kind == Design` y sin agente. Se hace revisión entera, como hoy, si: no existe; no tiene `commit`; la diferencia no se puede calcular; más del 60 % de los bytes de la propuesta actual son líneas añadidas (las borradas y el contexto no cuentan: en propuestas cortas pesan más que el cambio; en las rondas reales de Ariadna fue entre el 16 y el 48 %, y en propuestas reescritas enteras, entre el 76 y el 96 %); o la propuesta se rehace después de haber escrito código (`run.spec_feedback` con `after_code`). Un fallo al calcular la diferencia no detiene la ejecución. Una diferencia vacía sí permite seguimiento.
5. **Archivos añadidos a la carpeta**: `anteriores.md` (hallazgos numerados desde 1, en el orden de `findings` de la revisión anterior) y `cambios.diff`. No cuentan para validar citas: una cita que solo esté ahí no vale.
6. **Esquema de seguimiento**: el de siempre más `previous`, obligatorio: `[{number, resolved, note}]`. `ReviewOutput.previous` es opcional al leer. La primera ronda y los demás revisores usan el esquema actual, sin cambios.
7. **La app conserva lo pendiente.** `findings` de la nueva revisión = hallazgos nuevos validados + anteriores no resueltos, en ese orden. Un anterior sin respuesta, o con respuestas contradictorias, sigue abierto. Un número que no existe se ignora. Un anterior conserva `blocking` y su cita tal cual (ya se validó en su ronda) y lleva `since`: el suyo si lo tenía o, si no, la ronda de la revisión anterior. Como los pendientes van en `findings`, el freno por bloqueantes, la corrección automática y los hallazgos marcables funcionan sin cambios.
8. **Sin duplicados.** Si un hallazgo nuevo equivale (`same_finding`) a uno anterior abierto, queda uno solo: el nuevo, con el `since` del anterior y `blocking` si lo era cualquiera de los dos.
9. **Resueltos**: `Review.resolved: Vec<ResolvedFinding>` con `{problem, blocking, since, note}`, solo para enseñarlos.
10. `Finding.since: Option<u8>`: se ignora si lo envía un modelo.

## Riesgos

- El seguimiento puede no ver un fallo que una revisión entera sí vería. Lo mitigan el paso 5 del encargo, que el código siga disponible y que la revisión del código implementado no cambia. Si en uso real se escapan bloqueantes, se vuelve a la revisión entera.
- Una nota «resuelto» equivocada cerraría un hallazgo. Por eso los resueltos se ven, con el motivo.

## Descartado

- **Mapa de código para el redactor**: ahorraba un 28 % en la primera redacción, pero cerca de un 7 % del total, y su primera versión hacía olvidar documentación.
- **Continuar la sesión de la CLI**: no todas lo permiten igual y ataría las rondas a una caché que caduca.

## Texto del encargo

Va en `crates/core/prompts/review-follow-up.md`, entre el encargo del revisor y las reglas de los hallazgos (detrás de cualquier texto propio de la revisión completa). Literal:

```text
ESTA ES UNA NUEVA RONDA
Ya se revisó entera la versión anterior de esta propuesta. En anteriores.md están los hallazgos de esa revisión y en cambios.diff, lo que ha cambiado desde entonces.
1. Lee primero anteriores.md, cambios.diff y la propuesta actual (proposal.md, design.md, tasks.md y specs/).
2. En previous, di de cada hallazgo anterior, por su número, si la versión actual lo resuelve (resolved) y en qué te basas (note, una frase). No los repitas en findings: la app conserva los que sigan abiertos. Solo si uno que no bloqueaba debe bloquear ahora, inclúyelo en findings como bloqueante y explica por qué.
3. Aplica las comprobaciones de arriba a lo que ha cambiado y a lo que esos cambios afectan: qué pasa en cada pantalla, dato guardado o llamada que dependía del comportamiento anterior, también con acciones seguidas y respuestas que llegan tarde.
4. No vuelvas a contrastar con el código lo que no ha cambiado, salvo que un cambio lo ponga en duda. En codigo/ busca con Grep y lee solo las partes que necesites, no los archivos enteros.
5. Antes de responder, recorre de principio a fin cada flujo que la propuesta cambia, no solo lo que cambió en esta ronda: para cada dato que antes era fijo o inmediato y ahora puede variar, faltar o tardar, busca en codigo/ todos los sitios que lo usan y comprueba qué queda en pantalla y qué se guarda. La revisión anterior pudo pasar algo por alto.
Un bloqueante en una parte que no ha cambiado sigue siendo un bloqueante: si lo ves, inclúyelo.
```
