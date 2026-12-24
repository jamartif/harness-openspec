## ADDED Requirements

### Requirement: Comandos propuestos
The system SHALL proponer, al añadir un proyecto y cuando el usuario lo pida, los comandos de preparación y comprobación que reconozca en los manifiestos de su rama de partida. SHALL NOT ejecutarlos ni guardarlos sin que el usuario lo confirme.

#### Scenario: Proyecto reconocido
- **WHEN** el usuario añade un repositorio con una interfaz Node en `ui/` y un espacio de trabajo Rust en la raíz
- **THEN** se abre su configuración con la instalación y los scripts de `ui/` y los tests de Rust ya escritos
- **AND** nada queda guardado hasta que pulse guardar

#### Scenario: Proyecto no reconocido
- **WHEN** no hay ningún manifiesto conocido
- **THEN** se explica que debe añadir los comandos a mano

#### Scenario: Configuración ya escrita
- **WHEN** el usuario pide detectar comandos en un proyecto que ya tiene algunos
- **THEN** se añaden solo los que faltan y los suyos no cambian

#### Scenario: Cambios sin guardar en la carpeta
- **WHEN** el manifiesto de la carpeta del usuario difiere del de la rama de partida
- **THEN** se propone lo que dice la rama de partida

### Requirement: Configuración pendiente a la vista
The system SHALL avisar, donde se escribe la petición, de que hay configuración sin guardar o de que el proyecto no tiene comprobaciones guardadas. SHALL permitir enviarla igualmente.

#### Scenario: Comandos detectados sin guardar
- **WHEN** el usuario escribe una petición sin haber guardado los comandos detectados
- **THEN** ve que no se usarán y que el cambio no se verificará
