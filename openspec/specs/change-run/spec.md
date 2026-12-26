# change-run Specification

## Purpose

Llevar una petición desde el texto del usuario hasta una rama verificada en su repositorio, con aprobaciones ligadas al contenido y capacidad de reanudarse tras un cierre.

## Requirements

### Requirement: Copia privada
The system SHALL trabajar en un clon privado creado desde el último commit de la rama elegida, y SHALL NOT modificar archivos, ramas ni configuración del repositorio del usuario antes de la aprobación del resultado.

#### Scenario: Repositorio con cambios sin guardar
- **WHEN** se inicia una ejecución sobre un repositorio con archivos modificados sin commit
- **THEN** la copia contiene solo lo guardado en el último commit
- **AND** se registra un aviso de que esos cambios no se incluyen
- **AND** los archivos del usuario quedan intactos

### Requirement: Estado de partida
The system SHALL ejecutar la preparación del proyecto antes de llamar a ningún agente y las comprobaciones antes de pedir la primera decisión, y guardar cuáles fallaban ya. En un bug, las comprobaciones SHALL terminar antes de redactar; en un cambio SHALL ejecutarse mientras se prepara el alcance o la propuesta.

#### Scenario: Una comprobación ya fallaba
- **WHEN** una comprobación falla antes de empezar y sigue fallando después de una tarea
- **THEN** no bloquea la tarea
- **AND** el resultado indica que ya fallaba

#### Scenario: La preparación falla
- **WHEN** un comando de preparación termina con error
- **THEN** la ejecución se detiene y pide ayuda con la salida del comando
- **AND** no se ha llamado a ningún agente

#### Scenario: Redactar mientras se comprueba
- **WHEN** se pide un cambio en un proyecto con comprobaciones
- **THEN** el redactor empieza sin esperar a que terminen y lee una copia que ellas no tocan
- **AND** no se revisa la propuesta hasta tener el resultado

#### Scenario: Pausa durante las comprobaciones
- **WHEN** el usuario pausa mientras se redacta y se comprueba a la vez
- **THEN** se terminan los procesos de ambos
- **AND** al continuar se repiten la redacción y las comprobaciones

### Requirement: Propuesta validada
The system SHALL redactar un cambio de OpenSpec con propuesta, requisitos, tareas y, si hace falta, diseño, y SHALL validarlo en modo estricto antes de pedir aprobación. SHALL rechazar antes de revisar un cambio que declare modificado o retirado un requisito cuyo nombre no exista en la especificación vigente de esa capacidad.

#### Scenario: Borrador que no valida
- **WHEN** OpenSpec rechaza el borrador
- **THEN** se pide una corrección con los errores
- **AND** si vuelve a fallar, la ejecución se detiene y pide ayuda

#### Scenario: Cambio sin efecto observable
- **WHEN** el borrador declara que no cambia ningún requisito
- **THEN** se acepta sin archivos de requisitos y queda marcado como tal en el cambio

#### Scenario: Requisito modificado o retirado que no existe
- **WHEN** el borrador pone en modificados o retirados un requisito que no está en la especificación vigente de esa capacidad, o la capacidad es nueva
- **THEN** se pide una corrección al redactor indicando los requisitos vigentes antes de pasar a los revisores

### Requirement: Revisión de la propuesta
The system SHALL someter la propuesta a revisores independientes: en la revisión rápida, uno de comprensión y otro de diseño y preparación; en la completa, cuatro, de comprensión, simplicidad, diseño y preparación. Un hallazgo SHALL contar como bloqueante solo si cita un texto que existe en lo revisado.

#### Scenario: Hallazgo bloqueante
- **WHEN** un revisor cita un fragmento real y lo marca como bloqueante
- **THEN** la propuesta se corrige una vez y se revisa de nuevo una vez
- **AND** los bloqueantes que queden se muestran al pedir la aprobación

#### Scenario: Cita inexistente
- **WHEN** un hallazgo bloqueante cita un texto que no aparece en lo revisado
- **THEN** se guarda como menor

#### Scenario: Revisión completa
- **WHEN** se revisa la propuesta de una petición con revisión completa
- **THEN** la leen cuatro revisores que no conocen la conversación ni a los demás
- **AND** los de simplicidad y diseño contrastan la propuesta con el alcance aprobado

### Requirement: Aprobación ligada al contenido
The system SHALL esperar la aprobación de la propuesta antes de implementar y la del resultado antes de entregar. Una aprobación SHALL valer solo para el contenido exacto que se mostró.

#### Scenario: Aprobación de un contenido anterior
- **WHEN** llega una aprobación cuya huella no coincide con el contenido actual
- **THEN** se rechaza y la ejecución sigue esperando

#### Scenario: Petición de cambios en la propuesta
- **WHEN** el usuario pide cambios con un comentario
- **THEN** la propuesta se redacta de nuevo con ese comentario y vuelve a revisarse, salvo que el usuario haya pedido que no

#### Scenario: Corrección del código
- **WHEN** el usuario pide corregir el código al ver el resultado
- **THEN** se añade una tarea con ese comentario, se implementa y se verifica

#### Scenario: Cambio de lo especificado
- **WHEN** el usuario pide cambiar lo especificado al ver el resultado
- **THEN** la propuesta se redacta de nuevo conservando el código hecho
- **AND** debe aprobarse otra vez antes de implementar

### Requirement: Implementación verificada
The system SHALL implementar las tareas de una en una, ejecutar las comprobaciones después de cada una y guardar un commit solo si ninguna que pasaba al principio falla, salvo las indicadas en la tarea que reproduce un bug.

#### Scenario: La tarea rompe un test
- **WHEN** una comprobación que pasaba falla tras implementar
- **THEN** el agente recibe la salida del fallo y lo intenta una segunda vez
- **AND** si falla de nuevo y no hay modelo de refuerzo, la ejecución se detiene y pide ayuda sin crear el commit

#### Scenario: Refuerzo tras dos fallos
- **WHEN** una tarea falla dos veces y el proyecto tiene modelo de refuerzo
- **THEN** ese modelo la intenta una vez más con la salida del fallo
- **AND** si también falla, la ejecución se detiene y pide ayuda sin crear el commit

#### Scenario: El agente no cambia nada
- **WHEN** un agente termina una tarea sin modificar archivos
- **THEN** cuenta como intento fallido

#### Scenario: Tests existentes modificados
- **WHEN** el resultado cambia o quita líneas de un archivo de test que ya existía, o lo elimina o renombra
- **THEN** el resultado lo enumera de forma destacada

#### Scenario: Tests añadidos a un archivo existente
- **WHEN** el resultado solo añade líneas a un archivo de test que ya existía
- **THEN** el resultado lo enumera aparte, sin destacarlo como modificación

### Requirement: Revisión del diff
The system SHALL someter el diff completo a un revisor sin acceso a la conversación anterior. Los bloqueantes con cita válida SHALL provocar una sola ronda de corrección.

#### Scenario: Bloqueante corregido
- **WHEN** el revisor encuentra un bloqueante con cita válida
- **THEN** se crea una tarea de corrección, se verifica y se revisa el diff una vez más

### Requirement: Entrega local
The system SHALL entregar, tras la aprobación, una rama nueva en el repositorio del usuario con el cambio archivado en OpenSpec. SHALL NOT hacer push sin que el usuario lo pida para esa rama, ni hacer merge, ni cambiar la rama activa.

#### Scenario: Resultado aprobado
- **WHEN** el usuario aprueba el resultado
- **THEN** aparece la rama `harness/<id>` en su repositorio
- **AND** su rama activa y sus archivos no cambian

#### Scenario: La rama ya existe
- **WHEN** ya existe una rama con ese nombre y otro contenido
- **THEN** no se sobrescribe y la ejecución pide ayuda
- **AND** la entrega puede reintentarse cuando la rama quede libre

### Requirement: Reanudación
The system SHALL guardar el estado antes de pasar de fase y permitir continuar tras un cierre, repitiendo solo la fase interrumpida desde el último commit.

#### Scenario: Cierre a mitad de una tarea
- **WHEN** el motor se cierra mientras un agente edita la segunda tarea
- **THEN** al reanudar se descartan las ediciones a medias
- **AND** la primera tarea conserva su commit y no se repite

#### Scenario: Agente vivo tras un cierre forzado
- **WHEN** el motor muere y su agente sigue trabajando
- **THEN** al reanudar se termina ese agente antes de tocar la copia

#### Scenario: Dos procesos sobre la misma ejecución
- **WHEN** un segundo proceso intenta avanzar o descartar una ejecución en curso
- **THEN** se rechaza sin modificar nada

#### Scenario: Cancelación
- **WHEN** el usuario cancela mientras trabaja un agente
- **THEN** se terminan sus procesos y la ejecución queda lista para reanudar o descartar

### Requirement: Modelos elegidos
The system SHALL usar para cada función la CLI, el modelo y el esfuerzo configurados. Sin un esfuerzo elegido, SHALL NOT pedir ninguno a la CLI. SHALL NOT sustituirlos por otros si fallan, salvo el modelo de refuerzo que el usuario haya configurado y solo tras dos fallos de verificación de una tarea.

#### Scenario: Modelo no disponible
- **WHEN** la CLI informa de que el modelo no está disponible
- **THEN** la ejecución se detiene y pide ayuda con ese motivo
- **AND** permite continuar con otro modelo elegido por el usuario
- **AND** no recurre al modelo de refuerzo

#### Scenario: Esfuerzo no admitido
- **WHEN** la CLI rechaza el esfuerzo elegido
- **THEN** la ejecución se detiene y pide ayuda con el mensaje de la CLI
- **AND** no se repite la llamada con otro esfuerzo por su cuenta

#### Scenario: Ejecución anterior
- **WHEN** se continúa una ejecución guardada sin esfuerzo
- **THEN** se llama a la CLI igual que antes

### Requirement: Registro de uso
The system SHALL guardar, para cada llamada a un agente, la función, la CLI, el modelo, el esfuerzo pedido, la duración y los tokens o el coste que informe la CLI, aunque la llamada falle o su respuesta no sea válida.

#### Scenario: Coste no informado
- **WHEN** la CLI no informa de un coste
- **THEN** el coste queda como desconocido, no como cero

#### Scenario: Llamada fallida
- **WHEN** una llamada termina en error, se cancela o devuelve una respuesta que no se puede usar
- **THEN** se guarda como no terminada y conserva los tokens y el coste que la CLI haya informado, o desconocidos si no informó

### Requirement: Limpieza tras la entrega
The system SHALL borrar la copia de trabajo y las carpetas de revisión de una ejecución entregada, y conservar su registro. Un fallo al borrarlas SHALL NOT convertir la entrega en fallida.

#### Scenario: Entrega terminada
- **WHEN** la rama se ha entregado
- **THEN** la copia de trabajo deja de ocupar disco
- **AND** la petición, las revisiones, el resumen del resultado y el uso siguen disponibles

### Requirement: Diagnóstico de un bug
The system SHALL redactar, para una petición de tipo bug, un diagnóstico con el comportamiento esperado, el observado y la causa, y SHALL incluirlo en la propuesta que se revisa y se aprueba.

#### Scenario: Borrador sin diagnóstico
- **WHEN** el borrador de un bug no trae alguna de las tres partes
- **THEN** se pide una corrección, y si vuelve a faltar la ejecución pide ayuda

#### Scenario: Ejecución guardada antes de existir los tipos
- **WHEN** se abre una ejecución guardada sin tipo
- **THEN** se trata como un cambio

### Requirement: Reproducción antes del arreglo
The system SHALL añadir primero un test que reproduzca el bug y SHALL NOT empezar el arreglo hasta que fallen las comprobaciones indicadas, no falle ninguna otra que pasara y un revisor independiente no ponga ningún bloqueante. SHALL guardar la salida de ese fallo.

#### Scenario: El test reproduce el bug
- **WHEN** con el test nuevo fallan solo las comprobaciones indicadas y el revisor lo acepta
- **THEN** el test se guarda en su propio commit con la salida del fallo
- **AND** empieza el arreglo

#### Scenario: El test pasa con el código sin arreglar
- **WHEN** alguna comprobación indicada pasa con el test nuevo
- **THEN** cuenta como intento fallido y no se guarda

#### Scenario: Falla por otro motivo
- **WHEN** el revisor marca como bloqueante que el test falla por un motivo distinto del síntoma, aunque su cita no sea exacta
- **THEN** cuenta como intento fallido con ese motivo

#### Scenario: Falla otra comprobación
- **WHEN** el test nuevo rompe una comprobación distinta de las indicadas
- **THEN** cuenta como intento fallido con su salida

#### Scenario: No se consigue reproducir
- **WHEN** fallan todos los intentos de reproducirlo, incluido el de refuerzo si lo hay
- **THEN** la ejecución pide ayuda y el usuario puede corregir la propuesta

#### Scenario: Bug sin test posible
- **WHEN** la propuesta explica por qué ninguna comprobación puede detectarlo y el usuario la aprueba
- **THEN** se implementa el arreglo sin reproducción
- **AND** el motivo queda en la propuesta

### Requirement: Test de reproducción protegido
The system SHALL rechazar un arreglo que cambie los archivos de test de la reproducción, salvo que el usuario haya pedido cambios en el resultado o aprobado una propuesta corregida después de la reproducción.

#### Scenario: El arreglo cambia el test
- **WHEN** el agente que arregla el bug edita o borra un archivo de test de la reproducción
- **THEN** cuenta como intento fallido, el archivo se restaura y se le indica cuál no puede tocar

#### Scenario: El arreglo funciona
- **WHEN** el arreglo hace pasar la comprobación que fallaba sin romper otras
- **THEN** se guarda en un commit distinto del test

#### Scenario: El usuario pide cambiar el test
- **WHEN** el usuario pide un ajuste que cambia el test de la reproducción
- **THEN** se permite y el resultado avisa de que la salida guardada ya no demuestra el arreglo

### Requirement: Corregir la propuesta tras un fallo
The system SHALL permitir, cuando la implementación se detiene por un fallo, volver a redactar la propuesta con el fallo y un comentario opcional del usuario. SHALL conservar las tareas ya guardadas y pedir de nuevo la aprobación.

#### Scenario: Diagnóstico equivocado
- **WHEN** no se consigue reproducir el bug y el usuario pide corregir la propuesta con un comentario
- **THEN** el redactor recibe el comentario y la salida del último fallo
- **AND** nada se implementa hasta que se apruebe la propuesta nueva

#### Scenario: Ayuda en otra fase
- **WHEN** la ejecución pide ayuda antes de tener una propuesta aprobada
- **THEN** no se ofrece corregir la propuesta

#### Scenario: Parada por el límite
- **WHEN** la ejecución se detuvo por su límite de tokens
- **THEN** no se ofrece corregir la propuesta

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

### Requirement: Modelo que respondió
The system SHALL registrar qué modelo respondió cuando lo elige la CLI, y mostrarlo junto al uso en el resumen de la entrega.

#### Scenario: Copilot elige el modelo
- **WHEN** una función usa Copilot con el modelo `auto`
- **THEN** en ese resumen se ve `auto` y el modelo que respondió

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
The system SHALL mostrar antes de aprobar, si el proyecto tiene documentos, las contradicciones que el redactor encuentre entre los documentos, las especificaciones y el código.

#### Scenario: Documento y código no coinciden
- **WHEN** un documento fija un valor distinto del que usa el código
- **THEN** el resumen muestra la diferencia y en qué se ha basado la propuesta

### Requirement: Límite de tokens por ejecución
The system SHALL detener una ejecución con límite antes de empezar una fase o una tarea si los tokens informados desde el inicio, o desde la última vez que el usuario decidió seguir, alcanzan ese límite. SHALL NOT interrumpir una tarea a medias.

#### Scenario: Límite alcanzado
- **WHEN** una tarea termina y la ejecución ha alcanzado su límite
- **THEN** la ejecución se detiene antes de la siguiente, conserva lo hecho y pide ayuda

#### Scenario: Tokens sin informar
- **WHEN** alguna llamada no informó de sus tokens
- **THEN** el motivo de la parada dice cuántas no se han contado

### Requirement: Registro de intentos
The system SHALL guardar, para cada intento verificado de una tarea, el modelo que lo hizo, si fue el de refuerzo y si pasó la verificación.

#### Scenario: Tarea resuelta por el refuerzo
- **WHEN** el modelo de refuerzo resuelve una tarea
- **THEN** quedan registrados los dos intentos fallidos y el que la resolvió, con sus modelos

### Requirement: Alcance antes de redactar
The system SHALL presentar, en una petición con revisión completa, un alcance con el objetivo, lo que incluye, lo que deja fuera, las alternativas y las dudas, y SHALL NOT redactar la propuesta hasta que el usuario lo apruebe. Cada duda SHALL llevar la suposición que se hará si no se responde.

#### Scenario: Alcance aprobado
- **WHEN** el usuario elige una alternativa, responde a las dudas y aprueba
- **THEN** la propuesta se redacta con esa alternativa y esas respuestas

#### Scenario: Duda sin responder
- **WHEN** el usuario aprueba sin responder a una duda
- **THEN** la propuesta sigue la suposición indicada

#### Scenario: Otro alcance
- **WHEN** el usuario pide otro alcance con un comentario
- **THEN** se presenta uno nuevo que lo tiene en cuenta y vuelve a pedirse la aprobación

#### Scenario: Aprobación de un alcance anterior
- **WHEN** llega la aprobación de un alcance que ya no es el actual
- **THEN** se rechaza y la ejecución sigue esperando

#### Scenario: Cambios en la propuesta
- **WHEN** el usuario pide cambios en la propuesta ya redactada
- **THEN** se redacta de nuevo con el mismo alcance aprobado y su comentario

### Requirement: Tamaño de la revisión
The system SHALL usar la revisión que el usuario elija al pedir un cambio, y la rápida si no elige. Un bug SHALL usar siempre la rápida.

#### Scenario: Revisión rápida
- **WHEN** el usuario no cambia la revisión
- **THEN** la propuesta se redacta sin pedir antes el alcance

### Requirement: Cambio solo de especificaciones
The system SHALL admitir un cambio que solo corrige especificaciones, sin tareas de código. Tras aprobar la propuesta SHALL pasar a la aprobación del resultado sin llamar a quien implementa.

#### Scenario: Corregir una especificación
- **WHEN** la petición pide que la especificación describa lo que el código ya hace y el usuario aprueba la propuesta
- **THEN** el resultado solo cambia archivos de OpenSpec
- **AND** al aprobarlo se entrega una rama como en cualquier otro cambio

#### Scenario: Propuesta sin tareas ni especificaciones
- **WHEN** la propuesta no tiene tareas y no cambia ninguna especificación
- **THEN** no es válida y se pide una corrección

### Requirement: Reglas vigentes a salvo
The system SHALL entregar la especificación vigente de cada capacidad que toca el cambio a los revisores que contrastan la propuesta con el código, y SHALL pedirles que señalen como bloqueante cualquier regla que desaparezca sin que la propuesta lo diga.

#### Scenario: El redactor resume un requisito
- **WHEN** la propuesta modifica un requisito y omite una regla vigente sin decirlo
- **THEN** el revisor de diseño dispone del texto vigente para comprobarlo

#### Scenario: Capacidad nueva
- **WHEN** el cambio crea una capacidad que no existía
- **THEN** se revisa como hasta ahora

### Requirement: Rama de partida conocida
The system SHALL decir a quien propone el alcance y a quien redacta de qué rama y commit parte la copia, y SHALL pedirles que avisen en sus dudas si la petición habla de partir de otra. SHALL conservar esa rama al reintentar mientras exista.

#### Scenario: La petición nombra otra rama
- **WHEN** la petición pide usar una rama distinta de la elegida
- **THEN** el agente recibe cuál es la rama real y la indicación de avisar de la diferencia

#### Scenario: Reintento tras cambiar la configuración
- **WHEN** una ejecución con otra rama elegida falla al prepararse y se reintenta con la configuración nueva del proyecto
- **THEN** sigue partiendo de la rama elegida

### Requirement: Subir la rama
The system SHALL subir, solo cuando el usuario lo pida, la rama entregada al remoto que elija, con la configuración de git del usuario. SHALL NOT forzar, subir otras ramas ni etiquetas, ni dar a un agente acceso a esta acción.

#### Scenario: Rama subida
- **WHEN** el usuario pide subir la rama a un remoto
- **THEN** el remoto tiene la rama `harness/<id>` y ninguna otra referencia cambia
- **AND** la ejecución recuerda a qué remoto se subió

#### Scenario: El remoto la rechaza
- **WHEN** falla la sesión, la red, un *hook* o el remoto ya tiene esa rama con otro contenido
- **THEN** la rama local no cambia, se explica el motivo y se puede reintentar

#### Scenario: Credenciales en la dirección del remoto
- **WHEN** la dirección del remoto incluye un usuario o un token
- **THEN** no aparecen en la pantalla, en los errores ni en lo que se guarda

#### Scenario: Cierre a mitad
- **WHEN** la app se cierra mientras sube
- **THEN** se termina el proceso y al volver se puede pedir de nuevo

### Requirement: Datos sin comprobar en la propuesta
The system SHALL pedir al redactor que enumere aparte los datos externos al repositorio y a los documentos entregados que la propuesta da por buenos sin haberlos podido comprobar, y guardarlos con el cambio.

#### Scenario: Dato externo supuesto
- **WHEN** la propuesta fija nombres, opciones o contratos externos que no figuran en el repositorio ni en los documentos
- **THEN** quedan guardados como datos sin comprobar del cambio

#### Scenario: Todo comprobado o ejecución anterior
- **WHEN** todo lo que afirma la propuesta está en el repositorio o se lee una ejecución guardada sin ese campo
- **THEN** la lista de datos sin comprobar queda vacía

### Requirement: Hallazgos repetidos agrupados
The system SHALL agrupar los hallazgos de distintos revisores de una misma ronda que señalen el mismo problema antes de enviarlos a corregir o mostrarlos.

#### Scenario: Varios revisores coinciden en un bloqueante
- **WHEN** dos o más revisores marcan el mismo problema y al menos uno es bloqueante
- **THEN** cuenta como bloqueante y quien corrige recibe el hallazgo agrupado sin duplicar el mismo punto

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

### Requirement: Límite de los requisitos en el encargo
The system SHALL indicar al redactor el tamaño máximo que OpenSpec admite para el texto de un requisito.

#### Scenario: Requisito con muchos casos
- **WHEN** se pide redactar una propuesta
- **THEN** el encargo dice el límite de 500 caracteres y que los casos van en escenarios

### Requirement: Hallazgos descartados
The system SHALL permitir descartar hallazgos de la última revisión mientras se espera la decisión del usuario, y recuperarlos. Un hallazgo descartado SHALL NOT contar como bloqueante ni enviarse a corregir. The system SHALL informar de lo descartado a los revisores de las rondas siguientes.

#### Scenario: Descartar un bloqueante
- **WHEN** el usuario descarta el único bloqueante de la propuesta
- **THEN** la propuesta deja de tener bloqueantes y se conserva el hallazgo como descartado
- **AND** no cambia lo que se aprueba

#### Scenario: Se repite en otra ronda
- **WHEN** un revisor repite en la ronda siguiente un hallazgo descartado
- **THEN** aparece ya descartado

#### Scenario: Un aviso menor vuelve como bloqueante
- **WHEN** un hallazgo menor descartado vuelve en otra ronda como bloqueante
- **THEN** cuenta como bloqueante y no aparece descartado

#### Scenario: Deshacer
- **WHEN** el usuario recupera un hallazgo descartado
- **THEN** vuelve a contar como antes
- **AND** no se descarta solo en la ronda siguiente

#### Scenario: Fuera de una decisión
- **WHEN** se intenta descartar un hallazgo mientras trabaja un agente
- **THEN** se rechaza sin modificar nada

### Requirement: Propuesta rehecha sin revisar
The system SHALL permitir, al pedir cambios en la propuesta, que la versión nueva llegue a la decisión sin pasar por los revisores, y pedir después su revisión sin cambiar nada más. SHALL revisar la propuesta si no se pide lo contrario. La revisión del código SHALL hacerse siempre.

#### Scenario: Saltar la revisión
- **WHEN** el usuario pide cambios en la propuesta y que no se vuelva a revisar
- **THEN** la propuesta se redacta y se valida, y queda esperando la decisión sin llamar a ningún revisor
- **AND** consta que esa versión no se ha revisado

#### Scenario: Interrupción mientras se redacta
- **WHEN** la redacción se pausa o falla y después continúa
- **THEN** se conserva la decisión de no revisar

#### Scenario: Pedir la revisión después
- **WHEN** el usuario pide revisar una propuesta que no se ha revisado
- **THEN** pasa por los revisores como en cualquier ronda
- **AND** el revisor de diseño recibe todo lo que ha cambiado desde lo último que se revisó

#### Scenario: Cambios desde el resultado
- **WHEN** se piden cambios al ver el resultado
- **THEN** no se puede saltar la revisión

### Requirement: Arreglo automático antes de comprobar
The system SHALL ejecutar, después de cada intento de una tarea y antes de sus comprobaciones, la orden de arreglo de cada comprobación que la tenga y que no fallara en el estado de partida. SHALL aplicar a lo que cambien las mismas protecciones que a lo que edita el agente.

#### Scenario: Solo falla el formato
- **WHEN** el agente deja código correcto con otro formato y la comprobación de formato tiene orden de arreglo
- **THEN** la tarea se completa sin gastar otro intento

#### Scenario: Ya fallaba al empezar
- **WHEN** la comprobación ya fallaba en el estado de partida
- **THEN** su orden de arreglo no se ejecuta

#### Scenario: Falla la orden de arreglo
- **WHEN** la orden termina con error o agota el tiempo
- **THEN** se avisa en el registro y las comprobaciones se ejecutan igualmente

### Requirement: Reintento que conserva el trabajo
The system SHALL conservar lo editado al reintentar una tarea detenida porque fallaron sus comprobaciones. SHALL arreglar y comprobar primero lo que hay y llamar al agente solo si sigue fallando. SHALL usar las órdenes de arreglo que el proyecto tenga en ese momento para las mismas comprobaciones.

#### Scenario: Orden de arreglo añadida después
- **WHEN** una tarea se detuvo por el formato, el usuario añade la orden de arreglo al proyecto y reintenta
- **THEN** la tarea se completa sin llamar a ningún agente

#### Scenario: Sigue fallando
- **WHEN** lo que había no pasa las comprobaciones al reintentar
- **THEN** el agente continúa sobre esas ediciones con la salida del fallo

#### Scenario: Error del agente
- **WHEN** la tarea se detuvo por un error del agente y no por sus comprobaciones
- **THEN** al reintentar se descartan las ediciones y se empieza de nuevo

### Requirement: Crear la pull request en GitHub
The system SHALL crear, solo cuando el usuario lo pida, la *pull request* de la rama entregada y subida a GitHub, con la CLI `gh` y su sesión. SHALL NOT pedir ni guardar credenciales, fusionar, crear una segunda si ya hay una abierta para esa rama, ni dar a un agente acceso a esta acción.

#### Scenario: Creada
- **WHEN** el usuario confirma el título y la descripción
- **THEN** existe una *pull request* de `harness/<id>` a la rama de partida
- **AND** la ejecución recuerda su número, su dirección y su estado

#### Scenario: Ya había una abierta
- **WHEN** la rama ya tiene una *pull request* abierta
- **THEN** se enlaza esa y no se crea otra

#### Scenario: Sin sesión o sin permiso
- **WHEN** falta la CLI, la sesión, el permiso o la red
- **THEN** se explica qué falta, no cambia nada y se puede reintentar

#### Scenario: Creada pero sin estado
- **WHEN** GitHub crea la *pull request* y falla la consulta posterior
- **THEN** se guarda como creada, sin comprobaciones

### Requirement: Texto propuesto para la pull request
The system SHALL proponer el título y la descripción a partir del cambio aprobado: por qué, qué cambia, las tareas, las comprobaciones y los tests existentes modificados. SHALL NOT incluir la petición original, los modelos, los costes, los hallazgos de los revisores ni rutas del equipo.

#### Scenario: Cambio con resumen
- **WHEN** se prepara la *pull request* de un cambio entregado
- **THEN** la descripción lleva el resumen, las tareas y el resultado de cada comprobación

#### Scenario: Comprobación que ya fallaba
- **WHEN** una comprobación falla igual que antes del cambio
- **THEN** la descripción lo dice así

### Requirement: Estado de la pull request
The system SHALL consultar si la *pull request* está abierta, fusionada o cerrada, sus comprobaciones y su revisión, y conservar lo último que supo.

#### Scenario: Comprobación fallida
- **WHEN** una comprobación de GitHub falla
- **THEN** se guarda su nombre entre las fallidas

#### Scenario: Consulta fallida
- **WHEN** no se puede consultar
- **THEN** se conserva el estado anterior

### Requirement: Comentarios pendientes de la pull request
The system SHALL leer, solo cuando el usuario lo pida, los comentarios pendientes de la *pull request* de una rama entregada: hilos sin resolver, textos de revisiones y comentarios generales. SHALL avisar si falta alguno o está cortado. SHALL NOT responder, resolver ni guardar los comentarios.

#### Scenario: Hilo resuelto
- **WHEN** un hilo está resuelto u oculto
- **THEN** no aparece

#### Scenario: Consulta fallida
- **WHEN** falta la sesión, el permiso o la red
- **THEN** se explica qué falta y no cambia nada

### Requirement: Corrección de una pull request
The system SHALL empezar, con la petición que confirme el usuario, una ejecución nueva que parte de la rama entregada y recuerda la *pull request* que corrige. Pasa por las mismas aprobaciones y comprobaciones que cualquier otra. SHALL NOT empezarla si la *pull request* no está abierta o su rama tiene otros commits que la local.

#### Scenario: Empezada
- **WHEN** el usuario confirma los comentarios elegidos
- **THEN** existe una ejecución nueva que parte de `harness/<id>`
- **AND** la ejecución entregada no cambia

#### Scenario: Otros commits en la rama
- **WHEN** la rama de la *pull request* no coincide con la local
- **THEN** no empieza y se explica por qué

### Requirement: Subir la corrección a la pull request
The system SHALL subir la corrección entregada a la rama de su *pull request* solo cuando el usuario lo pida, sin forzar y si sigue abierta. SHALL permitir subirla como una rama aparte.

#### Scenario: Subida
- **WHEN** el usuario pide subirla a la *pull request*
- **THEN** la rama de la *pull request* avanza hasta la corrección

#### Scenario: Ya no está abierta
- **WHEN** la *pull request* se ha cerrado o fusionado
- **THEN** no se sube a su rama y se puede subir como rama aparte

#### Scenario: Corrección de una corrección
- **WHEN** se corrigen comentarios desde una corrección ya subida
- **THEN** el resultado va a la misma *pull request*

### Requirement: Comprobaciones que fallan en la pull request
The system SHALL leer, junto a los comentarios pendientes, las comprobaciones que fallan en el último commit de la *pull request*, con el final del registro del paso que falló cuando es de GitHub Actions. SHALL NOT guardar los registros, volver a lanzar comprobaciones ni cambiar nada en GitHub.

#### Scenario: Registro legible
- **WHEN** falla un trabajo de GitHub Actions
- **THEN** se obtiene la orden que falló y el final de su salida, sin fechas ni secuencias de terminal

#### Scenario: Registro no disponible
- **WHEN** no se puede leer el registro de una comprobación
- **THEN** la comprobación aparece igualmente y se dice que falta su registro

#### Scenario: Ejecución repetida
- **WHEN** una comprobación falló y después pasó al repetirla en el mismo commit
- **THEN** no aparece como fallida

### Requirement: Petición de proyecto nuevo
En una petición de proyecto nuevo, the system SHALL pedir al redactor la tecnología, la estructura, una primera versión pequeña y los comandos de preparación y comprobación. SHALL indicarle qué herramientas hay instaladas. SHALL NOT ejecutar ningún comando propuesto antes de que el usuario apruebe la propuesta.

#### Scenario: Propuesta con comandos
- **WHEN** el redactor termina
- **THEN** la propuesta incluye los comandos y los revisores los reciben

#### Scenario: Sin comprobaciones
- **WHEN** el borrador no propone ninguna comprobación
- **THEN** se rechaza y se pide otro

### Requirement: Preparación en cada tarea de un proyecto nuevo
Tras cada tarea de un proyecto nuevo, the system SHALL ejecutar los comandos de preparación aprobados antes de las comprobaciones y SHALL conservar en la tarea los archivos que generen y no estén ignorados.

#### Scenario: Archivo de versiones
- **WHEN** la preparación crea el archivo de versiones bloqueadas
- **THEN** forma parte del commit de la tarea

#### Scenario: Falla la preparación
- **WHEN** un comando de preparación falla
- **THEN** el intento falla y el agente recibe su salida para corregirlo
