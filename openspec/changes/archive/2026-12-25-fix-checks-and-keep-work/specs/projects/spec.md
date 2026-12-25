## ADDED Requirements

### Requirement: Orden de arreglo de una comprobación
The system SHALL permitir guardar con cada comprobación una orden opcional que la arregle y proponerla para los formateadores que reconoce. SHALL NOT guardarla ni ejecutarla sin que el usuario la confirme.

#### Scenario: Formateador reconocido
- **WHEN** una comprobación es `cargo fmt --all --check` y no tiene orden de arreglo
- **THEN** se ofrece usar `cargo fmt --all`, que se guarda solo al guardar la configuración

#### Scenario: Orden no reconocida
- **WHEN** la comprobación no es un formateador conocido
- **THEN** el campo queda vacío y se puede escribir a mano
