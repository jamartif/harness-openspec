## ADDED Requirements

### Requirement: Limpieza tras la entrega
The system SHALL borrar la copia de trabajo y las carpetas de revisión de una ejecución entregada, y conservar su registro. Un fallo al borrarlas SHALL NOT convertir la entrega en fallida.

#### Scenario: Entrega terminada
- **WHEN** la rama se ha entregado
- **THEN** la copia de trabajo deja de ocupar disco
- **AND** la petición, las revisiones, el resumen del resultado y el uso siguen disponibles

## MODIFIED Requirements

### Requirement: Implementación verificada
The system SHALL implementar las tareas de una en una, ejecutar las comprobaciones después de cada una y guardar un commit solo si ninguna que pasaba al principio falla.

#### Scenario: La tarea rompe un test
- **WHEN** una comprobación que pasaba falla tras implementar
- **THEN** el agente recibe la salida del fallo y lo intenta una segunda vez
- **AND** si falla de nuevo, la ejecución se detiene y pide ayuda sin crear el commit

#### Scenario: El agente no cambia nada
- **WHEN** un agente termina una tarea sin modificar archivos
- **THEN** cuenta como intento fallido

#### Scenario: Tests existentes modificados
- **WHEN** el resultado cambia o quita líneas de un archivo de test que ya existía, o lo elimina o renombra
- **THEN** el resultado lo enumera de forma destacada

#### Scenario: Tests añadidos a un archivo existente
- **WHEN** el resultado solo añade líneas a un archivo de test que ya existía
- **THEN** el resultado lo enumera aparte, sin destacarlo como modificación
