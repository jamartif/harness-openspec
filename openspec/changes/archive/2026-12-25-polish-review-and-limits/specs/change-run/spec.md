## MODIFIED Requirements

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

### Requirement: Registro de uso
The system SHALL guardar, para cada llamada a un agente, la función, la CLI, el modelo, el esfuerzo pedido, la duración y los tokens o el coste que informe la CLI, aunque la llamada falle o su respuesta no sea válida.

#### Scenario: Coste no informado
- **WHEN** la CLI no informa de un coste
- **THEN** el coste queda como desconocido, no como cero

#### Scenario: Llamada fallida
- **WHEN** una llamada termina en error, se cancela o devuelve una respuesta que no se puede usar
- **THEN** se guarda como no terminada y conserva los tokens y el coste que la CLI haya informado, o desconocidos si no informó

## ADDED Requirements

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
