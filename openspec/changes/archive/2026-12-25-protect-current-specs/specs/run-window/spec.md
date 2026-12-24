## ADDED Requirements

### Requirement: Ver qué cambia en las especificaciones
The system SHALL mostrar, al aprobar la propuesta y el resultado, las líneas que se quitan y se añaden en cada requisito que el cambio modifica o retira, calculadas sin intervención de un agente.

#### Scenario: Se quita una regla
- **WHEN** la propuesta modifica un requisito y elimina una de sus líneas
- **THEN** esa línea se ve como quitada, sin tener que abrir nada

#### Scenario: Requisito retirado
- **WHEN** la propuesta retira un requisito
- **THEN** se indica que se quita entero y se ve su texto

#### Scenario: Solo se añaden requisitos
- **WHEN** el cambio no modifica ni retira ningún requisito
- **THEN** no se muestra este apartado
