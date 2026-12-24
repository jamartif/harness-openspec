## ADDED Requirements

### Requirement: Resumen para decidir
The system SHALL pedir al redactor, junto a cada propuesta, un resumen en lenguaje llano de por qué y de qué se va a hacer, y guardarlo con el cambio. Su ausencia SHALL NOT detener la ejecución.

#### Scenario: Propuesta con resumen
- **WHEN** el redactor entrega una propuesta con los dos textos
- **THEN** quedan guardados con el cambio y no se añaden a los documentos de OpenSpec

#### Scenario: Resumen en blanco
- **WHEN** el redactor deja en blanco alguno de los dos textos
- **THEN** la ejecución continúa sin resumen

#### Scenario: Ejecución anterior
- **WHEN** se abre una ejecución guardada antes de que existiera el resumen
- **THEN** se lee sin error
