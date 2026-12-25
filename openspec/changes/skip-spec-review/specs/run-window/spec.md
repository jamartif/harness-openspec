## ADDED Requirements

### Requirement: Propuesta sin revisar a la vista
The system SHALL ofrecer, al pedir cambios en la propuesta, no volver a revisarla, desmarcado cada vez que se abre el formulario. Mientras la propuesta que se decide no se haya revisado, SHALL decirlo donde se aprueba y donde se ven las revisiones, y ofrecer revisarla.

#### Scenario: Pedir un retoque
- **WHEN** el usuario marca que no se vuelva a revisar y envía los cambios
- **THEN** la propuesta nueva se muestra con el aviso de que nadie la ha revisado

#### Scenario: Revisiones de una versión anterior
- **WHEN** la propuesta no se ha revisado y el usuario abre las revisiones
- **THEN** ve las anteriores con el aviso de que son de otra versión

#### Scenario: Revisarla ahora
- **WHEN** el usuario pide revisar la propuesta
- **THEN** empieza la revisión y el aviso desaparece
