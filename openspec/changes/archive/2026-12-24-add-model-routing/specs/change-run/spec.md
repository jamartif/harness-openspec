## MODIFIED Requirements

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

### Requirement: Modelos elegidos
The system SHALL usar para cada función la CLI y el modelo configurados. SHALL NOT sustituirlos por otros si fallan, salvo el modelo de refuerzo que el usuario haya configurado y solo tras dos fallos de verificación de una tarea.

#### Scenario: Modelo no disponible
- **WHEN** la CLI informa de que el modelo no está disponible
- **THEN** la ejecución se detiene y pide ayuda con ese motivo
- **AND** permite continuar con otro modelo elegido por el usuario
- **AND** no recurre al modelo de refuerzo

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

## ADDED Requirements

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
