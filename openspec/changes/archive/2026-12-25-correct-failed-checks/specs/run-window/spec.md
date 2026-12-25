## ADDED Requirements

### Requirement: Corregir comprobaciones desde la ventana
The system SHALL mostrar las comprobaciones que fallan junto a los comentarios, con su registro como texto, y dejar elegir ambas cosas para una sola corrección. SHALL pedir que se arregle la causa sin desactivar ni debilitar la comprobación.

#### Scenario: Elegir comprobación y comentario
- **WHEN** el usuario elige una comprobación y un comentario
- **THEN** la petición incluye los dos, y se puede leer entera antes de empezar

#### Scenario: Comprobaciones en marcha
- **WHEN** quedan comprobaciones sin terminar
- **THEN** se avisa de que pueden aparecer más fallos
