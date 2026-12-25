## ADDED Requirements

### Requirement: Importar petición desde Jira
The system SHALL permitir abrir desde la petición nueva el buscador de Jira, con la misma vista previa, sugerencia de tipo y confirmación antes de sustituir un borrador que en Azure DevOps. SHALL mostrar un solo buscador abierto a la vez.

#### Scenario: Usar una tarea de Jira como petición
- **WHEN** el usuario elige una tarea de Jira y pulsa usarla como petición
- **THEN** el cuadro se rellena con el texto normalizado, que empieza por la clave de la tarea, y el tipo cambia según corresponda
- **AND** la ejecución no empieza sola

#### Scenario: Los dos proveedores conectados
- **WHEN** el proyecto tiene conectados Azure DevOps y Jira y el usuario pasa de un buscador al otro
- **THEN** cada uno muestra su propia conexión y sus propios resultados
