## ADDED Requirements

### Requirement: Skills de la petición
The system SHALL mostrar en una petición nueva las skills activas del proyecto, todas elegidas, y permitir quitar alguna solo para esa petición. La ejecución SHALL mostrar cuáles usa y para qué función.

#### Scenario: Quitar una
- **WHEN** el usuario desmarca una skill y empieza la petición
- **THEN** esa ejecución no la usa y sigue activa en el proyecto

#### Scenario: Proyecto sin skills
- **WHEN** el proyecto no tiene skills activas
- **THEN** la petición no muestra nada sobre ellas

#### Scenario: Skill retirada mientras tanto
- **WHEN** una skill elegida se quita del proyecto antes de empezar
- **THEN** no empieza y se dice cuál falta
