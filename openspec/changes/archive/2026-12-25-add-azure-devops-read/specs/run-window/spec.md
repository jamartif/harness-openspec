## ADDED Requirements

### Requirement: Importar petición desde Azure DevOps
The system SHALL permitir abrir desde la petición nueva de un proyecto el buscador de Azure DevOps, previsualizar una tarea o un bug y rellenar con ella el texto y el tipo de la petición para que el usuario pueda revisarla y editarla antes de empezar.

#### Scenario: Usar una tarea como petición
- **WHEN** el usuario elige una tarea o un bug de Azure DevOps y pulsa usarla como petición
- **THEN** el cuadro de la petición se rellena con el texto normalizado y el tipo cambia a «Bug» o «Cambio» según corresponda
- **AND** la ejecución no empieza sola hasta que el usuario la envíe

#### Scenario: Borrador ya escrito
- **WHEN** el cuadro de la petición ya tiene otro texto escrito y el usuario intenta importar una tarea encima
- **THEN** se pide confirmación antes de sustituir el texto actual
