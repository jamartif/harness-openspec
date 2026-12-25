## ADDED Requirements

### Requirement: Hallazgos descartados
The system SHALL permitir descartar hallazgos de la última revisión mientras se espera la decisión del usuario, y recuperarlos. Un hallazgo descartado SHALL NOT contar como bloqueante ni enviarse a corregir. The system SHALL informar de lo descartado a los revisores de las rondas siguientes.

#### Scenario: Descartar un bloqueante
- **WHEN** el usuario descarta el único bloqueante de la propuesta
- **THEN** la propuesta deja de tener bloqueantes y se conserva el hallazgo como descartado
- **AND** no cambia lo que se aprueba

#### Scenario: Se repite en otra ronda
- **WHEN** un revisor repite en la ronda siguiente un hallazgo descartado
- **THEN** aparece ya descartado

#### Scenario: Un aviso menor vuelve como bloqueante
- **WHEN** un hallazgo menor descartado vuelve en otra ronda como bloqueante
- **THEN** cuenta como bloqueante y no aparece descartado

#### Scenario: Deshacer
- **WHEN** el usuario recupera un hallazgo descartado
- **THEN** vuelve a contar como antes
- **AND** no se descarta solo en la ronda siguiente

#### Scenario: Fuera de una decisión
- **WHEN** se intenta descartar un hallazgo mientras trabaja un agente
- **THEN** se rechaza sin modificar nada
