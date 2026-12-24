## ADDED Requirements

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
