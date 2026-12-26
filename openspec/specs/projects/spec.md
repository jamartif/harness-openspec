# projects Specification

## Purpose

Recordar los repositorios del usuario y cómo se prepara, se comprueba y se trabaja en cada uno.

## Requirements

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

### Requirement: Quitar un proyecto
The system SHALL permitir quitar un proyecto de la lista sin borrar su repositorio ni sus ejecuciones guardadas, salvo que haya una trabajando. Al quitarlo o al desconectar una integración externa, SHALL eliminar también del llavero las credenciales asociadas a ese proyecto.

#### Scenario: Volver a añadirlo
- **WHEN** el usuario quita un proyecto y lo añade otra vez
- **THEN** reaparecen sus ejecuciones anteriores

#### Scenario: Con una ejecución trabajando
- **WHEN** el usuario intenta quitar un proyecto con una ejecución en marcha
- **THEN** se rechaza y se pide pausarla antes

#### Scenario: Comprobación de especificaciones en marcha
- **WHEN** se están comprobando las especificaciones del proyecto
- **THEN** no se quita y se pide cancelar antes la comprobación

#### Scenario: Limpiar credencial al desconectar o quitar
- **WHEN** el usuario desconecta Azure DevOps o Jira, o quita el proyecto
- **THEN** se borra del llavero el token de esa integración, o los de todas al quitar el proyecto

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

### Requirement: Ejecuciones a la vista
The system SHALL mostrar desde cualquier pantalla los proyectos con sus ejecuciones sin terminar y las terminadas más recientes. En la pantalla de cada proyecto SHALL agruparlas según esperen al usuario, trabajen, estén en pausa o hayan terminado, con las que esperan primero.

#### Scenario: Otro proyecto necesita una decisión
- **WHEN** el usuario mira un proyecto y la ejecución de otro pasa a esperar su decisión
- **THEN** la ve marcada en la barra lateral y puede abrirla desde ahí

#### Scenario: Ventana estrecha
- **WHEN** la ventana tiene 640 píxeles de ancho
- **THEN** la lista se abre con un botón y nada se sale de la ventana

### Requirement: Configuración en su pantalla
The system SHALL mostrar la configuración del proyecto en una pantalla propia, avisar en ella de los cambios sin guardar y conservarlos si el usuario sale sin guardar.

#### Scenario: Salir sin guardar
- **WHEN** el usuario cambia un comando, vuelve al proyecto y abre otra vez la configuración
- **THEN** el cambio sigue ahí, sin guardar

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

### Requirement: Carpetas de documentos
The system SHALL permitir añadir y quitar carpetas de documentos por proyecto, excluir rutas y comprobar qué se puede leer antes de guardar.

#### Scenario: Comprobar una carpeta
- **WHEN** el usuario añade una carpeta y pulsa «Comprobar documentos»
- **THEN** ve cuántos documentos se pueden leer y cuáles no, con el motivo

#### Scenario: Carpeta inexistente
- **WHEN** intenta guardar una carpeta nueva que no existe
- **THEN** no se guarda y el error aparece junto a esa carpeta

#### Scenario: Envío al proveedor
- **WHEN** el usuario ve la sección de documentos
- **THEN** se le indica que los títulos y fragmentos relacionados se envían al proveedor del modelo que redacta, y que los datos usados quedan en el repositorio y llegan a los modelos que revisan e implementan

### Requirement: Modelo de refuerzo
The system SHALL permitir elegir en cada proyecto un modelo de refuerzo opcional, distinto del que implementa o igual con otro esfuerzo.

#### Scenario: Elegir refuerzo
- **WHEN** el usuario activa el refuerzo y elige un modelo
- **THEN** las ejecuciones nuevas lo usan si una tarea falla dos veces

#### Scenario: Mismo modelo
- **WHEN** el refuerzo elegido es el mismo modelo que implementa, con el mismo esfuerzo
- **THEN** no se guarda y se pide otro

#### Scenario: Mismo modelo con más esfuerzo
- **WHEN** el refuerzo es el mismo modelo que implementa con otro esfuerzo
- **THEN** se guarda y se usa como refuerzo

### Requirement: Límite de tokens
The system SHALL permitir fijar en cada proyecto un límite opcional de tokens por ejecución, y aplicarlo a las ejecuciones nuevas y a las que se reintenten desde la preparación.

#### Scenario: Fijar un límite
- **WHEN** el usuario guarda un límite
- **THEN** las ejecuciones nuevas se detienen al alcanzarlo
- **AND** las que ya habían pasado de la preparación conservan el suyo

#### Scenario: Límite no válido
- **WHEN** el valor no es un número dentro del rango admitido
- **THEN** no se guarda y se explica el rango

### Requirement: Elegir el esfuerzo
The system SHALL permitir elegir, junto al modelo de cada función, uno de los niveles de esfuerzo que declara la CLI para ese modelo. Por defecto SHALL usar el del modelo. SHALL NOT ofrecer niveles que no se sepa si admite.

#### Scenario: Elegir un nivel
- **WHEN** el modelo elegido admite varios niveles
- **THEN** el usuario puede elegir uno o dejar el del modelo

#### Scenario: Modelo sin niveles
- **WHEN** el modelo no declara niveles y no hay ninguno guardado
- **THEN** no se muestra el selector de esfuerzo

#### Scenario: Cambiar de modelo
- **WHEN** el nuevo modelo no admite el nivel elegido
- **THEN** vuelve al del modelo y se avisa

#### Scenario: Nivel guardado que ya no existe
- **WHEN** el nivel guardado no está entre los que declara la CLI
- **THEN** sigue elegido y se indica que no está disponible

#### Scenario: Cambiar el esfuerzo en una ejecución atascada
- **WHEN** una ejecución necesita ayuda y el usuario pulsa «Cambiar modelos»
- **THEN** también puede cambiar el esfuerzo

### Requirement: Orden de arreglo de una comprobación
The system SHALL permitir guardar con cada comprobación una orden opcional que la arregle y proponerla para los formateadores que reconoce. SHALL NOT guardarla ni ejecutarla sin que el usuario la confirme.

#### Scenario: Formateador reconocido
- **WHEN** una comprobación es `cargo fmt --all --check` y no tiene orden de arreglo
- **THEN** se ofrece usar `cargo fmt --all`, que se guarda solo al guardar la configuración

#### Scenario: Orden no reconocida
- **WHEN** la comprobación no es un formateador conocido
- **THEN** el campo queda vacío y se puede escribir a mano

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
