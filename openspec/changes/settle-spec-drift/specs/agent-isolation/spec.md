## MODIFIED Requirements

### Requirement: Sin configuración personal
The system SHALL lanzar a los agentes sin las instrucciones, extensiones, *hooks* ni servidores que el usuario tenga configurados en cada CLI, y sin las extensiones, *hooks* ni servidores que incluya el repositorio. Las normas que el repositorio da en `AGENTS.md` o `CLAUDE.md` sí se siguen como reglas de código del proyecto: SHALL NOT dar a un agente más permisos que los de su función.

#### Scenario: Hook del repositorio
- **WHEN** el repositorio incluye *hooks* o servidores de Copilot o de Codex
- **THEN** no se ejecutan mientras trabaja un agente
- **AND** los archivos siguen en el repositorio al terminar

### Requirement: Agentes sin terminal
The system SHALL lanzar a los agentes sin herramientas para ejecutar comandos. Si una CLI solo puede leer archivos mediante comandos, SHALL ejecutarlos dentro de un sandbox del sistema operativo que impida leer los datos del usuario fuera de la copia, escribir fuera de ella, salvo en una carpeta temporal de la llamada que se borra al terminar, y usar la red. Solo el implementador SHALL poder editar archivos.

#### Scenario: Función de lectura
- **WHEN** trabaja el redactor o un revisor
- **THEN** no dispone de herramientas de escritura
- **AND** no dispone de terminal o, con Codex, sus comandos no pueden escribir en la copia

#### Scenario: Codex intenta salir de la copia
- **WHEN** Codex ejecuta un comando que lee la carpeta del usuario, un archivo `.env` o sus credenciales, o que usa la red
- **THEN** el sistema operativo lo deniega

#### Scenario: Copilot intenta salir de la copia
- **WHEN** Copilot pide leer un archivo de fuera de la copia, directamente o a través de un enlace
- **THEN** se le deniega

### Requirement: Archivos protegidos
The system SHALL descartar los cambios del implementador dentro de `openspec/`, así como los enlaces simbólicos que cree. Los archivos que git ignora pueden quedar en la copia, pero SHALL NOT llegar a la rama.

#### Scenario: Secreto en un archivo de entorno
- **WHEN** la copia contiene un archivo `.env` y el agente lo lee o busca texto en la carpeta
- **THEN** no obtiene su contenido

#### Scenario: Configuración hostil en el repositorio
- **WHEN** el repositorio incluye una configuración de OpenCode que permite la terminal
- **THEN** el agente trabaja sin terminal

#### Scenario: El implementador edita la especificación
- **WHEN** el implementador modifica un archivo de `openspec/`
- **THEN** ese cambio se deshace y se registra un aviso
- **AND** el resto de la tarea se conserva
