## Why

Copiar y pegar a mano tareas y bugs desde Azure DevOps pierde estructura (pasos para reproducir, criterios de aceptación, enlaces y adjuntos) y obliga a elegir cada vez el tipo de petición. Empezar por una integración de solo lectura con Azure DevOps —guardando el token en el llavero de macOS y sin dárselo nunca a los agentes— permite convertir cualquier tarea o bug en una petición lista para revisar y arrancar.

## What Changes

- Nueva biblioteca `crates/work-items` que normaliza tareas y bugs externos (título, tipo, estado, descripción, pasos de reproducción, criterios de aceptación, enlaces y adjuntos), convierte el HTML de Azure DevOps a texto legible, guarda el token de acceso personal en el llavero de macOS y consulta la API REST 7.1 de Azure DevOps únicamente en modo lectura.
- Cada proyecto puede conectar una organización y un proyecto de Azure DevOps (sugeridos automáticamente si el remoto git ya apunta a Azure DevOps); en `projects.json` solo se guardan la organización y el proyecto, nunca el token.
- En la pantalla del proyecto, «Importar de Azure DevOps» permite buscar tareas o bugs recientes (o ir directo por número `#123` o enlace), ver su contenido normalizado y rellenar la petición con su texto y el tipo sugerido («Bug» o «Cambio»), pidiendo confirmación antes de sustituir un borrador ya escrito.

## Capabilities

### New Capabilities

- `work-items`: conectar un proyecto a Azure DevOps en modo lectura, guardar su credencial en el llavero de macOS y normalizar tareas y bugs para convertirlos en peticiones.

### Modified Capabilities

- `projects`: recordar la organización y el proyecto de Azure DevOps asociados a un proyecto (sin guardar credenciales en `projects.json`) y borrar su credencial del llavero al desconectarlo o quitar el proyecto.
- `run-window`: importar una tarea o un bug de Azure DevOps en una petición nueva, seleccionando el tipo sugerido y protegiendo el borrador escrito.

## Impact

- `Cargo.toml` y `crates/work-items`: nueva biblioteca del workspace sin dependencias externas nuevas fuera de `Cargo.lock`.
- `src-tauri`: `work_items.rs`, `projects.rs`, `runs.rs` y comandos Tauri de estado, conexión, desconexión, búsqueda y lectura.
- `ui`: `AzureWorkItems.svelte`, `ProjectView.svelte` y `api.ts`.
- Ningún agente recibe acceso a red, al llavero ni al token; las ejecuciones y proyectos ya guardados siguen funcionando sin cambios.

## Fuera de alcance

- Escribir comentarios, cambiar estados o crear *pull requests* en Azure DevOps.
- Descargar binarios de adjuntos (se enumeran sus nombres para que el usuario y la propuesta sepan que existen).
- Integración con Jira (vendrá después sobre el mismo modelo de `crates/work-items`).
