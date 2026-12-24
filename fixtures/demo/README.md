# Demo del carrito

Proyecto Node pequeño y sin dependencias. Calcula el total de un carrito de la compra en céntimos enteros y formatea importes en euros para `es-ES`.

Requiere Node 22 y módulos ES (`"type": "module"`).

## Estructura

- `src/carrito.js`: `subtotal`, `aplicarDescuento` y `total`.
- `src/formato.js`: `formatearEuros`.
- `test/`: tests con el ejecutor integrado de Node.

## Ejecutar los tests

Desde esta carpeta:

```sh
node --test
```
