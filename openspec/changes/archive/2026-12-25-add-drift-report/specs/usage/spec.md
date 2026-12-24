## MODIFIED Requirements

### Requirement: Uso por proyecto
The system SHALL mostrar, para cada proyecto, las llamadas, los tokens, el coste y el tiempo de cada modelo en cada función, incluidas las ejecuciones descartadas.

#### Scenario: Consultar el uso
- **WHEN** el usuario abre el uso de un proyecto con ejecuciones
- **THEN** ve una fila por función y modelo con sus llamadas, tokens, coste y tiempo

#### Scenario: Datos sin informar
- **WHEN** alguna llamada no informó de su coste o de sus tokens
- **THEN** se dice cuántas son
- **AND** no se cuentan como cero

#### Scenario: Sin ejecuciones
- **WHEN** el proyecto no tiene ejecuciones con llamadas
- **THEN** se dice que todavía no hay nada que medir

#### Scenario: Comprobación de especificaciones
- **WHEN** se han comprobado las especificaciones, aunque se cancelara
- **THEN** sus llamadas cuentan en el uso del proyecto
