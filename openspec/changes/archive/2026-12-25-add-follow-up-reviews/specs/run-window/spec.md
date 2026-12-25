## ADDED Requirements

### Requirement: Hallazgos entre rondas
The system SHALL indicar en cada hallazgo que viene de una ronda anterior desde cuál está pendiente, y SHALL mostrar los resueltos en la última ronda con el motivo.

#### Scenario: Hallazgo pendiente
- **WHEN** un hallazgo de la ronda 1 sigue abierto en la ronda 3
- **THEN** se ve «Pendiente desde la ronda 1», también al elegir qué corregir

#### Scenario: Hallazgos resueltos
- **WHEN** la última ronda da por resueltos dos hallazgos
- **THEN** un desplegable «Resueltos en esta ronda (2)» muestra cada problema y por qué se considera resuelto
