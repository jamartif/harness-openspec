## Why

El coste de una petición solo se ve al entregarla. En una petición real de cinco rondas, cada una costó unos 3 $ (alrededor de 1 $ redactar y 2 $ revisar) y no se supo hasta el final.

## What Changes

- Al pedir cambios, en la propuesta o en el resultado, se ve lo gastado hasta ahora en esa petición.
- En la propuesta se ve además lo que costó la última redacción y la última revisión, como referencia para decidir si pedir otra ronda y si volver a revisarla.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `run-window`: el gasto a la vista al pedir cambios.

## Impact

Solo `ui/src/lib`: los datos ya están en la ejecución (`calls`). Sin dependencias nuevas.
