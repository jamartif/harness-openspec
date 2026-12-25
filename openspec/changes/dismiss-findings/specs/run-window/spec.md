## ADDED Requirements

### Requirement: Descartar hallazgos
The system SHALL ofrecer «No es un problema» en cada hallazgo de la última revisión mientras espera la decisión del usuario, y SHALL mostrar los descartados aparte con la opción de deshacerlo.

#### Scenario: Descartar desde la revisión
- **WHEN** el usuario pulsa «No es un problema» en un hallazgo
- **THEN** desaparece de los hallazgos y de los que se pueden corregir
- **AND** aparece en «Descartados (1)» con «Deshacer»

#### Scenario: Varios revisores señalaron lo mismo
- **WHEN** se descarta un hallazgo agrupado
- **THEN** se descartan todas sus redacciones

#### Scenario: Ejecución terminada
- **WHEN** se abre una ejecución entregada con hallazgos descartados
- **THEN** se ven, sin botones para cambiarlos
