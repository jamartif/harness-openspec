## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: Límite de los requisitos en el encargo
The system SHALL indicar al redactor el tamaño máximo que OpenSpec admite para el texto de un requisito.

#### Scenario: Requisito con muchos casos
- **WHEN** se pide redactar una propuesta
- **THEN** el encargo dice el límite de 500 caracteres y que los casos van en escenarios
