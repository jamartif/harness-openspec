## MODIFIED Requirements

### Requirement: Activar una skill
The system SHALL activar una skill solo cuando el usuario lo pide, después de poder ver su contenido, su origen y lo que ocupa, y solo para las funciones que elija. SHALL NOT activar ninguna por su cuenta. Sin ninguna función, SHALL quedar disponible solo para los agentes propios que la elijan.

#### Scenario: Skill del repositorio
- **WHEN** el repositorio trae skills
- **THEN** se ofrecen sin activar y se dice que las escribió quien puede cambiar el repositorio

#### Scenario: Cambia mientras se mira
- **WHEN** la skill cambia entre que se muestra y se activa
- **THEN** no se activa y se pide volver a abrirla

#### Scenario: Partes que no funcionarán
- **WHEN** la skill pide ejecutar comandos, usar otras herramientas o incluye archivos que no se entregan
- **THEN** se avisa antes de activarla

#### Scenario: Demasiado grande
- **WHEN** la skill supera el tamaño admitido
- **THEN** se ve, con el motivo, pero no se puede activar

#### Scenario: Sin función
- **WHEN** el usuario desmarca todas las funciones de una skill activa
- **THEN** sigue activa y se dice que solo la usan los agentes que la elijan
