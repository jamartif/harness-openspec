## MODIFIED Requirements

### Requirement: Repetir la comprobación
The system SHALL comprobar los agentes al entrar en «Agentes y cuentas» y permitir repetir la comprobación bajo petición. Mientras hay una comprobación en curso SHALL indicarlo e impedir iniciar otra.

#### Scenario: El usuario instala un agente con la app abierta
- **WHEN** el usuario instala OpenCode y pulsa «Volver a comprobar»
- **THEN** OpenCode pasa a aparecer como instalado

#### Scenario: Comprobación en curso
- **WHEN** hay una comprobación en curso
- **THEN** se muestra que está en curso y el botón está desactivado

#### Scenario: Falla la comprobación completa
- **WHEN** la app no puede completar la comprobación
- **THEN** se muestra un mensaje de error sin detalles técnicos y el botón vuelve a estar disponible
- **AND** se conservan los últimos resultados, si los había, mientras no se salga de la pantalla

### Requirement: Fallos aislados
The system SHALL limitar cada consulta de versión o sesión a una CLI a 10 segundos, y la de sus modelos a 15. El fallo o bloqueo de una CLI SHALL NOT impedir que se muestren los resultados de las demás.

#### Scenario: Una CLI se bloquea
- **WHEN** la consulta de sesión de OpenCode no termina en 10 segundos
- **THEN** OpenCode aparece como instalado, con sesión desconocida y un aviso de tiempo agotado
- **AND** los otros tres agentes muestran su resultado normal

#### Scenario: Una CLI termina con error
- **WHEN** `claude --version` termina con un código de error
- **THEN** Claude aparece como instalado, sin versión y con un aviso de fallo

#### Scenario: Una CLI deja un proceso en segundo plano
- **WHEN** una CLI termina pero deja abierto un proceso hijo que retiene su salida
- **THEN** la comprobación termina igualmente dentro del límite, con un margen de un segundo
