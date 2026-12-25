## Context

Primera integración externa del plan (`docs/PLAN.md`, secciones 6 y «Futuro — Integraciones»): lectura de tareas y bugs desde Azure DevOps antes que Jira, normalizada en `crates/work-items`, con el token guardado en el llavero de macOS y sin dar credenciales ni red a los agentes.

Comprobado en este Mac el 25-12-2026:
- `/usr/bin/curl` 8.14.1 con SecureTransport admite pasar cabeceras por `stdin` con `--config -` y desactivar redirecciones (por omisión sin `-L`), sin añadir dependencias TLS nuevas fuera de `Cargo.lock` (donde ya están `base64 0.23.1` y `url 2.5.9`).
- `/usr/bin/security -i` acepta por `stdin` `add-generic-password -U -s <servicio> -a <cuenta> -X <hex>` sin exponer el secreto en `argv`, y `find-generic-password -w` / `delete-generic-password` devuelven código `44` cuando la entrada no existe. Admite además una ruta de llavero explícita para tests sobre un llavero temporal.

## Decisions

### 1. Biblioteca `crates/work-items`

Nuevo miembro del workspace (`name = "harness-work-items"`). Dependencias: `base64 = "0.23"`, `harness-runner = { path = "../runner" }`, `serde`, `serde_json`, `thiserror`, `tokio`, `tokio-util`, `url = "2"`.

**Modelo normalizado (`src/model.rs`):**

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider { AzureDevOps }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SuggestedKind { Change, Bug }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItemSummary {
    pub id: u64,
    pub title: String,
    pub item_type: String,
    pub state: String,
    pub assigned_to: Option<String>,
    pub suggested_kind: SuggestedKind,
    pub web_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItemLink { pub label: String, pub url: String }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItemAttachment { pub name: String, pub size_bytes: Option<u64> }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItem {
    pub provider: Provider,
    pub id: u64,
    pub title: String,
    pub item_type: String,
    pub state: String,
    pub assigned_to: Option<String>,
    pub suggested_kind: SuggestedKind,
    pub description: String,
    pub repro_steps: String,
    pub acceptance_criteria: String,
    pub tags: Vec<String>,
    pub web_url: String,
    pub links: Vec<WorkItemLink>,
    pub attachments: Vec<WorkItemAttachment>,
}
```

- `suggested_kind_for_type(item_type: &str) -> SuggestedKind`: `Bug` si `item_type.trim()` coincide sin distinguir mayúsculas con `"bug"`, `"defect"`, `"defecto"` o `"incidencia"`; `Change` en los demás casos.
- `format_as_request(item: &WorkItem) -> String`:
  - Primera línea: `#{id} ({item_type}): {title}` (o `#{id}: {title}` si `item_type` está vacío).
  - Si `description` no está vacía, párrafo con `description`.
  - Si `repro_steps` no está vacío (y no es idéntico a `description`), bloque `Pasos para reproducir:\n{repro_steps}`.
  - Si `acceptance_criteria` no está vacío, bloque `Criterios de aceptación:\n{acceptance_criteria}`.
  - Bloque final con `Referencia en Azure DevOps: {web_url}` (si no está vacío), `Enlaces relacionados:\n- {label}: {url}` (o `- {url}` si `label` está vacío) si hay `links`, y `Adjuntos en la tarea (no descargados): {nombres unidos por ", "}` si hay `attachments`.

**Conversión de HTML (`src/html.rs`):**

`pub fn html_to_text(input: &str) -> String`:
- Si está vacío o solo espacios, devuelve `""`.
- Convierte saltos de bloque (`<br>`, `<br/>`, `</p>`, `</div>`, `</tr>`, `</h1..h6>`, `</blockquote>`, `</pre>`) en `\n`; `<li>` en `\n- ` (o `\n1. `, `\n2. `… dentro de `<ol>`, para no perder el orden de los pasos) y `</li>` en `\n`; `<a href="URL">texto</a>` conserva `texto (URL)` cuando `URL` es `http://` o `https://` y no coincide ya con `texto`; `<code>texto</code>` en línea entre comillas invertidas si no lleva salto de línea.
- Elimina `<script>…</script>` y `<style>…</style>` completos y el resto de etiquetas `<…>`.
- Decodifica entidades HTML (`&nbsp;`, `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&#39;`, numéricas decimales `&#N;` y hexadecimales `&#xH;`).
- Recorta espacios al final de cada línea y colapsa tres o más saltos seguidos en `\n\n`.

**Llavero (`src/keychain.rs`):**

```rust
pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>, WorkItemError>;
    fn set(&self, account: &str, secret: &str) -> Result<(), WorkItemError>;
    fn delete(&self, account: &str) -> Result<(), WorkItemError>;
}
```

- `KeychainSecretStore` (servicio por defecto `"es.javiermartinez.harness-openspec.azure-devops"`, con `with_keychain(service, keychain_path)` para tests sobre un `.keychain-db` temporal):
  - Valida que `service` y `account` solo contengan `[A-Za-z0-9._-]`.
  - `set`: codifica `secret.as_bytes()` en hexadecimal en minúsculas y ejecuta `/usr/bin/security -i` pasando por `stdin` `add-generic-password -U -s <service> -a <account> -X <hex> ["<keychain>"]\n`. El secreto no va nunca en `argv` ni en el entorno.
  - `get`: ejecuta `/usr/bin/security find-generic-password -w -s <service> -a <account> [<keychain>]`. Código de salida `44` → `Ok(None)`. Recorta solo `\r`/`\n` final que añade `security -w`.
  - `delete`: ejecuta `/usr/bin/security delete-generic-password -s <service> -a <account> [<keychain>]`. Código `44` → `Ok(())`.
- `MemorySecretStore` (con `Mutex<BTreeMap<String, String>>`) para pruebas rápidas del puente sin tocar el llavero del usuario.

**Direcciones y cliente de Azure DevOps (`src/azure.rs`):**

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AzureTarget {
    pub organization: String,
    pub project: String,
    /// `None`: `https://dev.azure.com`. Solo en tests locales se admite `http://127.0.0.1:<puerto>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}
```

- `parse_azure_target(input: &str) -> Result<AzureTarget, WorkItemError>`:
  - Rechaza entradas vacías, credenciales en la URL (`usuario:clave@`), parámetros `?`, fragmentos `#` en la base o segmentos `.` / `..`.
  - Acepta:
    1. `https://dev.azure.com/<org>/<project>[/...]` (ignorando sufijos como `/_workitems...`, `/_boards...`, `/_git/...`).
    2. `https://<org>.visualstudio.com/DefaultCollection/<project>[/...]` y `https://<org>.visualstudio.com/<project>[/...]`.
    3. Forma corta `<org>/<project>` (exactamente dos segmentos no vacíos sin esquema ni puntos en `<org>`).
  - Decodifica `%XX` en `organization` y `project` para guardarlos limpios y recodificarlos en cada petición HTTP y en `web_url` (`https://dev.azure.com/{enc(org)}/{enc(project)}`).
  - Cualquier otro esquema o dominio devuelve `WorkItemError::InvalidTarget("Usa una dirección de Azure DevOps, como https://dev.azure.com/organizacion/proyecto.")`.
- `suggest_azure_from_remote(remote_url: &str) -> Option<AzureTarget>`:
  - Reconoce `https://dev.azure.com/<org>/<project>/_git/<repo>`, `git@ssh.dev.azure.com:v3/<org>/<project>/<repo>`, `ssh://git@ssh.dev.azure.com/v3/<org>/<project>/<repo>` y `https://<org>.visualstudio.com/[DefaultCollection/]<project>/_git/<repo>` (quitando antes credenciales si las hubiera).
- `parse_work_item_query_id(query: &str) -> Option<u64>`:
  - Reconoce `123`, `#123` y URLs de Azure DevOps que contengan `/_workitems/edit/123` o `workitems/123` (con `id > 0`).
- Cliente `AzureClient`:
  - Usa `/usr/bin/curl` mediante `harness_runner::run` con `filtered_env`, tiempo máximo de 20 s, tope de 4 MiB, **sin** `--location` (no sigue redirecciones), `--silent --show-error`, `-w "\n%{http_code}"` y `--config -` por `stdin` con:
    - `url = "..."`
    - `header = "Accept: application/json"`
    - `header = "Authorization: Basic <base64(:<token>)>"`
    - En consultas WIQL: `request = "POST"`, `header = "Content-Type: application/json"` y el JSON WIQL en un segundo parámetro `--data-binary @-`? Mejor: con `--config -`, curl admite `data = "<escapado>"` en el mismo archivo de configuración por `stdin`, así todo viaja por `stdin` y nada por `argv` ni disco.
  - Oculta siempre `token` y su variante en base64 de cualquier detalle de error (`redact_secret`).
  - Clasificación de respuestas HTTP:
    - `401` o `203` (o `200` cuyo cuerpo empieza por `<` en vez de JSON, típico inicio de sesión HTML de Azure DevOps): `WorkItemError::Unauthorized("Azure DevOps rechazó el token (caducado o no válido). Usa un token con permiso de lectura «Work Items (Read)».")`.
    - `403`: `WorkItemError::Forbidden("El token no tiene permiso para leer tareas en este proyecto (necesita «Work Items: Read»).")`.
    - `404`: en lectura por id, `WorkItemError::NotFound(format!("No existe la tarea #{id} en este proyecto."))`; en verificación/búsqueda, `WorkItemError::NotFound("No se encontró la organización o el proyecto en Azure DevOps.".to_owned())`.
  - Operaciones (solo lectura):
    - `verify(&target, token, cancel)`: `POST {root}/{org}/{project}/_apis/wit/wiql?$top=1&api-version=7.1` con `SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project`.
    - `get_item(&target, token, id, cancel) -> Result<WorkItem, WorkItemError>`: `GET {root}/{org}/{project}/_apis/wit/workitems/{id}?$expand=relations&api-version=7.1`. Extrae `System.Title`, `System.WorkItemType`, `System.State`, `System.AssignedTo` (`displayName` o cadena), `System.Description` (`html_to_text`), `Microsoft.VSTS.TCM.ReproSteps` (`html_to_text`), `Microsoft.VSTS.Common.AcceptanceCriteria` (`html_to_text`), `System.Tags` (separadas por `;`), `web_url` (`_links.html.href` o `{web_base}/_workitems/edit/{id}`), `relations` (`AttachedFile` → `WorkItemAttachment` con `attributes.name` y `attributes.resourceSize`; `Hyperlink` / `ArtifactLink` con `http(s)://` y enlaces a otras tareas → `WorkItemLink`).
    - `search(&target, token, query, include_closed, cancel) -> Result<Vec<WorkItemSummary>, WorkItemError>`:
      - Si `parse_work_item_query_id(query)` da `Some(id)`, llama a `get_item` y devuelve 1 elemento (o `vec![]` si `NotFound` del elemento, para que el buscador muestre «Sin resultados» sin romper la pantalla).
      - Si no, construye WIQL `SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project` + (si `!include_closed`: `AND [System.State] NOT IN ('Closed', 'Removed', 'Done', 'Completed', 'Resolved', 'Cerrado', 'Eliminado')`) + (si `!query.trim().is_empty()`: `AND [System.Title] CONTAINS '<query con ' duplicada y sin saltos>'`) + `ORDER BY [System.ChangedDate] DESC`, con `$top=30`. Si no hay IDs, devuelve `vec![]`; si hay, pide `GET {root}/{org}/{project}/_apis/wit/workitems?ids=…&fields=System.Id,System.Title,System.WorkItemType,System.State,System.AssignedTo&api-version=7.1` y mantiene el orden devuelto por WIQL.

### 2. Puente (`src-tauri/src/work_items.rs` y `projects.rs`)

- `Project` gana:
  ```rust
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub azure_devops: Option<AzureTarget>,
  ```
  `update_project` conserva `azure_devops`, igual que conserva `skills` y `agents`.
- `RunManager` recibe `Arc<dyn SecretStore>` (`KeychainSecretStore::default()` en `RunManager::new` y `MemorySecretStore::default()` en `TestEnv`).
- Al quitar un proyecto (`remove_project`), borra también su entrada en `SecretStore` (`let _ = self.secrets.delete(project_id);`).

| Comando Tauri | Argumentos | Devuelve |
| --- | --- | --- |
| `azure_devops_status` | `projectId` | `AzureDevOpsStatus { configured: Option<AzureConnectionInfo>, hasToken: bool, suggestedUrl: Option<String> }` |
| `save_azure_devops` | `projectId`, `url`, `token: Option<String>` | `AzureDevOpsStatus` |
| `disconnect_azure_devops` | `projectId` | `AzureDevOpsStatus` |
| `search_azure_work_items` | `projectId`, `query`, `includeClosed` | `WorkItemSummary[]` |
| `get_azure_work_item` | `projectId`, `workItemId` | `ImportedWorkItem { item: WorkItem, requestText: String }` |

`AzureConnectionInfo`: `{ organization: String, project: String, webUrl: String }`.

Validación en `save_azure_devops` (errores por campo en `fields` cuando son de formulario):
- `url` vacía: `fields["url"] = "Escribe la dirección del proyecto en Azure DevOps."`; formato no admitido: `fields["url"] = err.to_string()`.
- `token`: se recorta; si viene vacío o `None`, se busca el ya guardado en `SecretStore` para ese `projectId`; si tampoco hay ninguno guardado, `fields["token"] = "Escribe un token de acceso personal de lectura."`.
- Antes de guardar, ejecuta `AzureClient::verify(&target, &effective_token, &cancel)`. Si falla, devuelve el error legible sin guardar ni en `SecretStore` ni en `projects.json`.
- Si `verify` pasa, guarda el token en `SecretStore` y `azure_devops = Some(target)` en `projects.json`.

### 3. Interfaz (`ui/src/lib/AzureWorkItems.svelte` y `ProjectView.svelte`)

- En `ProjectView.svelte`, encima del `<textarea id="request-text">` (dentro de `.request-card`, en una fila compacta `.request-import-bar`):
  - Botón secundario `Importar de Azure DevOps` (o `Cerrar Azure DevOps` cuando el panel está desplegado; si `project.azureDevops` existe, muestra al lado con texto tenue `{org}/{project}`).
  - Al abrirlo monta `<AzureWorkItems {project} currentDraft={requestText} onImport={applyImportedWorkItem} onProjectChange={onProjectUpdated} onClose={...} />` (pasando `onProjectUpdated` opcional desde `App.svelte` o recargando estado interno con `azureDevopsStatus`).
- Estados de `AzureWorkItems.svelte`:
  1. **Conexión** (cuando no está configurado, falta el token en el llavero o el usuario pulsa «Cambiar conexión»):
     - Campo `Dirección del proyecto` (`id="azure-url"`, pre-rellenado con `configured?.webUrl ?? suggestedUrl ?? ''`, ayuda `"Por ejemplo, https://dev.azure.com/organizacion/proyecto"`).
     - Campo `Token de acceso personal` (`id="azure-token"`, `type="password"`, `autocomplete="off"`, ayuda `"Solo lectura («Work Items: Read»). Se guarda en el llavero de macOS y nunca llega a los agentes."`; si ya había token guardado, nota `"Déjalo vacío para conservar el token actual."`).
     - Acciones: `Conectar` (llama a `saveAzureDevops`), `Desconectar` (si ya había configuración, borra del llavero y del proyecto) y `Cancelar`.
  2. **Explorador y vista previa** (conectado y con token):
     - Cabecera con `{organization} / {project}`, botones `Actualizar`, `Cambiar conexión` y `Desconectar`.
     - Buscador: campo `Buscar tarea o bug` (`placeholder="Número (#123), texto del título o enlace"`), casilla `Incluir cerradas` y botón `Buscar`. Al abrir carga las recientes abiertas (`query = ""`, `includeClosed = false`).
     - Lista de resultados: cada fila muestra `#{id}`, tipo (`itemType`), título, estado y asignado (si lo hay).
     - Al elegir una fila llama a `getAzureWorkItem(project.id, item.id)` y muestra la vista previa: título, tipo y estado, descripción/pasos/criterios legibles, enlaces y aviso si tiene adjuntos (`"Incluye N adjunto(s); en la petición se citan sus nombres sin descargarlos."`), más el botón primario **`Usar como petición`** (o si `currentDraft.trim() !== '' && currentDraft.trim() !== imported.requestText.trim()`, al pulsarlo pide confirmación inline `Ya tienes texto escrito en la petición.` con **`Sustituir petición`** y `Cancelar`).
  - Al confirmar la importación: rellena `requestText` (y `setRequestDraft`), fija `requestKind` a `'bug'` si `suggestedKind === 'bug'` o `'change'` si `'change'` (y `setRequestKindDraft`), cierra el panel de Azure DevOps y lleva el foco a `#request-text`.

## Risks

- Tokens caducados en Azure DevOps suelen responder `203` con HTML en lugar de `401`: el cliente detecta `203` y cuerpos no JSON como error de autenticación claro.
- El llavero de macOS puede pedir confirmación del usuario si cambia la firma del binario: si `security` falla o se deniega, el error se explica sin colgar la app (con timeout en `harness-runner`).
