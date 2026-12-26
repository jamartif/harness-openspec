# run-window Specification

## Purpose

Que el usuario pida un cambio, siga su progreso, decida con toda la información delante y lo retome cuando quiera, sin usar la terminal.

## Requirements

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

#### Scenario: Aprobar el alcance
- **WHEN** el alcance está listo
- **THEN** se ven el objetivo, lo que incluye, lo que deja fuera, las alternativas con la recomendada y las dudas con su suposición
- **AND** el usuario puede elegir, responder y aprobar, o pedir otro alcance con un comentario

#### Scenario: Responder a lo que se ha supuesto
- **WHEN** la propuesta incluye dudas con lo que se ha supuesto
- **THEN** cada una tiene su cuadro de respuesta, y dejarlo vacío acepta la suposición
- **AND** con alguna respuesta escrita, la acción principal es enviarlas para rehacer la propuesta, no aprobarla
- **AND** las respuestas sin enviar se conservan al salir de la ejecución

#### Scenario: Datos sin comprobar destacados
- **WHEN** la propuesta incluye datos que el agente no ha podido comprobar
- **THEN** se muestran en un apartado propio del resumen y se avisa junto a la decisión de aprobar la propuesta

#### Scenario: Hallazgos repetidos entre revisores
- **WHEN** varios revisores de la misma ronda señalan el mismo hallazgo
- **THEN** se muestra una sola vez indicando qué revisores coinciden y permitiendo abrir las demás redacciones

### Requirement: Pausar y continuar
The system SHALL permitir pausar una ejecución y continuarla después, también tras cerrar la app. SHALL NOT continuar por su cuenta al abrir la app.

#### Scenario: Pausar
- **WHEN** el usuario pausa mientras trabaja un agente
- **THEN** el agente termina y la ejecución queda en pausa, lista para continuar o descartar

#### Scenario: Cerrar la app con trabajo en marcha
- **WHEN** el usuario cierra la app mientras trabaja un agente
- **THEN** los agentes terminan antes de que la app se cierre
- **AND** al abrirla, la ejecución aparece en pausa

#### Scenario: Cierre forzado
- **WHEN** la app muere mientras trabaja un agente y se abre de nuevo
- **THEN** ese agente se termina al abrirla, sin esperar a que el usuario continúe

### Requirement: Ayuda
The system SHALL mostrar el motivo y el detalle cuando una ejecución se detiene, y permitir reintentar, con los mismos u otros modelos, o descartar.

#### Scenario: Modelo no disponible
- **WHEN** la ejecución se detiene porque un modelo no está disponible
- **THEN** el usuario puede elegir otro para esa función y reintentar

#### Scenario: Error que no cambia la fase
- **WHEN** el trabajo se detiene porque no se pudo guardar el estado
- **THEN** la ejecución cuenta entre las que esperan al usuario, con el motivo y la opción de continuar

### Requirement: Descartar con confirmación
The system SHALL pedir confirmación antes de descartar una ejecución y explicar que se borra el trabajo no entregado.

#### Scenario: Cancelar el descarte
- **WHEN** el usuario no confirma
- **THEN** la ejecución no cambia

### Requirement: Entrega visible
The system SHALL mostrar, al entregar, el nombre de la rama, las órdenes para verla y compararla, y el uso de cada agente. Un coste que la CLI no informe SHALL aparecer como desconocido.

#### Scenario: Resultado entregado
- **WHEN** la ejecución termina con la rama entregada
- **THEN** se ve `harness/<id>` y se puede copiar la orden para compararla
- **AND** se indica que la rama activa y los archivos del repositorio no han cambiado

#### Scenario: Subir la rama
- **WHEN** la rama está entregada y el repositorio tiene algún remoto
- **THEN** la app pregunta si se quiere subir y enseña la rama y el remoto antes de hacerlo
- **AND** no subirla no impide nada y se puede hacer más tarde desde la misma pantalla

#### Scenario: Varios remotos
- **WHEN** el repositorio tiene más de un remoto
- **THEN** el usuario elige a cuál, con `origin` elegido al principio si existe

#### Scenario: Sin remotos
- **WHEN** el repositorio no tiene remotos
- **THEN** no se ofrece subirla

#### Scenario: Después de subirla
- **WHEN** la rama se ha subido a GitHub, GitLab o Azure DevOps
- **THEN** se puede abrir en el navegador la rama y la página para crear la *pull request*

### Requirement: Errores comprensibles
The system SHALL explicar en la ventana cualquier fallo de una acción y conservar lo que el usuario haya escrito.

#### Scenario: Fallo al enviar un comentario
- **WHEN** falla el envío de un comentario
- **THEN** se muestra el motivo y el comentario sigue en su campo

#### Scenario: Cerrar con texto sin enviar
- **WHEN** el usuario cierra la app con una petición o un comentario a medias
- **THEN** el texto sigue ahí al volver a abrirla

#### Scenario: Ejecución ilegible
- **WHEN** el registro de una ejecución está dañado
- **THEN** la lista muestra las demás y avisa de la que no se puede leer

### Requirement: Tipo de petición
The system SHALL permitir elegir entre cambio y bug al escribir la petición, con cambio por defecto, y SHALL mostrar el tipo en la lista de ejecuciones.

#### Scenario: Pedir un bug
- **WHEN** el usuario elige bug, describe el fallo y lo envía
- **THEN** la ejecución empieza como bug y así aparece en la lista

#### Scenario: Borrador conservado
- **WHEN** el envío falla o el usuario cambia de proyecto y vuelve
- **THEN** se conservan el texto y el tipo elegidos

### Requirement: Evidencia de un bug
The system SHALL mostrar el diagnóstico al aprobar la propuesta de un bug, y al aprobar el resultado la salida del test que fallaba antes del arreglo junto a su estado final. Si ese test cambió después, SHALL avisar de que la salida guardada ya no demuestra el arreglo, en lugar de mostrarla.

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

### Requirement: Salir de un fallo repetido
The system SHALL ofrecer, cuando la implementación pide ayuda por un fallo, reintentar, corregir la propuesta con un comentario opcional o descartar.

#### Scenario: Corregir la propuesta
- **WHEN** una tarea falla dos veces y el usuario pulsa «Corregir la propuesta»
- **THEN** la ejecución vuelve a redactarla y después espera su aprobación

#### Scenario: Test cambiado tras la reproducción
- **WHEN** un ajuste del usuario cambió el test que reproducía el bug
- **THEN** al aprobar el resultado se destaca que la salida anterior ya no demuestra el arreglo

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

### Requirement: Seguir tras el límite
The system SHALL ofrecer, cuando una ejecución alcanza su límite de tokens, seguir o descartar, con el límite y lo usado a la vista.

#### Scenario: Seguir
- **WHEN** el usuario pulsa «Seguir»
- **THEN** la ejecución continúa donde estaba y puede usar otro tanto antes de volver a parar

#### Scenario: Sin fallo que corregir
- **WHEN** la ejecución se detuvo por el límite
- **THEN** no se ofrece corregir la propuesta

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

### Requirement: Ver qué cambia en las especificaciones
The system SHALL mostrar, al aprobar la propuesta y el resultado, las líneas que se quitan y se añaden en cada requisito que el cambio modifica o retira, calculadas sin intervención de un agente.

#### Scenario: Se quita una regla
- **WHEN** la propuesta modifica un requisito y elimina una de sus líneas
- **THEN** esa línea se ve como quitada, sin tener que abrir nada

#### Scenario: Requisito retirado
- **WHEN** la propuesta retira un requisito
- **THEN** se indica que se quita entero y se ve su texto

#### Scenario: Solo se añaden requisitos
- **WHEN** el cambio no modifica ni retira ningún requisito
- **THEN** no se muestra este apartado

### Requirement: Skills de la petición
The system SHALL mostrar en una petición nueva las skills activas del proyecto, todas elegidas, y permitir quitar alguna solo para esa petición. La ejecución SHALL mostrar cuáles usa y para qué función.

#### Scenario: Quitar una
- **WHEN** el usuario desmarca una skill y empieza la petición
- **THEN** esa ejecución no la usa y sigue activa en el proyecto

#### Scenario: Proyecto sin skills
- **WHEN** el proyecto no tiene skills activas
- **THEN** la petición no muestra nada sobre ellas

#### Scenario: Skill retirada mientras tanto
- **WHEN** una skill elegida se quita del proyecto antes de empezar
- **THEN** no empieza y se dice cuál falta

### Requirement: Agentes de la petición
The system SHALL mostrar en una petición nueva los agentes propios del proyecto, todos elegidos, y permitir dejar fuera alguno solo para esa petición. La ejecución SHALL mostrar cuáles usa, qué tarea hace cada uno y qué ha encontrado cada revisor.

#### Scenario: Dejar uno fuera
- **WHEN** el usuario desmarca un agente y empieza la petición
- **THEN** esa ejecución no lo usa y sigue en el proyecto

#### Scenario: Proyecto sin agentes propios
- **WHEN** el proyecto no tiene agentes propios
- **THEN** ni la petición ni la ejecución muestran nada sobre ellos

#### Scenario: Agente borrado mientras tanto
- **WHEN** un agente elegido se borra del proyecto antes de empezar
- **THEN** no empieza y se dice que ya no está

### Requirement: Importar petición desde Azure DevOps
The system SHALL permitir abrir desde la petición nueva de un proyecto el buscador de Azure DevOps, previsualizar una tarea o un bug y rellenar con ella el texto y el tipo de la petición para que el usuario pueda revisarla y editarla antes de empezar.

#### Scenario: Usar una tarea como petición
- **WHEN** el usuario elige una tarea o un bug de Azure DevOps y pulsa usarla como petición
- **THEN** el cuadro de la petición se rellena con el texto normalizado y el tipo cambia a «Bug» o «Cambio» según corresponda
- **AND** la ejecución no empieza sola hasta que el usuario la envíe

#### Scenario: Borrador ya escrito
- **WHEN** el cuadro de la petición ya tiene otro texto escrito y el usuario intenta importar una tarea encima
- **THEN** se pide confirmación antes de sustituir el texto actual

### Requirement: Importar petición desde Jira
The system SHALL permitir abrir desde la petición nueva el buscador de Jira, con la misma vista previa, sugerencia de tipo y confirmación antes de sustituir un borrador que en Azure DevOps. SHALL mostrar un solo buscador abierto a la vez.

#### Scenario: Usar una tarea de Jira como petición
- **WHEN** el usuario elige una tarea de Jira y pulsa usarla como petición
- **THEN** el cuadro se rellena con el texto normalizado, que empieza por la clave de la tarea, y el tipo cambia según corresponda
- **AND** la ejecución no empieza sola

#### Scenario: Los dos proveedores conectados
- **WHEN** el proyecto tiene conectados Azure DevOps y Jira y el usuario pasa de un buscador al otro
- **THEN** cada uno muestra su propia conexión y sus propios resultados

### Requirement: Hallazgos entre rondas
The system SHALL indicar en cada hallazgo que viene de una ronda anterior desde cuál está pendiente, y SHALL mostrar los resueltos en la última ronda con el motivo.

#### Scenario: Hallazgo pendiente
- **WHEN** un hallazgo de la ronda 1 sigue abierto en la ronda 3
- **THEN** se ve «Pendiente desde la ronda 1», también al elegir qué corregir

#### Scenario: Hallazgos resueltos
- **WHEN** la última ronda da por resueltos dos hallazgos
- **THEN** un desplegable «Resueltos en esta ronda (2)» muestra cada problema y por qué se considera resuelto

### Requirement: Comprobaciones de partida en marcha
The system SHALL indicar que las comprobaciones de partida siguen ejecutándose mientras no haya resultado.

#### Scenario: Abrir las comprobaciones mientras se redacta
- **WHEN** el usuario abre las comprobaciones y todavía no han terminado
- **THEN** ve que se están comprobando mientras se prepara la propuesta

### Requirement: Descartar hallazgos
The system SHALL ofrecer «No es un problema» en cada hallazgo de la última revisión mientras espera la decisión del usuario, y SHALL mostrar los descartados aparte con la opción de deshacerlo.

#### Scenario: Descartar desde la revisión
- **WHEN** el usuario pulsa «No es un problema» en un hallazgo
- **THEN** desaparece de los hallazgos y de los que se pueden corregir
- **AND** aparece en «Descartados (1)» con «Deshacer»

#### Scenario: Varios revisores señalaron lo mismo
- **WHEN** se descarta un hallazgo agrupado
- **THEN** se descartan todas sus redacciones

#### Scenario: Ejecución terminada
- **WHEN** se abre una ejecución entregada con hallazgos descartados
- **THEN** se ven, sin botones para cambiarlos

### Requirement: Propuesta sin revisar a la vista
The system SHALL ofrecer, al pedir cambios en la propuesta, no volver a revisarla, desmarcado cada vez que se abre el formulario. Mientras la propuesta que se decide no se haya revisado, SHALL decirlo donde se aprueba y donde se ven las revisiones, y ofrecer revisarla.

#### Scenario: Pedir un retoque
- **WHEN** el usuario marca que no se vuelva a revisar y envía los cambios
- **THEN** la propuesta nueva se muestra con el aviso de que nadie la ha revisado

#### Scenario: Revisiones de una versión anterior
- **WHEN** la propuesta no se ha revisado y el usuario abre las revisiones
- **THEN** ve las anteriores con el aviso de que son de otra versión

#### Scenario: Revisarla ahora
- **WHEN** el usuario pide revisar la propuesta
- **THEN** empieza la revisión y el aviso desaparece

### Requirement: Gasto a la vista al pedir cambios
The system SHALL mostrar, al pedir cambios en la propuesta o en el resultado, el coste conocido de la petición hasta ese momento y, en la propuesta, el de la última redacción y la última revisión. SHALL decir cuándo falta el coste de alguna llamada.

#### Scenario: Otra ronda de la propuesta
- **WHEN** el usuario va a pedir cambios en la propuesta
- **THEN** ve lo gastado en la petición y lo que costó la última vez redactarla y revisarla

#### Scenario: Llamadas sin coste
- **WHEN** alguna llamada no informó de su coste
- **THEN** el importe se presenta como un mínimo y se dice cuántas faltan

#### Scenario: Ningún coste conocido
- **WHEN** ninguna llamada informó de su coste
- **THEN** no se muestra ningún importe

### Requirement: Fallo que la app puede arreglar
The system SHALL decir, cuando una tarea se detiene porque fallaron sus comprobaciones, que al reintentar se conserva lo hecho. Si alguna de las que fallan es un formateador reconocido sin orden de arreglo, SHALL decir cuál añadir y dónde.

#### Scenario: Falla el formato
- **WHEN** una tarea se detiene por `cargo fmt --all --check` y no tiene orden de arreglo
- **THEN** se indica añadir `cargo fmt --all` en la configuración y reintentar

#### Scenario: Fallo de un test
- **WHEN** una tarea se detiene porque falla un test
- **THEN** se dice que se conserva lo hecho y no se propone ninguna orden

### Requirement: Pull request desde la ventana
The system SHALL enseñar el título, la descripción, el repositorio, la rama y el destino antes de crear una *pull request* en GitHub, y dejar editar el título y la descripción. Después SHALL mostrar su número, su estado, sus comprobaciones y su revisión, con acciones para actualizar y abrir.

#### Scenario: Confirmar
- **WHEN** el usuario pide crear la *pull request*
- **THEN** ve el texto y dónde se publicará, y nada se publica hasta que lo confirma

#### Scenario: Falla al crear
- **WHEN** GitHub la rechaza
- **THEN** se ve el motivo y se conserva el texto escrito

#### Scenario: Sin la CLI de GitHub
- **WHEN** `gh` no está instalada
- **THEN** se dice cómo instalarla e iniciar sesión, y se puede abrir la página en el navegador

#### Scenario: Comprobaciones fallidas
- **WHEN** alguna comprobación de la *pull request* falla
- **THEN** se ve cuáles

#### Scenario: Otros servicios
- **WHEN** la rama se ha subido a GitLab o Azure DevOps
- **THEN** se sigue abriendo la página en el navegador

### Requirement: Corregir comentarios desde la ventana
The system SHALL mostrar los comentarios pendientes de la *pull request* como texto, dejar elegir cuáles corregir y enseñar la petición completa antes de enviarla a los modelos. SHALL NOT elegir ninguno por su cuenta.

#### Scenario: Elegir y empezar
- **WHEN** el usuario elige comentarios y empieza la corrección
- **THEN** se abre la petición nueva, que dice qué *pull request* corrige

#### Scenario: Falla al empezar
- **WHEN** no se puede empezar
- **THEN** se ve el motivo y se conserva lo elegido

#### Scenario: Corrección entregada
- **WHEN** termina una corrección
- **THEN** se ofrece subirla a la *pull request* o como rama aparte, con el destino a la vista

### Requirement: Corregir comprobaciones desde la ventana
The system SHALL mostrar las comprobaciones que fallan junto a los comentarios, con su registro como texto, y dejar elegir ambas cosas para una sola corrección. SHALL pedir que se arregle la causa sin desactivar ni debilitar la comprobación.

#### Scenario: Elegir comprobación y comentario
- **WHEN** el usuario elige una comprobación y un comentario
- **THEN** la petición incluye los dos, y se puede leer entera antes de empezar

#### Scenario: Comprobaciones en marcha
- **WHEN** quedan comprobaciones sin terminar
- **THEN** se avisa de que pueden aparecer más fallos

### Requirement: Comandos propuestos a la vista
En la propuesta de un proyecto nuevo, the system SHALL mostrar todos los comandos que se ejecutarán y avisar de que lo harán en el equipo del usuario con sus permisos al aprobarla.

#### Scenario: Antes de aprobar
- **WHEN** la propuesta espera una decisión
- **THEN** se ven los comandos de preparación y las comprobaciones completos

### Requirement: Repositorio de GitHub para un proyecto nuevo
Si un proyecto nuevo entregado no tiene remotos, the system SHALL ofrecer crear un repositorio privado en GitHub. Solo al confirmarlo, SHALL crearlo y subir la rama principal y la entregada, sin forzar. SHALL NOT fusionar nada.

#### Scenario: Repositorio creado
- **WHEN** el usuario confirma el nombre
- **THEN** el repositorio es privado, contiene las dos ramas y se puede crear la pull request

#### Scenario: Falla la subida
- **WHEN** el repositorio se crea y la subida falla
- **THEN** se explica el motivo y «Subir rama» completa lo que falta

#### Scenario: Nombre ocupado
- **WHEN** ya existe un repositorio con ese nombre
- **THEN** se explica, se conserva el formulario y no se sube nada
