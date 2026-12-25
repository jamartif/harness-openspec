## ADDED Requirements

### Requirement: Agentes de la petición
The system SHALL mostrar en una petición nueva los agentes propios del proyecto, todos elegidos, y permitir dejar fuera alguno solo para esa petición. La ejecución SHALL mostrar cuáles usa, qué tarea hace cada uno y qué ha encontrado cada revisor.

#### Scenario: Dejar uno fuera
- **WHEN** el usuario desmarca un agente y empieza la petición
- **THEN** esa ejecución no lo usa y sigue en el proyecto

#### Scenario: Proyecto sin agentes propios
- **WHEN** el proyecto no tiene agentes propios
- **THEN** ni la petición ni la ejecución muestran nada sobre ellos

#### Scenario: Agente borrado mientras tanto
- **WHEN** un agente elegido se borra del proyecto antes de empezar
- **THEN** no empieza y se dice que ya no está
