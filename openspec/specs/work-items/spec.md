# work-items Specification

## Purpose

Leer tareas y bugs de un gestor externo —empezando por Azure DevOps— sin escribir en él y sin exponer credenciales a los agentes, normalizando su información para convertirla en una petición.

## Requirements

### Requirement: Conexión de solo lectura con Azure DevOps
The system SHALL permitir conectar un proyecto a una organización y un proyecto de Azure DevOps mediante un token de acceso personal de lectura, comprobando que puede leer antes de guardar la conexión. SHALL aceptar solo direcciones HTTPS de Azure DevOps (`dev.azure.com` y `*.visualstudio.com`) y SHALL NOT seguir redirecciones HTTP ni enviar operaciones de escritura, modificación o borrado.

#### Scenario: Sugerencia desde el remoto de git
- **WHEN** el proyecto aún no tiene Azure DevOps conectado y su repositorio tiene un remoto de Azure DevOps
- **THEN** propone esa organización y ese proyecto al abrir la conexión

#### Scenario: Token rechazado o sin permiso
- **WHEN** Azure DevOps rechaza el token, responde con una página de inicio de sesión o deniega el permiso de lectura
- **THEN** no se guarda la conexión y se explica el motivo sin mostrar el token

#### Scenario: Dirección ajena a Azure DevOps
- **WHEN** el usuario introduce una dirección que no pertenece a Azure DevOps o incluye credenciales en la URL
- **THEN** se rechaza sin enviar el token a ese servidor

### Requirement: Credencial en el llavero y fuera de los agentes
The system SHALL guardar los tokens de Azure DevOps y Jira en el llavero de macOS, separado de `projects.json` y de los registros de ejecución. SHALL NOT pasar el token en argumentos de línea de comandos, variables de entorno de agentes, mensajes de error ni encargos.

#### Scenario: Guardar y reabrir la app
- **WHEN** el usuario conecta Azure DevOps y reinicia la aplicación
- **THEN** `projects.json` solo contiene la organización y el proyecto, sin el token
- **AND** la conexión sigue activa leyendo el token del llavero

#### Scenario: Los agentes trabajan sin acceso al token
- **WHEN** se inicia una ejecución a partir de una tarea importada de Azure DevOps
- **THEN** los agentes reciben únicamente el texto normalizado que quedó en la petición y nunca el token

### Requirement: Buscar y normalizar tareas y bugs
The system SHALL permitir listar tareas recientes, filtrar por texto o estado cerrado y buscar directamente por identificador numérico o enlace de tarea en Azure DevOps. Al leer una tarea o un bug, SHALL normalizar título, tipo, estado, descripción en HTML, pasos de reproducción, criterios de aceptación, enlace web, enlaces relacionados y nombres de adjuntos, y sugerir «Bug» para defectos o bugs y «Cambio» para el resto.

#### Scenario: Buscar por número o enlace
- **WHEN** el usuario busca `#42`, `42` o pega el enlace web de la tarea 42
- **THEN** se consulta directamente esa tarea en el proyecto conectado

#### Scenario: Bug con pasos de reproducción en HTML y adjuntos
- **WHEN** se lee un elemento de tipo «Bug» cuya descripción o pasos de reproducción están en HTML y tiene enlaces y adjuntos
- **THEN** el HTML se convierte a texto legible sin etiquetas ni entidades sin decodificar
- **AND** el texto preparado para la petición incluye título, contenido, enlaces y los nombres de los adjuntos indicando que no se han descargado
- **AND** el tipo sugerido es «Bug»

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
