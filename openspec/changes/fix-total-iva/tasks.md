## 1. Implementación

- [ ] 1.1 Usar la constante IVA con el 21 % en total.py
  En `total.py`, añade a nivel de módulo la constante `IVA = 0.21` (el 21 % expresado en tanto por uno) y cambia el cuerpo de `total(precios)` para que devuelva `sum(precios) * (1 + IVA)` en lugar de `sum(precios) * 1.12`. Mantén el nombre y la firma de `total`. No añadas validaciones ni funciones nuevas. No modifiques `test_total.py` ni `.github/workflows/ci.yml`. Casos límite: una lista vacía debe devolver 0. Comprobar desde la raíz con `python3 -m unittest -v` que el test existente `test_aplica_el_iva` pasa (para `[100]` el resultado es 121 dentro de la tolerancia de `assertAlmostEqual`).
