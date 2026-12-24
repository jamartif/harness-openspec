## MODIFIED Requirements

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

### Requirement: Registro de uso
The system SHALL guardar, para cada llamada a un agente, la función, la CLI, el modelo, la duración y los tokens o el coste que informe la CLI con una respuesta válida.

#### Scenario: Coste no informado
- **WHEN** la CLI no informa de un coste
- **THEN** el coste queda como desconocido, no como cero

#### Scenario: Llamada fallida
- **WHEN** una llamada termina en error o con una respuesta que no se puede usar
- **THEN** se guarda como no terminada, con sus tokens y su coste desconocidos

### Requirement: Modelo que respondió
The system SHALL registrar qué modelo respondió cuando lo elige la CLI, y mostrarlo junto al uso en el resumen de la entrega.

#### Scenario: Copilot elige el modelo
- **WHEN** una función usa Copilot con el modelo `auto`
- **THEN** en ese resumen se ve `auto` y el modelo que respondió

### Requirement: Contradicciones a la vista
The system SHALL mostrar antes de aprobar, si el proyecto tiene documentos, las contradicciones que el redactor encuentre entre los documentos, las especificaciones y el código.

#### Scenario: Documento y código no coinciden
- **WHEN** un documento fija un valor distinto del que usa el código
- **THEN** el resumen muestra la diferencia y en qué se ha basado la propuesta
