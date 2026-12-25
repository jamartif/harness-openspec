## ADDED Requirements

### Requirement: Conexión de solo lectura con Jira Cloud
The system SHALL permitir conectar un proyecto a un proyecto de Jira Cloud con el correo de la cuenta y un token de API, con permisos acotados o sin ellos, comprobando que puede leer antes de guardar la conexión. SHALL enviar el token solo al sitio `*.atlassian.net` indicado o a `api.atlassian.com`, y SHALL NOT seguir redirecciones ni enviar operaciones de escritura.

#### Scenario: Credencial rechazada en un proyecto público
- **WHEN** Jira responde correctamente como anónimo pero indica que la identificación falló
- **THEN** no se guarda la conexión y se explica que el correo o el token no valen

#### Scenario: Token con permisos acotados
- **WHEN** el sitio rechaza el token y la API de Atlassian lo acepta para ese sitio
- **THEN** la conexión se guarda y las lecturas siguientes usan la API de Atlassian

#### Scenario: Cambiar de cuenta o de sitio
- **WHEN** el usuario cambia el correo o el sitio sin escribir otro token
- **THEN** se pide un token nuevo y no se envía el guardado

#### Scenario: Dirección ajena a Jira Cloud
- **WHEN** la dirección no es de `*.atlassian.net` o incluye credenciales
- **THEN** se rechaza sin enviar el token

### Requirement: Buscar y normalizar tareas de Jira
The system SHALL permitir listar las tareas recientes del proyecto de Jira, filtrar por título o incluir cerradas, e ir directo por clave, número o enlace. SHALL normalizar la tarea al mismo modelo que Azure DevOps, incluidos el entorno, los criterios de aceptación y los pasos para reproducir cuando estén en campos personalizados con ese nombre.

#### Scenario: Buscar por clave, número o enlace
- **WHEN** el proyecto conectado es `PROJ` y el usuario busca `proj-12`, `12` o pega el enlace de esa tarea
- **THEN** se consulta directamente `PROJ-12`

#### Scenario: Texto con símbolos de búsqueda
- **WHEN** el texto contiene comillas u operadores de búsqueda de Jira
- **THEN** se buscan como texto y no alteran la consulta

#### Scenario: Error de Jira en español
- **WHEN** se lee una tarea de tipo «Error»
- **THEN** el tipo sugerido es «Bug»

## MODIFIED Requirements

### Requirement: Credencial en el llavero y fuera de los agentes
The system SHALL guardar los tokens de Azure DevOps y Jira en el llavero de macOS, separado de `projects.json` y de los registros de ejecución. SHALL NOT pasar el token en argumentos de línea de comandos, variables de entorno de agentes, mensajes de error ni encargos.

#### Scenario: Guardar y reabrir la app
- **WHEN** el usuario conecta Azure DevOps y reinicia la aplicación
- **THEN** `projects.json` solo contiene la organización y el proyecto, sin el token
- **AND** la conexión sigue activa leyendo el token del llavero

#### Scenario: Los agentes trabajan sin acceso al token
- **WHEN** se inicia una ejecución a partir de una tarea importada de Azure DevOps
- **THEN** los agentes reciben únicamente el texto normalizado que quedó en la petición y nunca el token
