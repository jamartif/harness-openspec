## MODIFIED Requirements

### Requirement: Elegir el modelo de una lista
The system SHALL ofrecer, para cada función, los modelos que declara la CLI elegida, sin que el usuario tenga que escribir su identificador. SHALL NOT cambiar por su cuenta un modelo ya guardado ni elegir uno por el usuario, salvo los de partida de un proyecto recién añadido.

#### Scenario: Elegir un modelo
- **WHEN** el usuario abre la configuración de un proyecto con OpenCode instalado
- **THEN** puede elegir en un desplegable cualquiera de los modelos que OpenCode ofrece

#### Scenario: Cambiar de CLI
- **WHEN** el usuario cambia la CLI de una función
- **THEN** la lista pasa a ser la de esa CLI y se le pide que elija un modelo

#### Scenario: Modelo guardado que ya no existe
- **WHEN** el modelo guardado no está entre los que ofrece la CLI
- **THEN** sigue elegido y se indica que no está disponible

#### Scenario: No se pueden detectar
- **WHEN** la CLI no responde o no está instalada
- **THEN** se explica el motivo y se puede reintentar o escribir el modelo

#### Scenario: Cambiar modelos en una ejecución atascada
- **WHEN** una ejecución necesita ayuda y el usuario pulsa «Cambiar modelos»
- **THEN** elige entre las mismas listas

### Requirement: Configuración del proyecto
The system SHALL guardar por proyecto la rama de partida, los comandos de preparación, las comprobaciones con nombre, su límite de tiempo y la CLI y el modelo de cada función. Los cambios SHALL afectar solo a las peticiones nuevas y a las que se reintenten desde la preparación; estas conservan sus modelos, que se cambian en la propia ejecución.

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

### Requirement: Alta de un proyecto
The system SHALL permitir añadir como proyecto una carpeta que sea un repositorio git con al menos un commit y una rama local. SHALL NOT modificar la carpeta al añadirla.

#### Scenario: Repositorio válido
- **WHEN** el usuario elige una carpeta con un repositorio git
- **THEN** el proyecto aparece en la lista con el nombre de la carpeta y su rama activa como rama de partida
- **AND** nada cambia en la carpeta

#### Scenario: Carpeta sin repositorio
- **WHEN** la carpeta elegida no es un repositorio git no tiene ningún commit o no tiene ramas locales
- **THEN** se explica el motivo y no se añade

#### Scenario: Subcarpeta de un repositorio
- **WHEN** el usuario elige una subcarpeta de un repositorio
- **THEN** se añade el repositorio completo, desde su raíz

#### Scenario: Proyecto repetido
- **WHEN** el repositorio ya estaba añadido
- **THEN** se abre el proyecto existente y no se duplica
