## ADDED Requirements

### Requirement: Modelo de refuerzo
The system SHALL permitir elegir en cada proyecto un modelo de refuerzo opcional, distinto del que implementa.

#### Scenario: Elegir refuerzo
- **WHEN** el usuario activa el refuerzo y elige un modelo
- **THEN** las ejecuciones nuevas lo usan si una tarea falla dos veces

#### Scenario: Mismo modelo
- **WHEN** el refuerzo elegido es el mismo modelo que implementa
- **THEN** no se guarda y se pide otro

### Requirement: Límite de tokens
The system SHALL permitir fijar en cada proyecto un límite opcional de tokens por ejecución, y aplicarlo a las ejecuciones nuevas y a las que se reintenten desde la preparación.

#### Scenario: Fijar un límite
- **WHEN** el usuario guarda un límite
- **THEN** las ejecuciones nuevas se detienen al alcanzarlo
- **AND** las que ya habían pasado de la preparación conservan el suyo

#### Scenario: Límite no válido
- **WHEN** el valor no es un número dentro del rango admitido
- **THEN** no se guarda y se explica el rango
