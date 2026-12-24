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
The system SHALL ejecutar la preparación y las comprobaciones del proyecto antes de redactar, y guardar cuáles fallaban ya.

#### Scenario: Una comprobación ya fallaba
- **WHEN** una comprobación falla antes de empezar y sigue fallando después de una tarea
- **THEN** no bloquea la tarea
- **AND** el resultado indica que ya fallaba

#### Scenario: La preparación falla
- **WHEN** un comando de preparación termina con error
- **THEN** la ejecución se detiene y pide ayuda con la salida del comando

### Requirement: Propuesta validada
The system SHALL redactar un cambio de OpenSpec con propuesta, requisitos, tareas y, si hace falta, diseño, y SHALL validarlo en modo estricto antes de pedir aprobación.

#### Scenario: Borrador que no valida
- **WHEN** OpenSpec rechaza el borrador
- **THEN** se pide una corrección con los errores
- **AND** si vuelve a fallar, la ejecución se detiene y pide ayuda

#### Scenario: Cambio sin efecto observable
- **WHEN** el borrador declara que no cambia ningún requisito
- **THEN** se acepta sin archivos de requisitos y queda marcado como tal en el cambio

### Requirement: Revisión de la propuesta
The system SHALL someter la propuesta a dos revisores independientes, uno de comprensión y otro de diseño y preparación. Un hallazgo SHALL contar como bloqueante solo si cita un texto que existe en lo revisado.

#### Scenario: Hallazgo bloqueante
- **WHEN** un revisor cita un fragmento real y lo marca como bloqueante
- **THEN** la propuesta se corrige una vez y se revisa de nuevo una vez
- **AND** los bloqueantes que queden se muestran al pedir la aprobación

#### Scenario: Cita inexistente
- **WHEN** un hallazgo bloqueante cita un texto que no aparece en lo revisado
- **THEN** se guarda como menor

### Requirement: Aprobación ligada al contenido
The system SHALL esperar la aprobación de la propuesta antes de implementar y la del resultado antes de entregar. Una aprobación SHALL valer solo para el contenido exacto que se mostró.

#### Scenario: Aprobación de un contenido anterior
- **WHEN** llega una aprobación cuya huella no coincide con el contenido actual
- **THEN** se rechaza y la ejecución sigue esperando

#### Scenario: Petición de cambios en la propuesta
- **WHEN** el usuario pide cambios con un comentario
- **THEN** la propuesta se redacta de nuevo con ese comentario y vuelve a revisarse

#### Scenario: Corrección del código
- **WHEN** el usuario pide corregir el código al ver el resultado
- **THEN** se añade una tarea con ese comentario, se implementa y se verifica

#### Scenario: Cambio de lo especificado
- **WHEN** el usuario pide cambiar lo especificado al ver el resultado
- **THEN** la propuesta se redacta de nuevo conservando el código hecho
- **AND** debe aprobarse otra vez antes de implementar

### Requirement: Implementación verificada
The system SHALL implementar las tareas de una en una, ejecutar las comprobaciones después de cada una y guardar un commit solo si ninguna que pasaba al principio falla.

#### Scenario: La tarea rompe un test
- **WHEN** una comprobación que pasaba falla tras implementar
- **THEN** el agente recibe la salida del fallo y lo intenta una segunda vez
- **AND** si falla de nuevo, la ejecución se detiene y pide ayuda sin crear el commit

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
The system SHALL entregar, tras la aprobación, una rama nueva en el repositorio del usuario con el cambio archivado en OpenSpec. SHALL NOT hacer push ni merge, ni cambiar la rama activa.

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
The system SHALL usar para cada función la CLI y el modelo configurados. SHALL NOT sustituirlos por otros si fallan.

#### Scenario: Modelo no disponible
- **WHEN** la CLI informa de que el modelo no está disponible
- **THEN** la ejecución se detiene y pide ayuda con ese motivo
- **AND** permite continuar con otro modelo elegido por el usuario

### Requirement: Registro de uso
The system SHALL guardar, para cada llamada a un agente, la función, la CLI, el modelo, la duración y los tokens o el coste que informe la CLI.

#### Scenario: Coste no informado
- **WHEN** la CLI no informa de un coste
- **THEN** el coste queda como desconocido, no como cero

### Requirement: Limpieza tras la entrega
The system SHALL borrar la copia de trabajo y las carpetas de revisión de una ejecución entregada, y conservar su registro. Un fallo al borrarlas SHALL NOT convertir la entrega en fallida.

#### Scenario: Entrega terminada
- **WHEN** la rama se ha entregado
- **THEN** la copia de trabajo deja de ocupar disco
- **AND** la petición, las revisiones, el resumen del resultado y el uso siguen disponibles
