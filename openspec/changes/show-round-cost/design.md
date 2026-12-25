## Contexto

`Run.calls` guarda en orden cada llamada con su función (`drafter`, `reviewer`, `implementer`) y `usage.costUsd`, que es nulo si la CLI no informa del coste. Las llamadas de una ronda van seguidas: redactar (con la búsqueda en documentos y los reintentos) y después los revisores.

## Decisiones

1. **`ui/src/lib/spending.ts`**, funciones puras:
   - `spent(calls): Spend`, con `Spend = { known: number | null; unknown: number }`: suma de los costes conocidos (nulo si no hay ninguno) y número de llamadas sin coste.
   - `lastRound(calls): { draft: Spend | null; review: Spend | null }`: el último tramo seguido de llamadas `drafter` y el último tramo seguido de `reviewer` posterior a alguna llamada `drafter` y sin ninguna `implementer` entre ambas, para no confundir la revisión del código con la de la propuesta. Nulo si no existe el tramo.
2. **Texto**, en `spendingText(calls, { round: boolean })`, que devuelve una lista de frases o vacía:
   - «Llevas gastados 6,42 USD en esta petición.» Con llamadas sin coste: «Llevas gastados al menos 6,42 USD en esta petición: 3 llamadas no informan del coste.» (singular: «1 llamada no informa del coste»).
   - Con `round`: «La última vez, redactarla costó 1,03 USD y revisarla 2,17 USD.» Si solo se conoce una de las dos: «La última vez, redactarla costó 1,03 USD.» o «La última vez, revisarla costó 2,17 USD.». Un tramo con alguna llamada sin coste lleva «al menos» delante de su importe. Un tramo sin ningún coste conocido se omite.
   - Si no se conoce ningún coste, no se muestra nada: decir «desconocido» no ayuda a decidir.
   - Importes con el formato de `cost()` de `format.ts`.
3. **Dónde.** En el formulario de «Pedir cambios», en un párrafo `.hint` al final. En la propuesta, con `round`, después de la casilla «No volver a revisarla»; en el resultado, sin `round`. Con el formulario cerrado no aparece.
4. El importe es el que informa la CLI. Con una suscripción puede no ser lo que se paga; la app ya lo muestra así en el resumen de la entrega y no se añade otra explicación.

## Descartado

- Predecir lo que costará la ronda: lo de la última vez es un dato; una predicción con dos o tres muestras, no.
- Pedir confirmación por encima de un importe: ya existe el límite de tokens.
