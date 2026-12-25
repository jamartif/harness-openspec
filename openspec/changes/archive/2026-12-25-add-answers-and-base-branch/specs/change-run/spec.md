## ADDED Requirements

### Requirement: Rama de partida conocida
The system SHALL decir a quien propone el alcance y a quien redacta de qué rama y commit parte la copia, y SHALL pedirles que avisen en sus dudas si la petición habla de partir de otra. SHALL conservar esa rama al reintentar mientras exista.

#### Scenario: La petición nombra otra rama
- **WHEN** la petición pide usar una rama distinta de la elegida
- **THEN** el agente recibe cuál es la rama real y la indicación de avisar de la diferencia

#### Scenario: Reintento tras cambiar la configuración
- **WHEN** una ejecución con otra rama elegida falla al prepararse y se reintenta con la configuración nueva del proyecto
- **THEN** sigue partiendo de la rama elegida
