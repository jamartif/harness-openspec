# run-window Specification

## Purpose

Que el usuario pida un cambio, siga su progreso, decida con toda la información delante y lo retome cuando quiera, sin usar la terminal.

## Requirements

### Requirement: Nueva petición
The system SHALL iniciar una ejecución con el texto del usuario y la configuración actual del proyecto. SHALL admitir una sola ejecución trabajando por proyecto a la vez.

#### Scenario: Petición enviada
- **WHEN** el usuario escribe una petición y la envía
- **THEN** se abre su ejecución y empieza a trabajar

#### Scenario: Petición vacía
- **WHEN** el texto está vacío o solo tiene espacios
- **THEN** no se puede enviar

#### Scenario: Ya hay una trabajando
- **WHEN** otra ejecución del mismo proyecto está trabajando
- **THEN** no se inicia la nueva, se explica el motivo y el texto escrito se conserva

### Requirement: Progreso
The system SHALL mostrar, mientras trabaja, en qué paso está la ejecución, el tiempo que lleva y los sucesos registrados, sin que el usuario tenga que actualizar la vista.

#### Scenario: Un agente trabaja
- **WHEN** el implementador está con la segunda tarea de tres
- **THEN** se ve que implementa la tarea 2 de 3 y con qué modelo

### Requirement: Decidir con el contenido delante
The system SHALL mostrar en cada aprobación el contenido completo que se aprueba y enviar la decisión ligada a él. SHALL mostrar como texto, sin interpretarlo, todo lo que proceda del repositorio o de los agentes.

#### Scenario: Aprobar la propuesta
- **WHEN** la propuesta está lista
- **THEN** se ven sus documentos, sus tareas, las dudas y los hallazgos de la última revisión, con los bloqueantes primero
- **AND** el usuario puede aprobarla o pedir cambios con un comentario

#### Scenario: Aprobar el resultado
- **WHEN** el resultado está listo
- **THEN** se ven los archivos cambiados, el diff completo, las comprobaciones, las que ya fallaban, los hallazgos de la revisión y los tests existentes modificados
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
