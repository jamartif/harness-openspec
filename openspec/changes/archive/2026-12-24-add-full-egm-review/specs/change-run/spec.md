## MODIFIED Requirements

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

## ADDED Requirements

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
