## MODIFIED Requirements

### Requirement: Salir de un fallo repetido
The system SHALL ofrecer, cuando la implementación pide ayuda por un fallo, reintentar, corregir la propuesta con un comentario opcional o descartar.

#### Scenario: Corregir la propuesta
- **WHEN** una tarea falla dos veces y el usuario pulsa «Corregir la propuesta»
- **THEN** la ejecución vuelve a redactarla y después espera su aprobación

#### Scenario: Test cambiado tras la reproducción
- **WHEN** un ajuste del usuario cambió el test que reproducía el bug
- **THEN** al aprobar el resultado se destaca que la salida anterior ya no demuestra el arreglo

## ADDED Requirements

### Requirement: Seguir tras el límite
The system SHALL ofrecer, cuando una ejecución alcanza su límite de tokens, seguir o descartar, con el límite y lo usado a la vista.

#### Scenario: Seguir
- **WHEN** el usuario pulsa «Seguir»
- **THEN** la ejecución continúa donde estaba y puede usar otro tanto antes de volver a parar

#### Scenario: Sin fallo que corregir
- **WHEN** la ejecución se detuvo por el límite
- **THEN** no se ofrece corregir la propuesta
