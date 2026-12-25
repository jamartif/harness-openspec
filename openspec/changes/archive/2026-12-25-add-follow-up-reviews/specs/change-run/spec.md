## ADDED Requirements

### Requirement: Revisión de seguimiento
The system SHALL entregar al revisor de diseño, desde la segunda ronda sobre una propuesta, lo que ha cambiado desde la versión que revisó y los hallazgos de esa revisión, además de la propuesta entera, el código y las especificaciones vigentes. SHALL hacer una revisión entera si no puede saber qué ha cambiado, si ha cambiado la mayor parte de la propuesta o si la propuesta se rehace después de haber escrito código.

#### Scenario: Segunda ronda
- **WHEN** se revisa una propuesta corregida cuya versión anterior ya se revisó
- **THEN** el revisor de diseño recibe la diferencia y los hallazgos anteriores numerados
- **AND** los demás revisores reciben lo mismo que en la primera ronda

#### Scenario: Cita de los archivos de seguimiento
- **WHEN** un bloqueante nuevo cita un texto que solo está en la diferencia o en los hallazgos anteriores
- **THEN** se guarda como menor

#### Scenario: Ejecución anterior a esta función
- **WHEN** la última revisión no guardó qué versión revisó
- **THEN** se hace una revisión entera

### Requirement: Hallazgos conservados entre rondas
The system SHALL conservar como pendientes los hallazgos anteriores que el revisor de seguimiento no dé por resueltos, aunque no los repita.

#### Scenario: Bloqueante sin resolver
- **WHEN** el revisor dice que un bloqueante anterior sigue abierto, o no dice nada de él
- **THEN** sigue contando como bloqueante en la nueva ronda, con la ronda en la que apareció

#### Scenario: Hallazgo resuelto
- **WHEN** el revisor da por resuelto un hallazgo anterior
- **THEN** deja de contar y se guarda como resuelto con el motivo
