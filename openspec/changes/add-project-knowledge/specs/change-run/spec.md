## ADDED Requirements

### Requirement: Propuesta apoyada en documentos
The system SHALL buscar en los documentos del proyecto antes de redactar y mostrar con la propuesta qué fragmentos la sostienen, y MUST rechazar una cita que no corresponda a un fragmento entregado.

#### Scenario: Propuesta con fuentes
- **WHEN** un documento afecta a la petición
- **THEN** el resumen muestra el documento, la sección y para qué se ha usado, y permite leer el fragmento

#### Scenario: Nada relacionado
- **WHEN** ningún documento afecta a la petición
- **THEN** el resumen dice cuántos se consultaron y que ninguno afecta

#### Scenario: Proyecto sin carpetas
- **WHEN** el proyecto no tiene carpetas de documentos
- **THEN** la ejecución no hace ninguna llamada adicional

#### Scenario: Falla la búsqueda asistida
- **WHEN** el agente que propone consultas falla
- **THEN** se avisa, se busca con el texto de la petición y la ejecución continúa

### Requirement: Contradicciones a la vista
The system SHALL mostrar antes de aprobar las contradicciones que el redactor encuentre entre los documentos, las especificaciones y el código.

#### Scenario: Documento y código no coinciden
- **WHEN** un documento fija un valor distinto del que usa el código
- **THEN** el resumen muestra la diferencia y en qué se ha basado la propuesta
