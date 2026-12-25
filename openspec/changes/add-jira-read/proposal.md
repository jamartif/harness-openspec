## Why

Los equipos que llevan sus tareas en Jira siguen copiando y pegando a mano. La base de `crates/work-items` ya normaliza tareas y guarda el token fuera de los agentes; falta el segundo proveedor.

## What Changes

- `crates/work-items` lee Jira Cloud (API REST v3) en modo lectura, con el mismo modelo que Azure DevOps. Admite tokens de API sin permisos acotados y con ellos (`read:jira-work`).
- Los comandos y el panel de importación dejan de ser exclusivos de Azure DevOps: reciben el proveedor.
- En la petición nueva aparece también «Importar de Jira». Un proyecto puede tener conectados los dos.

## Capabilities

### Modified Capabilities

- `work-items`: conectar Jira Cloud, buscar y normalizar sus tareas.
- `projects`: borrar también la credencial de Jira al desconectar o quitar el proyecto.
- `run-window`: importar una petición desde Jira.

## Impact

- `crates/work-items`: `http.rs` (común) y `jira.rs`; `WorkItem` y `WorkItemSummary` ganan `key`.
- `src-tauri`: comandos con proveedor en lugar de los cinco de Azure DevOps.
- `ui`: `AzureWorkItems.svelte` pasa a `WorkItems.svelte`.
- `projects.json`: `jira` opcional (sitio, proyecto y correo de la cuenta; nunca el token). Lo guardado sigue valiendo.

## Fuera de alcance

- Jira Data Center / Server y dominios propios.
- Escribir comentarios o cambiar estados.
- Descargar adjuntos.
