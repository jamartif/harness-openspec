## ADDED Requirements

### Requirement: Modelo que respondió
The system SHALL registrar qué modelo respondió cuando lo elige la CLI, y mostrarlo junto al uso.

#### Scenario: Copilot elige el modelo
- **WHEN** una función usa Copilot con el modelo `auto`
- **THEN** en el uso se ve `auto` y el modelo que respondió
