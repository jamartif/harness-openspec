## MODIFIED Requirements

### Requirement: Comparar modelos que implementan
The system SHALL mostrar, por cada modelo y esfuerzo que implementa, las tareas hechas, las resueltas a la primera, las que necesitaron refuerzo, los bloqueantes de la revisión y los tokens y el coste por tarea hecha.

#### Scenario: Dos modelos en el mismo proyecto
- **WHEN** unas ejecuciones usaron un modelo para implementar y otras usaron otro
- **THEN** cada modelo tiene su fila con esas cifras

#### Scenario: Dos esfuerzos del mismo modelo
- **WHEN** unas ejecuciones implementaron con un esfuerzo y otras con otro
- **THEN** cada esfuerzo tiene su fila

#### Scenario: Tarea reintentada
- **WHEN** una tarea falla, el usuario reintenta y entonces se resuelve
- **THEN** no cuenta como resuelta a la primera

#### Scenario: Ejecuciones anteriores
- **WHEN** una ejecución se guardó sin registrar sus intentos
- **THEN** no entra en esta comparación

#### Scenario: Cambio de modelo a medias
- **WHEN** en una ejecución cambió el modelo que implementa o su esfuerzo, aunque el primero no llegara a responder
- **THEN** no entra en esta comparación y se dice cuántas hay así

#### Scenario: Bloqueante descartado
- **WHEN** el usuario descarta un bloqueante de la revisión del código
- **THEN** deja de contar entre los bloqueantes del modelo que implementó
