## MODIFIED Requirements

### Requirement: Entrega local
The system SHALL entregar, tras la aprobación, una rama nueva en el repositorio del usuario con el cambio archivado en OpenSpec. SHALL NOT hacer push sin que el usuario lo pida para esa rama, ni hacer merge, ni cambiar la rama activa.

#### Scenario: Resultado aprobado
- **WHEN** el usuario aprueba el resultado
- **THEN** aparece la rama `harness/<id>` en su repositorio
- **AND** su rama activa y sus archivos no cambian

#### Scenario: La rama ya existe
- **WHEN** ya existe una rama con ese nombre y otro contenido
- **THEN** no se sobrescribe y la ejecución pide ayuda
- **AND** la entrega puede reintentarse cuando la rama quede libre

## ADDED Requirements

### Requirement: Subir la rama
The system SHALL subir, solo cuando el usuario lo pida, la rama entregada al remoto que elija, con la configuración de git del usuario. SHALL NOT forzar, subir otras ramas ni etiquetas, ni dar a un agente acceso a esta acción.

#### Scenario: Rama subida
- **WHEN** el usuario pide subir la rama a un remoto
- **THEN** el remoto tiene la rama `harness/<id>` y ninguna otra referencia cambia
- **AND** la ejecución recuerda a qué remoto se subió

#### Scenario: El remoto la rechaza
- **WHEN** falla la sesión, la red, un *hook* o el remoto ya tiene esa rama con otro contenido
- **THEN** la rama local no cambia, se explica el motivo y se puede reintentar

#### Scenario: Credenciales en la dirección del remoto
- **WHEN** la dirección del remoto incluye un usuario o un token
- **THEN** no aparecen en la pantalla, en los errores ni en lo que se guarda

#### Scenario: Cierre a mitad
- **WHEN** la app se cierra mientras sube
- **THEN** se termina el proceso y al volver se puede pedir de nuevo
