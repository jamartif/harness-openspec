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
