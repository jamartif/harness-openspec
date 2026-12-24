# drift Specification

## Purpose

Avisar de las especificaciones de un proyecto que ya no describen su código.

## Requirements

### Requirement: Comparar especificaciones y código
The system SHALL comparar, cuando el usuario lo pida, cada capacidad de `openspec/specs/` con el código del último commit de la rama de partida, mediante agentes de solo lectura. SHALL NOT modificar el repositorio del usuario ni comprobar por su cuenta.

#### Scenario: El código hace otra cosa
- **WHEN** el código contradice un requisito
- **THEN** el informe muestra el requisito, qué hace el código, dónde y su prioridad

#### Scenario: Todo coincide
- **WHEN** no se encuentra ninguna diferencia
- **THEN** se dice, y se recuerda que no es una garantía

#### Scenario: Cambio en curso
- **WHEN** una diferencia ya está recogida en un cambio sin archivar de `openspec/changes/`
- **THEN** se pide al agente que no informe de ella

#### Scenario: Sin especificaciones
- **WHEN** el proyecto no tiene especificaciones
- **THEN** se explica cómo se crean y no se llama a ningún agente

### Requirement: Diferencias comprobables
The system SHALL mostrar solo diferencias sobre requisitos que existen y, si el código hace otra cosa, con una cita que está en el código.

#### Scenario: Cita inventada
- **WHEN** el agente cita un texto que no aparece en el archivo indicado
- **THEN** esa prueba no se muestra
- **AND** la diferencia tampoco, si decía que el código hace otra cosa y no tiene otra prueba

#### Scenario: Una capacidad falla
- **WHEN** no se puede comprobar una capacidad
- **THEN** se muestra el motivo junto al resultado de las demás

### Requirement: Informe con fecha
The system SHALL guardar el último informe de cada proyecto con su commit, y avisar si la rama de partida ha cambiado desde entonces.

#### Scenario: La rama ha avanzado
- **WHEN** hay commits nuevos después del informe
- **THEN** se avisa de que puede no estar al día

#### Scenario: Comprobación cancelada
- **WHEN** el usuario cancela una comprobación o cierra la app
- **THEN** se terminan sus procesos y se conserva el informe anterior

### Requirement: Petición desde una diferencia
The system SHALL ofrecer, para cada diferencia, preparar una petición que corrija el código o la especificación. SHALL NOT enviarla sin que el usuario la revise, ni perder un texto que tuviera sin enviar.

#### Scenario: Corregir la especificación
- **WHEN** el usuario elige corregir la especificación
- **THEN** se abre el proyecto con la petición escrita y sin enviar

#### Scenario: Había un texto sin enviar
- **WHEN** el proyecto ya tenía una petición a medias
- **THEN** se pide confirmación antes de reemplazarla
