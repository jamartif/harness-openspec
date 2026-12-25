## MODIFIED Requirements

### Requirement: Nueva petición
The system SHALL iniciar una ejecución con el texto del usuario y la configuración actual del proyecto. SHALL permitir elegir en la petición la rama de partida entre las locales del repositorio, con la del proyecto por defecto, y SHALL mostrarla en la ejecución. SHALL admitir una sola ejecución trabajando por proyecto a la vez.

#### Scenario: Petición enviada
- **WHEN** el usuario escribe una petición y la envía
- **THEN** se abre su ejecución y empieza a trabajar

#### Scenario: Petición vacía
- **WHEN** el texto está vacío o solo tiene espacios
- **THEN** no se puede enviar

#### Scenario: Ya hay una trabajando
- **WHEN** otra ejecución del mismo proyecto está trabajando
- **THEN** no se inicia la nueva, se explica el motivo y el texto escrito se conserva

#### Scenario: Otra rama de partida
- **WHEN** el usuario elige en la petición una rama distinta de la del proyecto
- **THEN** la ejecución parte de ella y la configuración del proyecto no cambia

#### Scenario: La petición nombra otra rama
- **WHEN** el texto nombra una rama local distinta de la elegida y no nombra la elegida
- **THEN** se avisa antes de empezar de cuál va a partir y se puede cambiar a la nombrada

#### Scenario: La rama elegida ya no existe
- **WHEN** se envía la petición con una rama que se ha borrado
- **THEN** no se inicia, se explica y el texto escrito se conserva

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

#### Scenario: Responder a lo que se ha supuesto
- **WHEN** la propuesta incluye dudas con lo que se ha supuesto
- **THEN** cada una tiene su cuadro de respuesta, y dejarlo vacío acepta la suposición
- **AND** con alguna respuesta escrita, la acción principal es enviarlas para rehacer la propuesta, no aprobarla
- **AND** las respuestas sin enviar se conservan al salir de la ejecución
