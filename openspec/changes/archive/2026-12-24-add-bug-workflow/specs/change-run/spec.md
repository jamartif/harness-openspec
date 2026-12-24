## ADDED Requirements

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
- **WHEN** fallan los dos intentos de reproducirlo
- **THEN** la ejecución pide ayuda y el usuario puede corregir la propuesta

#### Scenario: Bug sin test posible
- **WHEN** la propuesta explica por qué ninguna comprobación puede detectarlo y el usuario la aprueba
- **THEN** se implementa el arreglo sin reproducción
- **AND** el motivo queda en la propuesta

### Requirement: Test de reproducción protegido
The system SHALL rechazar un arreglo que cambie los archivos de test de la reproducción, salvo que el usuario haya pedido cambios después de ver el resultado.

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
The system SHALL permitir, cuando la implementación se detiene pidiendo ayuda, volver a redactar la propuesta con el fallo y un comentario opcional del usuario. SHALL conservar las tareas ya guardadas y pedir de nuevo la aprobación.

#### Scenario: Diagnóstico equivocado
- **WHEN** no se consigue reproducir el bug y el usuario pide corregir la propuesta con un comentario
- **THEN** el redactor recibe el comentario y la salida del último fallo
- **AND** nada se implementa hasta que se apruebe la propuesta nueva

#### Scenario: Ayuda en otra fase
- **WHEN** la ejecución pide ayuda antes de tener una propuesta aprobada
- **THEN** no se ofrece corregir la propuesta

## MODIFIED Requirements

### Requirement: Implementación verificada
The system SHALL implementar las tareas de una en una, ejecutar las comprobaciones después de cada una y guardar un commit solo si ninguna que pasaba al principio falla, salvo las indicadas en la tarea que reproduce un bug.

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

