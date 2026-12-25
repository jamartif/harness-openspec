# total Specification

## Purpose

Calcular el importe total de una lista de precios aplicando el IVA general.

## Requirements

### Requirement: Total con IVA

The system SHALL calcular el total de una lista de precios aplicando un IVA del 21 % y SHALL usar una constante llamada `IVA` para el tipo aplicado.

#### Scenario: Aplica el IVA del 21 %
- **WHEN** se calcula el total de precios `[100]`
- **THEN** devuelve 121, es decir, 100 más el 21 % de IVA

#### Scenario: Varios precios
- **WHEN** se calcula el total de precios `[100, 50]`
- **THEN** devuelve 181,5, es decir, 150 más el 21 % de IVA

#### Scenario: Lista vacía
- **WHEN** se calcula el total de una lista vacía
- **THEN** devuelve 0
