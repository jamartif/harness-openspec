## ADDED Requirements

### Requirement: Comentarios pendientes de la pull request
The system SHALL leer, solo cuando el usuario lo pida, los comentarios pendientes de la *pull request* de una rama entregada: hilos sin resolver, textos de revisiones y comentarios generales. SHALL avisar si falta alguno o está cortado. SHALL NOT responder, resolver ni guardar los comentarios.

#### Scenario: Hilo resuelto
- **WHEN** un hilo está resuelto u oculto
- **THEN** no aparece

#### Scenario: Consulta fallida
- **WHEN** falta la sesión, el permiso o la red
- **THEN** se explica qué falta y no cambia nada

### Requirement: Corrección de una pull request
The system SHALL empezar, con la petición que confirme el usuario, una ejecución nueva que parte de la rama entregada y recuerda la *pull request* que corrige. Pasa por las mismas aprobaciones y comprobaciones que cualquier otra. SHALL NOT empezarla si la *pull request* no está abierta o su rama tiene otros commits que la local.

#### Scenario: Empezada
- **WHEN** el usuario confirma los comentarios elegidos
- **THEN** existe una ejecución nueva que parte de `harness/<id>`
- **AND** la ejecución entregada no cambia

#### Scenario: Otros commits en la rama
- **WHEN** la rama de la *pull request* no coincide con la local
- **THEN** no empieza y se explica por qué

### Requirement: Subir la corrección a la pull request
The system SHALL subir la corrección entregada a la rama de su *pull request* solo cuando el usuario lo pida, sin forzar y si sigue abierta. SHALL permitir subirla como una rama aparte.

#### Scenario: Subida
- **WHEN** el usuario pide subirla a la *pull request*
- **THEN** la rama de la *pull request* avanza hasta la corrección

#### Scenario: Ya no está abierta
- **WHEN** la *pull request* se ha cerrado o fusionado
- **THEN** no se sube a su rama y se puede subir como rama aparte

#### Scenario: Corrección de una corrección
- **WHEN** se corrigen comentarios desde una corrección ya subida
- **THEN** el resultado va a la misma *pull request*
