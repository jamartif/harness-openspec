## ADDED Requirements

### Requirement: Crear la pull request en GitHub
The system SHALL crear, solo cuando el usuario lo pida, la *pull request* de la rama entregada y subida a GitHub, con la CLI `gh` y su sesión. SHALL NOT pedir ni guardar credenciales, fusionar, crear una segunda si ya hay una abierta para esa rama, ni dar a un agente acceso a esta acción.

#### Scenario: Creada
- **WHEN** el usuario confirma el título y la descripción
- **THEN** existe una *pull request* de `harness/<id>` a la rama de partida
- **AND** la ejecución recuerda su número, su dirección y su estado

#### Scenario: Ya había una abierta
- **WHEN** la rama ya tiene una *pull request* abierta
- **THEN** se enlaza esa y no se crea otra

#### Scenario: Sin sesión o sin permiso
- **WHEN** falta la CLI, la sesión, el permiso o la red
- **THEN** se explica qué falta, no cambia nada y se puede reintentar

#### Scenario: Creada pero sin estado
- **WHEN** GitHub crea la *pull request* y falla la consulta posterior
- **THEN** se guarda como creada, sin comprobaciones

### Requirement: Texto propuesto para la pull request
The system SHALL proponer el título y la descripción a partir del cambio aprobado: por qué, qué cambia, las tareas, las comprobaciones y los tests existentes modificados. SHALL NOT incluir la petición original, los modelos, los costes, los hallazgos de los revisores ni rutas del equipo.

#### Scenario: Cambio con resumen
- **WHEN** se prepara la *pull request* de un cambio entregado
- **THEN** la descripción lleva el resumen, las tareas y el resultado de cada comprobación

#### Scenario: Comprobación que ya fallaba
- **WHEN** una comprobación falla igual que antes del cambio
- **THEN** la descripción lo dice así

### Requirement: Estado de la pull request
The system SHALL consultar si la *pull request* está abierta, fusionada o cerrada, sus comprobaciones y su revisión, y conservar lo último que supo.

#### Scenario: Comprobación fallida
- **WHEN** una comprobación de GitHub falla
- **THEN** se guarda su nombre entre las fallidas

#### Scenario: Consulta fallida
- **WHEN** no se puede consultar
- **THEN** se conserva el estado anterior
