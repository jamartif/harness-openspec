## ADDED Requirements

### Requirement: Cambio solo de especificaciones
The system SHALL admitir un cambio que solo corrige especificaciones, sin tareas de código. Tras aprobar la propuesta SHALL pasar a la aprobación del resultado sin llamar a quien implementa.

#### Scenario: Corregir una especificación
- **WHEN** la petición pide que la especificación describa lo que el código ya hace y el usuario aprueba la propuesta
- **THEN** el resultado solo cambia archivos de OpenSpec
- **AND** al aprobarlo se entrega una rama como en cualquier otro cambio

#### Scenario: Propuesta sin tareas ni especificaciones
- **WHEN** la propuesta no tiene tareas y no cambia ninguna especificación
- **THEN** no es válida y se pide una corrección
