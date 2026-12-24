## ADDED Requirements

### Requirement: Reglas vigentes a salvo
The system SHALL entregar la especificación vigente de cada capacidad que toca el cambio a los revisores que contrastan la propuesta con el código, y SHALL pedirles que señalen como bloqueante cualquier regla que desaparezca sin que la propuesta lo diga.

#### Scenario: El redactor resume un requisito
- **WHEN** la propuesta modifica un requisito y omite una regla vigente sin decirlo
- **THEN** el revisor de diseño dispone del texto vigente para comprobarlo

#### Scenario: Capacidad nueva
- **WHEN** el cambio crea una capacidad que no existía
- **THEN** se revisa como hasta ahora
