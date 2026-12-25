## Why

La comprobación `verify` de `.github/workflows/ci.yml` ejecuta `python3 -m unittest -v` y falla en GitHub. Hoy `total.py` devuelve `sum(precios) * 1.12`, de modo que `total([100])` produce `112.00000000000001`, mientras que `test_total.py` espera `121` porque el IVA aplicable es del 21 %. Además, el tipo de IVA está escrito directamente en la expresión en lugar de residir en una constante.

## What Changes

- En `total.py`, definir una constante `IVA` con el tipo de IVA del 21 % y usarla en el cálculo del total en lugar del `1.12` fijo, de forma que `total([100])` devuelva 121.
- Mantener sin cambios `test_total.py` y `.github/workflows/ci.yml`: la comprobación no se desactiva ni se debilita; vuelve a pasar porque el cálculo es correcto.

## Capabilities

### New Capabilities

- `total`: cálculo del importe total de una lista de precios aplicando el IVA del 21 %, con el tipo en una constante `IVA`.

### Modified Capabilities

Ninguna.

## Impact

- `total.py`: único archivo modificado; cambia el resultado de `total(precios)` de aplicar un 12 % a aplicar un 21 % de IVA y extrae el tipo a la constante `IVA`.
- `test_total.py`: no se modifica; el test existente `test_aplica_el_iva` pasa a estar en verde.
- `.github/workflows/ci.yml`: no se modifica; el trabajo `verify` sigue ejecutando `python3 -m unittest -v` sin cambios.
- No hay otros consumidores de `total.py` en el repositorio fuera de `test_total.py`.