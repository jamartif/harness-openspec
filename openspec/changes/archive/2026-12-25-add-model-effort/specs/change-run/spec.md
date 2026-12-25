## MODIFIED Requirements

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
The system SHALL guardar, para cada llamada a un agente, la función, la CLI, el modelo, el esfuerzo pedido, la duración y los tokens o el coste que informe la CLI con una respuesta válida.

#### Scenario: Coste no informado
- **WHEN** la CLI no informa de un coste
- **THEN** el coste queda como desconocido, no como cero

#### Scenario: Llamada fallida
- **WHEN** una llamada termina en error o con una respuesta que no se puede usar
- **THEN** se guarda como no terminada, con sus tokens y su coste desconocidos
