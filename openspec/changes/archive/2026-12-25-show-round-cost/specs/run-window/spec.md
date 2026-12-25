## ADDED Requirements

### Requirement: Gasto a la vista al pedir cambios
The system SHALL mostrar, al pedir cambios en la propuesta o en el resultado, el coste conocido de la petición hasta ese momento y, en la propuesta, el de la última redacción y la última revisión. SHALL decir cuándo falta el coste de alguna llamada.

#### Scenario: Otra ronda de la propuesta
- **WHEN** el usuario va a pedir cambios en la propuesta
- **THEN** ve lo gastado en la petición y lo que costó la última vez redactarla y revisarla

#### Scenario: Llamadas sin coste
- **WHEN** alguna llamada no informó de su coste
- **THEN** el importe se presenta como un mínimo y se dice cuántas faltan

#### Scenario: Ningún coste conocido
- **WHEN** ninguna llamada informó de su coste
- **THEN** no se muestra ningún importe
