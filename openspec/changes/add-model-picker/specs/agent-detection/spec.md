## ADDED Requirements

### Requirement: Modelos disponibles
The system SHALL obtener los modelos de cada CLI con la que puede trabajar preguntando al mismo ejecutable que usará para trabajar, sin enviar mensajes a ningún modelo ni datos del proyecto. El fallo de una CLI SHALL NOT impedir ver los modelos de las demás.

#### Scenario: Dos versiones instaladas
- **WHEN** hay dos versiones de Claude instaladas con listas distintas
- **THEN** se muestran los modelos de la que la app usa para trabajar

#### Scenario: Una CLI falla
- **WHEN** Claude no responde a tiempo y OpenCode sí
- **THEN** se ofrecen los modelos de OpenCode y se indica el problema de Claude

#### Scenario: Datos de la cuenta
- **WHEN** la respuesta de la CLI incluye datos de la cuenta
- **THEN** solo se usan los identificadores y nombres de los modelos
