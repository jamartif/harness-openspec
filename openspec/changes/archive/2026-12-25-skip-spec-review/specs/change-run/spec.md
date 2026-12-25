## MODIFIED Requirements

### Requirement: Aprobación ligada al contenido
The system SHALL esperar la aprobación de la propuesta antes de implementar y la del resultado antes de entregar. Una aprobación SHALL valer solo para el contenido exacto que se mostró.

#### Scenario: Aprobación de un contenido anterior
- **WHEN** llega una aprobación cuya huella no coincide con el contenido actual
- **THEN** se rechaza y la ejecución sigue esperando

#### Scenario: Petición de cambios en la propuesta
- **WHEN** el usuario pide cambios con un comentario
- **THEN** la propuesta se redacta de nuevo con ese comentario y vuelve a revisarse, salvo que el usuario haya pedido que no

#### Scenario: Corrección del código
- **WHEN** el usuario pide corregir el código al ver el resultado
- **THEN** se añade una tarea con ese comentario, se implementa y se verifica

#### Scenario: Cambio de lo especificado
- **WHEN** el usuario pide cambiar lo especificado al ver el resultado
- **THEN** la propuesta se redacta de nuevo conservando el código hecho
- **AND** debe aprobarse otra vez antes de implementar

## ADDED Requirements

### Requirement: Propuesta rehecha sin revisar
The system SHALL permitir, al pedir cambios en la propuesta, que la versión nueva llegue a la decisión sin pasar por los revisores, y pedir después su revisión sin cambiar nada más. SHALL revisar la propuesta si no se pide lo contrario. La revisión del código SHALL hacerse siempre.

#### Scenario: Saltar la revisión
- **WHEN** el usuario pide cambios en la propuesta y que no se vuelva a revisar
- **THEN** la propuesta se redacta y se valida, y queda esperando la decisión sin llamar a ningún revisor
- **AND** consta que esa versión no se ha revisado

#### Scenario: Interrupción mientras se redacta
- **WHEN** la redacción se pausa o falla y después continúa
- **THEN** se conserva la decisión de no revisar

#### Scenario: Pedir la revisión después
- **WHEN** el usuario pide revisar una propuesta que no se ha revisado
- **THEN** pasa por los revisores como en cualquier ronda
- **AND** el revisor de diseño recibe todo lo que ha cambiado desde lo último que se revisó

#### Scenario: Cambios desde el resultado
- **WHEN** se piden cambios al ver el resultado
- **THEN** no se puede saltar la revisión
