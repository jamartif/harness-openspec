## Decisiones

1. **`Finding.dismissed: bool`** (`#[serde(default)]`, se omite si es falso). Se guarda en el propio hallazgo de su revisión: no hay lista aparte que pueda desajustarse. Si lo envía un modelo, se ignora (`validate_findings` lo pone a `false`).
2. **`Engine::dismiss(id, target, findings, dismissed)`**. `target`: `ReviewStage` (`spec` o `diff`). `findings`: lista de `FindingRef { quote, problem }`, con el texto exacto (la ventana agrupa a varios revisores y manda todos los del grupo). Solo en `AwaitingSpec` con `spec` y en `AwaitingResult` con `diff`; si no, `WrongPhase`. Toma el cerrojo de la ejecución. Actúa sobre la última ronda. Si alguno no existe en ella, error de datos no válidos sin cambiar nada. No cambia la fase, ni el árbol que se aprueba.
3. **Deshacer** pone `dismissed = false` en esos hallazgos y en los equivalentes (`same_finding`) de rondas anteriores de la misma etapa; si no, volvería a descartarse solo.
4. **Lo descartado de una etapa** es todo hallazgo con `dismissed` de cualquier ronda de esa etapa, sin repetir equivalentes.
5. **Encargo.** Si hay algo descartado en la etapa, todos sus revisores (también los agentes propios) reciben `descartados.md`, con el mismo formato que `anteriores.md` pero sin numerar ni decir si bloqueaba, y este párrafo antes de las reglas de los hallazgos:

   ```text
   En descartados.md hay hallazgos de revisiones anteriores que quien pidió el cambio ha decidido que no son un problema. No los repitas, tampoco con otras palabras.
   ```

   El archivo no vale para citas. Sin nada descartado, los encargos y las carpetas quedan idénticos a los de hoy. La revisión de la reproducción de un bug no cambia.
6. **Repetidos.** Tras validar una revisión, un hallazgo equivalente a uno descartado nace con `dismissed = true`, salvo que el nuevo bloquee y ninguno de los descartados equivalentes bloqueara.
7. **Seguimiento.** Los descartados no van en `anteriores.md` ni se conservan como pendientes ni como resueltos. La numeración es la de los que sí van.
8. **Dejan de contar** en: el freno por bloqueantes, la corrección automática, lo que se manda corregir, `merge_findings` y los bloqueantes del uso del proyecto.
9. **Comando** `dismiss_findings { id, target, findings, dismissed }`, sin valor de vuelta; avisa del cambio como los demás comandos que modifican una ejecución.
10. **Ventana.** `latestFindings` deja fuera los descartados, así que recuentos, avisos y selección salen bien sin más cambios; `latestDismissed` da los descartados. El botón «No es un problema» está en cada hallazgo de «Revisión» y en la lista de «Pedir cambios». Los descartados van en un desplegable «Descartados (N)» con «Deshacer». Los botones solo aparecen mientras se espera esa decisión. Un hallazgo agrupado descarta todas sus redacciones.

## Riesgos

- `same_finding` compara textos y puede esconder un hallazgo distinto pero parecido. Por eso no se borra nada, el desplegable dice cuántos hay y un bloqueante nuevo se muestra aunque el descartado fuera menor.

## Descartado

- Recordarlo para todo el proyecto: lo que no importa en un cambio puede importar en otro.
- Pedir un motivo: añade un paso, y quien quiera explicarlo tiene el comentario.
