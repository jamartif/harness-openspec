## ADDED Requirements

### Requirement: Agentes propios sin permisos añadidos
The system SHALL lanzar a un agente propio con los permisos, la carpeta y el entorno de su función. Sus instrucciones llegan dentro del encargo; SHALL NOT activar las herramientas, los servidores ni los permisos que declare su definición.

#### Scenario: Definición con terminal
- **WHEN** la definición de un agente declara la terminal entre sus herramientas
- **THEN** el agente trabaja sin terminal

#### Scenario: Revisor propio
- **WHEN** un agente propio revisa
- **THEN** solo puede leer una carpeta temporal con lo mismo que ve el revisor de serie de esa revisión
