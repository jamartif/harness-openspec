## MODIFIED Requirements

### Requirement: Sin configuración personal
The system SHALL lanzar a los agentes sin las instrucciones, extensiones, *hooks* ni servidores que el usuario tenga configurados en cada CLI, y sin las extensiones, *hooks* ni servidores que incluya el repositorio. Las normas que el repositorio da en `AGENTS.md` o `CLAUDE.md` sí se siguen como reglas de código del proyecto: SHALL NOT dar a un agente más permisos que los de su función. El texto de las skills que el usuario active en la app llega dentro del encargo, con la misma condición.

#### Scenario: Hook del repositorio
- **WHEN** el repositorio incluye *hooks* o servidores de Copilot o de Codex
- **THEN** no se ejecutan mientras trabaja un agente
- **AND** los archivos siguen en el repositorio al terminar

#### Scenario: Skill activada en la app
- **WHEN** el usuario activa una skill para implementar
- **THEN** el implementador recibe su texto, pero no sus scripts, herramientas ni permisos
- **AND** las demás skills instaladas en la CLI siguen sin cargarse
