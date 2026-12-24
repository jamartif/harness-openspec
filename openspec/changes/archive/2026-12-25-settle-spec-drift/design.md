## Uso (`usage_report`)

Una ejecución es mixta si sus `attempts` tienen más de un `implementer`, como hasta ahora, o si alguna llamada de implementación que terminó en error usó una elección distinta del `implementer` del primer intento y de las `choice` de sus intentos con refuerzo. Las llamadas con refuerzo no la hacen mixta.

Un error del agente antes de cambiar de modelo no guarda intento: la llamada fallida es la única huella.

## Búsqueda (`stem`)

Regla nueva, antes de las terminaciones: una palabra acabada en «es» o en «e» cuyo resto tiene exactamente tres letras y acaba en consonante o «y» se reduce a ese resto. Así coinciden «red» y «redes», «ley» y «leyes», y también «base» y «bases». «clases» y las palabras más largas no cambian. La evaluación con los documentos de Ariadna debe seguir en 28 de 30 o más.

## Lo que se corrige solo en el texto

Que una llamada fallida no guarde sus tokens es una limitación, no un acierto: el límite por ejecución no los cuenta. Guardarlos exige que cada adaptador los devuelva junto al error; se queda documentado hasta que se vea que importa.
