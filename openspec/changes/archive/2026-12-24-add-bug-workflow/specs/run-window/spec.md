## ADDED Requirements

### Requirement: Tipo de petición
The system SHALL permitir elegir entre cambio y bug al escribir la petición, con cambio por defecto, y SHALL mostrar el tipo en la lista de ejecuciones.

#### Scenario: Pedir un bug
- **WHEN** el usuario elige bug, describe el fallo y lo envía
- **THEN** la ejecución empieza como bug y así aparece en la lista

#### Scenario: Borrador conservado
- **WHEN** el envío falla o el usuario cambia de proyecto y vuelve
- **THEN** se conservan el texto y el tipo elegidos

### Requirement: Evidencia de un bug
The system SHALL mostrar el diagnóstico al aprobar la propuesta de un bug, y al aprobar el resultado la salida del test que fallaba antes del arreglo junto a su estado final.

#### Scenario: Aprobar el diagnóstico
- **WHEN** la propuesta de un bug está lista
- **THEN** se ven lo esperado, lo que ocurre y la causa antes que el resto

#### Scenario: Sin reproducción
- **WHEN** la propuesta no incluye un test que reproduzca el bug
- **THEN** se avisa junto a la decisión, con el motivo, al aprobar la propuesta y el resultado

#### Scenario: Aprobar el arreglo
- **WHEN** el resultado de un bug reproducido está listo
- **THEN** se ven la salida del fallo anterior y que las mismas comprobaciones pasan ahora

### Requirement: Comprobaciones que ya fallaban
The system SHALL avisar, junto a la aprobación de la propuesta, de las comprobaciones que fallaban antes de empezar y mostrar su salida.

#### Scenario: Comando mal escrito
- **WHEN** una comprobación del proyecto falla en la preparación porque su comando no existe
- **THEN** al aprobar la propuesta se ve su nombre, su salida y que no detectará errores nuevos

### Requirement: Salir de un fallo repetido
The system SHALL ofrecer, cuando la implementación pide ayuda, reintentar, corregir la propuesta con un comentario opcional o descartar.

#### Scenario: Corregir la propuesta
- **WHEN** una tarea falla dos veces y el usuario pulsa «Corregir la propuesta»
- **THEN** la ejecución vuelve a redactarla y después espera su aprobación

#### Scenario: Test cambiado tras la reproducción
- **WHEN** un ajuste del usuario cambió el test que reproducía el bug
- **THEN** al aprobar el resultado se destaca que la salida anterior ya no demuestra el arreglo
