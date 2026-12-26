## ADDED Requirements

### Requirement: Petición de proyecto nuevo
En una petición de proyecto nuevo, the system SHALL pedir al redactor la tecnología, la estructura, una primera versión pequeña y los comandos de preparación y comprobación. SHALL indicarle qué herramientas hay instaladas. SHALL NOT ejecutar ningún comando propuesto antes de que el usuario apruebe la propuesta.

#### Scenario: Propuesta con comandos
- **WHEN** el redactor termina
- **THEN** la propuesta incluye los comandos y los revisores los reciben

#### Scenario: Sin comprobaciones
- **WHEN** el borrador no propone ninguna comprobación
- **THEN** se rechaza y se pide otro

### Requirement: Preparación en cada tarea de un proyecto nuevo
Tras cada tarea de un proyecto nuevo, the system SHALL ejecutar los comandos de preparación aprobados antes de las comprobaciones y SHALL conservar en la tarea los archivos que generen y no estén ignorados.

#### Scenario: Archivo de versiones
- **WHEN** la preparación crea el archivo de versiones bloqueadas
- **THEN** forma parte del commit de la tarea

#### Scenario: Falla la preparación
- **WHEN** un comando de preparación falla
- **THEN** el intento falla y el agente recibe su salida para corregirlo
