## MODIFIED Requirements

### Requirement: Agentes sin terminal
The system SHALL lanzar a los agentes sin herramientas para ejecutar comandos. Si una CLI solo puede leer archivos mediante comandos, SHALL ejecutarlos dentro de un sandbox del sistema operativo que impida leer los datos del usuario fuera de la copia, escribir fuera de ella y usar la red. Solo el implementador SHALL poder editar archivos.

#### Scenario: Función de lectura
- **WHEN** trabaja el redactor o un revisor
- **THEN** no dispone de herramientas de escritura
- **AND** no dispone de terminal o, con Codex, sus comandos no pueden escribir

#### Scenario: Codex intenta salir de la copia
- **WHEN** Codex ejecuta un comando que lee la carpeta del usuario, un archivo `.env` o sus credenciales, o que usa la red
- **THEN** el sistema operativo lo deniega

#### Scenario: Copilot intenta salir de la copia
- **WHEN** Copilot pide leer un archivo de fuera de la copia, directamente o a través de un enlace
- **THEN** se le deniega

## ADDED Requirements

### Requirement: Sin configuración personal
The system SHALL lanzar a los agentes sin las instrucciones, extensiones, *hooks* ni servidores que el usuario tenga configurados en cada CLI, y sin los que incluya el repositorio.

#### Scenario: Hook del repositorio
- **WHEN** el repositorio incluye *hooks* o servidores de Copilot o de Codex
- **THEN** no se ejecutan mientras trabaja un agente
- **AND** los archivos siguen en el repositorio al terminar
