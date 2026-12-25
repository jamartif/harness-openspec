## ADDED Requirements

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
