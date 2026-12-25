# custom-agents Specification

## Purpose

Añadir a un proyecto agentes propios que implementan ciertas tareas o suman una revisión, con los permisos de su función.

## Requirements

### Requirement: Definir agentes propios
The system SHALL permitir crear, editar y borrar en cada proyecto agentes con nombre, instrucciones, uso, modelo y skills. SHALL permitir partir de una definición instalada para Claude, Codex, GitHub Copilot u OpenCode, del repositorio o de otro proyecto, sin modificarla.

#### Scenario: Partir de uno instalado
- **WHEN** el usuario elige una definición existente
- **THEN** ve su texto en el formulario antes de guardar
- **AND** no se añade nada al proyecto hasta que guarda

#### Scenario: Definición que pide herramientas
- **WHEN** la definición declara herramientas o pide ejecutar comandos
- **THEN** se avisa de que esa parte no funcionará

#### Scenario: Definición del repositorio
- **WHEN** el repositorio trae definiciones de agentes
- **THEN** se ofrecen sin añadirlas y se dice que las escribió quien puede cambiar el repositorio

#### Scenario: Datos incompletos
- **WHEN** falta el nombre, las instrucciones o qué revisa
- **THEN** no se guarda y se señala cada campo

### Requirement: Agentes que implementan
The system SHALL encargar cada tarea al agente propio cuyas rutas reconozcan más archivos de esa tarea; si ninguno los reconoce, al primero sin rutas; y si no hay, al implementador habitual. Las comprobaciones, el reintento y el refuerzo SHALL ser los mismos.

#### Scenario: Tarea de interfaz
- **WHEN** un agente tiene la ruta `ui/` y una tarea toca un archivo de esa carpeta
- **THEN** la hace ese agente con su modelo y sus instrucciones
- **AND** las tareas que no tocan esa ruta las hace el implementador habitual

#### Scenario: Se ve antes de aprobar
- **WHEN** la propuesta espera la aprobación
- **THEN** cada tarea que hará un agente propio dice cuál

#### Scenario: Falla dos veces
- **WHEN** la tarea de un agente falla dos veces y hay modelo de refuerzo
- **THEN** la intenta el modelo de refuerzo con las instrucciones del agente

### Requirement: Agentes que revisan
The system SHALL añadir los agentes que revisan a los revisores de serie, sin sustituir a ninguno. Cada uno SHALL trabajar en una sesión nueva, sin ver a los demás. Sus hallazgos SHALL seguir las mismas reglas que los demás.

#### Scenario: Revisor de seguridad del resultado
- **WHEN** un agente que revisa el resultado encuentra un bloqueante con cita válida
- **THEN** se corrige en la misma ronda que los del revisor de serie
- **AND** su revisión se muestra con el nombre del agente

#### Scenario: Cita inexistente
- **WHEN** un bloqueante de un agente cita un texto que no existe
- **THEN** se guarda como menor

#### Scenario: Agente que revisa las dos cosas
- **WHEN** un agente revisa la propuesta y el resultado
- **THEN** participa en las dos revisiones, y no en la del test que reproduce un bug

### Requirement: Skills de un agente
The system SHALL entregar a un agente propio solo las skills elegidas para él.

#### Scenario: Skill solo para un agente
- **WHEN** una skill no tiene ninguna función y un agente la tiene elegida
- **THEN** la recibe ese agente y ningún otro

#### Scenario: Skill quitada
- **WHEN** la skill se quita del proyecto o de la petición
- **THEN** el agente trabaja sin ella

### Requirement: Versión del agente en la ejecución
The system SHALL conservar en cada ejecución las instrucciones y el modelo del agente con los que empezó, salvo que el usuario los cambie tras un fallo.

#### Scenario: Se edita a medias
- **WHEN** el usuario edita o borra un agente con una ejecución en marcha
- **THEN** esa ejecución sigue con el que tenía

#### Scenario: El agente falla
- **WHEN** la ejecución se detiene porque falla la CLI o el modelo de un agente
- **THEN** el usuario puede darle otro modelo o seguir sin él

#### Scenario: Ejecución o proyecto anteriores
- **WHEN** se abre un proyecto o una ejecución guardados sin agentes
- **THEN** funcionan igual que antes
