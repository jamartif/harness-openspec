## ADDED Requirements

### Requirement: Comandos propuestos a la vista
En la propuesta de un proyecto nuevo, the system SHALL mostrar todos los comandos que se ejecutarán y avisar de que lo harán en el equipo del usuario con sus permisos al aprobarla.

#### Scenario: Antes de aprobar
- **WHEN** la propuesta espera una decisión
- **THEN** se ven los comandos de preparación y las comprobaciones completos

### Requirement: Repositorio de GitHub para un proyecto nuevo
Si un proyecto nuevo entregado no tiene remotos, the system SHALL ofrecer crear un repositorio privado en GitHub. Solo al confirmarlo, SHALL crearlo y subir la rama principal y la entregada, sin forzar. SHALL NOT fusionar nada.

#### Scenario: Repositorio creado
- **WHEN** el usuario confirma el nombre
- **THEN** el repositorio es privado, contiene las dos ramas y se puede crear la pull request

#### Scenario: Falla la subida
- **WHEN** el repositorio se crea y la subida falla
- **THEN** se explica el motivo y «Subir rama» completa lo que falta

#### Scenario: Nombre ocupado
- **WHEN** ya existe un repositorio con ese nombre
- **THEN** se explica, se conserva el formulario y no se sube nada
