## MODIFIED Requirements

### Requirement: Decidir con el contenido delante
The system SHALL ofrecer en la misma pantalla de cada aprobación un resumen y el contenido completo que se aprueba, y enviar la decisión ligada a él. La decisión y cuántos avisos tiene SHALL estar siempre a la vista, con los avisos junto a ella. SHALL NOT ejecutar ni interpretar como HTML nada que proceda del repositorio o de los agentes; el Markdown SHALL verse con formato.

#### Scenario: Aprobar la propuesta
- **WHEN** la propuesta está lista
- **THEN** se ve primero qué se va a hacer, por qué y lo que se ha supuesto
- **AND** en la misma pantalla se abren sus tareas, sus documentos y los hallazgos de la última revisión, con los bloqueantes primero
- **AND** el usuario puede aprobarla o pedir cambios con un comentario

#### Scenario: Aprobar el resultado
- **WHEN** el resultado está listo
- **THEN** se ven primero, tras la prueba del arreglo si es un bug, los archivos cambiados, cuántas comprobaciones pasan, las que ya fallaban y el resultado de la revisión
- **AND** en la misma pantalla se abren el diff completo, las comprobaciones y los hallazgos
- **AND** los tests existentes modificados se avisan junto a la decisión
- **AND** el usuario puede aprobarlo, pedir un ajuste del código o cambiar lo especificado

#### Scenario: El contenido ha cambiado
- **WHEN** se aprueba un contenido que ya no es el actual
- **THEN** no se aprueba, se explica y se muestra el contenido nuevo

#### Scenario: Cambio que no se puede mostrar
- **WHEN** el resultado incluye un archivo binario
- **THEN** se avisa junto a la decisión de que su contenido no se ha podido mostrar

#### Scenario: Texto con HTML
- **WHEN** la propuesta contiene `<img src=x onerror=…>`
- **THEN** se ve escrito tal cual y no se ejecuta nada

#### Scenario: Contenido largo
- **WHEN** el contenido no cabe en la ventana
- **THEN** la decisión sigue a la vista mientras se recorre, con sus avisos o cuántos son

#### Scenario: Propuesta sin resumen
- **WHEN** la ejecución se guardó sin resumen en lenguaje llano
- **THEN** se muestran en su lugar la propuesta o, en un bug, la causa y las tareas

#### Scenario: Aprobar el alcance
- **WHEN** el alcance está listo
- **THEN** se ven el objetivo, lo que incluye, lo que deja fuera, las alternativas con la recomendada y las dudas con su suposición
- **AND** el usuario puede elegir, responder y aprobar, o pedir otro alcance con un comentario

## ADDED Requirements

### Requirement: Elegir la revisión
The system SHALL permitir elegir entre revisión rápida y completa al pedir un cambio, y explicar en qué se diferencian.

#### Scenario: Petición de un bug
- **WHEN** el usuario elige «Bug»
- **THEN** no se ofrece la revisión completa

### Requirement: Corregir hallazgos marcados
The system SHALL permitir marcar hallazgos de la última revisión al pedir cambios en la propuesta o en el código, y enviarlos junto con el comentario.

#### Scenario: Marcar sin comentar
- **WHEN** el usuario marca un hallazgo menor y envía sin escribir nada
- **THEN** quien corrige recibe su cita, su problema y su sugerencia

#### Scenario: Sin hallazgos
- **WHEN** la última revisión no tiene hallazgos
- **THEN** solo se ofrece el comentario
