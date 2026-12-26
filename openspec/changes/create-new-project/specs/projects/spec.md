## ADDED Requirements

### Requirement: Crear un proyecto desde cero
The system SHALL crear, a petición del usuario, una carpeta con un repositorio git, una rama `main` y un primer commit, y añadirla como proyecto nuevo. SHALL NOT modificar una carpeta con contenido ni crear un repositorio dentro de otro.

#### Scenario: Carpeta nueva
- **WHEN** el usuario indica un nombre y una carpeta donde crearlo
- **THEN** el proyecto queda creado y abierto para contar qué se quiere construir

#### Scenario: Carpeta ocupada
- **WHEN** ya existe una carpeta con ese nombre y contenido
- **THEN** se explica el motivo y no se cambia nada

#### Scenario: Dentro de otro repositorio
- **WHEN** la carpeta elegida pertenece a un repositorio git
- **THEN** se explica el motivo y no se crea nada

### Requirement: Comandos de un proyecto nuevo
Al entregar la primera versión de un proyecto nuevo, the system SHALL guardar en su configuración los comandos aprobados. Hasta entonces, el proyecto SHALL admitir solo la petición de proyecto nuevo.

#### Scenario: Primera versión entregada
- **WHEN** se entrega la primera versión
- **THEN** la configuración contiene sus comandos de preparación y sus comprobaciones
- **AND** se pueden pedir cambios y bugs

#### Scenario: Primera petición descartada
- **WHEN** el usuario descarta la petición sin aprobar el resultado
- **THEN** el proyecto sigue siendo nuevo y se puede volver a pedir
