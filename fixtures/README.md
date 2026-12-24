# Tareas conocidas de la demo

Esta guía queda fuera de `demo/` a propósito: los agentes que trabajan en una copia de la demo no deben leer la solución.

El proyecto tiene dos tareas conocidas: un bug que ya existe en el código y una mejora que todavía no está implementada.

## Bug conocido: descuentos fuera de 0–100

`aplicarDescuento` y `total` no validan el porcentaje de descuento. Un descuento mayor que 100 produce un importe negativo, y uno negativo aumenta el precio. No hay ningún test que cubra esos casos.

Se reproduce desde `fixtures/demo` con:

```sh
node -e "import('./src/carrito.js').then(({ total }) => console.log(total([{ precioCentimos: 10000, cantidad: 1 }], { descuento: 120 })))"
```

Ahora mismo imprime `-1505`, porque aplica un 120 % de descuento sobre 100 € y luego suma el envío de 4,95 €.

Lo esperado tras corregirlo es que un porcentaje fuera de 0–100 (por ejemplo, `120` o `-5`) se rechace con un error `RangeError`, también al llamar a `total`, y que se añadan tests para los límites y los valores fuera de rango.

## Mejora conocida: envío gratis a partir de 50 €

Actualmente el envío de 4,95 € se cobra siempre que el carrito no esté vacío, independientemente del importe. La mejora consiste en no cobrar envío cuando el importe tras aplicar el descuento sea de 50 € o más.

Petición de ejemplo para el harness:

> Añade envío gratis cuando el importe del carrito tras aplicar el descuento sea de 50 € o más. Mantén el envío de 4,95 € por debajo de ese importe y añade tests que cubran el límite.
