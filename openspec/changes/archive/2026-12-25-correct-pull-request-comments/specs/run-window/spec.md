## ADDED Requirements

### Requirement: Corregir comentarios desde la ventana
The system SHALL mostrar los comentarios pendientes de la *pull request* como texto, dejar elegir cuáles corregir y enseñar la petición completa antes de enviarla a los modelos. SHALL NOT elegir ninguno por su cuenta.

#### Scenario: Elegir y empezar
- **WHEN** el usuario elige comentarios y empieza la corrección
- **THEN** se abre la petición nueva, que dice qué *pull request* corrige

#### Scenario: Falla al empezar
- **WHEN** no se puede empezar
- **THEN** se ve el motivo y se conserva lo elegido

#### Scenario: Corrección entregada
- **WHEN** termina una corrección
- **THEN** se ofrece subirla a la *pull request* o como rama aparte, con el destino a la vista
