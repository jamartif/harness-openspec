## ADDED Requirements

### Requirement: Elegir el modelo de una lista
The system SHALL ofrecer, para cada función, los modelos que declara la CLI elegida, sin que el usuario tenga que escribir su identificador. SHALL NOT cambiar por su cuenta un modelo ya guardado ni elegir uno por el usuario.

#### Scenario: Elegir un modelo
- **WHEN** el usuario abre la configuración de un proyecto con OpenCode instalado
- **THEN** puede elegir en un desplegable cualquiera de los modelos que OpenCode ofrece

#### Scenario: Cambiar de CLI
- **WHEN** el usuario cambia la CLI de una función
- **THEN** la lista pasa a ser la de esa CLI y se le pide que elija un modelo

#### Scenario: Modelo guardado que ya no existe
- **WHEN** el modelo guardado no está entre los que ofrece la CLI
- **THEN** sigue elegido y se indica que no está disponible

#### Scenario: No se pueden detectar
- **WHEN** la CLI no responde o no está instalada
- **THEN** se explica el motivo y se puede reintentar o escribir el modelo

#### Scenario: Cambiar modelos en una ejecución atascada
- **WHEN** una ejecución necesita ayuda y el usuario pulsa «Cambiar modelos»
- **THEN** elige entre las mismas listas
