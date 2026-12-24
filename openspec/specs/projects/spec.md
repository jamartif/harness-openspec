# projects Specification

## Purpose

Recordar los repositorios del usuario y cómo se prepara, se comprueba y se trabaja en cada uno.

## Requirements

### Requirement: Alta de un proyecto
The system SHALL permitir añadir como proyecto una carpeta que sea un repositorio git con al menos un commit. SHALL NOT modificar la carpeta al añadirla.

#### Scenario: Repositorio válido
- **WHEN** el usuario elige una carpeta con un repositorio git
- **THEN** el proyecto aparece en la lista con el nombre de la carpeta y su rama activa como rama de partida
- **AND** nada cambia en la carpeta

#### Scenario: Carpeta sin repositorio
- **WHEN** la carpeta elegida no es un repositorio git o no tiene ningún commit
- **THEN** se explica el motivo y no se añade

#### Scenario: Subcarpeta de un repositorio
- **WHEN** el usuario elige una subcarpeta de un repositorio
- **THEN** se añade el repositorio completo, desde su raíz

#### Scenario: Proyecto repetido
- **WHEN** el repositorio ya estaba añadido
- **THEN** se abre el proyecto existente y no se duplica

### Requirement: Configuración del proyecto
The system SHALL guardar por proyecto la rama de partida, los comandos de preparación, las comprobaciones con nombre, su límite de tiempo y la CLI y el modelo de cada función. Los cambios SHALL afectar solo a las peticiones nuevas y a las que se reintenten desde la preparación.

#### Scenario: Se conserva al reiniciar
- **WHEN** el usuario guarda la configuración, cierra la app y la abre de nuevo
- **THEN** la configuración es la guardada

#### Scenario: Datos incorrectos
- **WHEN** una comprobación no tiene nombre o comando, dos se llaman igual, falta un modelo o la rama no existe
- **THEN** no se guarda y se indica qué corregir

#### Scenario: Corregir un comando de preparación
- **WHEN** una ejecución se detuvo porque falló la preparación, el usuario corrige el comando en el proyecto y reintenta
- **THEN** la ejecución usa el comando corregido

#### Scenario: Proyecto sin comprobaciones
- **WHEN** el proyecto no tiene comprobaciones
- **THEN** se avisa de que los cambios no se verificarán
- **AND** se puede trabajar igualmente

### Requirement: Quitar un proyecto
The system SHALL permitir quitar un proyecto de la lista sin borrar su repositorio ni sus ejecuciones guardadas, salvo que haya una trabajando.

#### Scenario: Volver a añadirlo
- **WHEN** el usuario quita un proyecto y lo añade otra vez
- **THEN** reaparecen sus ejecuciones anteriores

#### Scenario: Con una ejecución trabajando
- **WHEN** el usuario intenta quitar un proyecto con una ejecución en marcha
- **THEN** se rechaza y se pide pausarla antes

### Requirement: Riesgos a la vista
The system SHALL avisar, donde se configuran las comprobaciones, de que ejecutan código escrito por agentes con los permisos del usuario, y de que el código del proyecto se envía a los proveedores de los modelos elegidos.

#### Scenario: Configurar comprobaciones
- **WHEN** el usuario abre la configuración de un proyecto
- **THEN** ve ambos avisos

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
