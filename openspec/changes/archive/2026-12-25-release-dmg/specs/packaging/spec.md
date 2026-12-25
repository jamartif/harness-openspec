## ADDED Requirements

### Requirement: DMG al publicar una versión
Al publicar una release en GitHub, the system SHALL construir un DMG con la app y adjuntarlo a esa release junto con su SHA-256. SHALL comprobar antes la firma, el identificador y la versión de la app que contiene.

#### Scenario: Release publicada
- **WHEN** se publica la release `v1.0.0` y la versión de la app es 1.0.0
- **THEN** la release recibe el DMG y su SHA-256

#### Scenario: Etiqueta distinta de la versión
- **WHEN** la etiqueta no es `v` seguida de la versión de la app
- **THEN** termina con error antes de construir y no adjunta nada

#### Scenario: Borrador
- **WHEN** la release se guarda como borrador
- **THEN** no se construye nada
