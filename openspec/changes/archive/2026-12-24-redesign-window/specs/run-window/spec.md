## ADDED Requirements

### Requirement: Saber cuándo te toca
The system SHALL distinguir lo que espera al usuario de lo que está trabajando, en pausa o terminado, con texto o forma además del color. SHALL mostrar en el icono del Dock cuántas ejecuciones esperan y llamar la atención cuando una nueva empieza a esperar y la app no está activa.

#### Scenario: Decisión con la app detrás
- **WHEN** una propuesta queda lista mientras el usuario usa otra aplicación
- **THEN** el icono del Dock llama su atención y su número aumenta

#### Scenario: Decisión tomada
- **WHEN** el usuario decide sobre la única ejecución que esperaba
- **THEN** el icono del Dock deja de mostrar un número

#### Scenario: Abrir la app
- **WHEN** se abre la app con ejecuciones que ya esperaban
- **THEN** el icono muestra cuántas son, sin llamar la atención

### Requirement: Identificar cada ejecución
The system SHALL titular cada ejecución con el título de su propuesta o, mientras no exista, con la petición, y mostrar su tipo, su proyecto y cuándo se pidió.

#### Scenario: Propuesta recién redactada
- **WHEN** la propuesta de una ejecución queda redactada
- **THEN** su título sustituye a la petición en la pantalla y en las listas

## MODIFIED Requirements

### Requirement: Progreso
The system SHALL mostrar, mientras trabaja, en qué paso está la ejecución, cuáles quedan, cuáles son decisiones del usuario, el tiempo que lleva y los sucesos registrados, sin que el usuario tenga que actualizar la vista.

#### Scenario: Un agente trabaja
- **WHEN** el implementador está con la segunda tarea de tres
- **THEN** se ve que implementa la tarea 2 de 3 y con qué modelo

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

### Requirement: Evidencia de un bug
The system SHALL mostrar el diagnóstico al aprobar la propuesta de un bug, y al aprobar el resultado la salida del test que fallaba antes del arreglo junto a su estado final.

#### Scenario: Aprobar el diagnóstico
- **WHEN** la propuesta de un bug está lista
- **THEN** se ven lo que ocurre, lo esperado y por qué antes que el resto
- **AND** la causa en el código se abre en el mismo lugar

#### Scenario: Sin reproducción
- **WHEN** la propuesta no incluye un test que reproduzca el bug
- **THEN** se avisa junto a la decisión, con el motivo, al aprobar la propuesta y el resultado

#### Scenario: Aprobar el arreglo
- **WHEN** el resultado de un bug reproducido está listo
- **THEN** se ven la salida del fallo anterior y que las mismas comprobaciones pasan ahora

### Requirement: Comprobaciones que ya fallaban
The system SHALL avisar, junto a la aprobación de la propuesta, de las comprobaciones que fallaban antes de empezar y permitir abrir su salida.

#### Scenario: Comando mal escrito
- **WHEN** una comprobación del proyecto falla en la preparación porque su comando no existe
- **THEN** al aprobar la propuesta se ve su nombre y que no detectará errores nuevos
- **AND** desde ese aviso se abre su salida

### Requirement: Ayuda
The system SHALL mostrar el motivo y el detalle cuando una ejecución se detiene, y permitir reintentar, con los mismos u otros modelos, o descartar.

#### Scenario: Modelo no disponible
- **WHEN** la ejecución se detiene porque un modelo no está disponible
- **THEN** el usuario puede elegir otro para esa función y reintentar

#### Scenario: Error que no cambia la fase
- **WHEN** el trabajo se detiene porque no se pudo guardar el estado
- **THEN** la ejecución cuenta entre las que esperan al usuario, con el motivo y la opción de continuar
