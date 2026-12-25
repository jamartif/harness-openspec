## Context

Segundo proveedor sobre `crates/work-items`. Comprobado el 25-12-2026 con la referencia OpenAPI de Atlassian y peticiones anónimas a una instancia pública de Jira Cloud:

- `GET /rest/api/3/search/jql` exige una consulta acotada (`400` si no) y devuelve `{"issues":[{id,key,fields}],"nextPageToken"?}`. `/rest/api/3/search` se está retirando: no se usa.
- `GET /rest/api/3/issue/{idOrKey}` devuelve `404` si no existe **o** no hay permiso. Con `expand=renderedFields,names` da el HTML de los campos y el nombre visible de los personalizados. `id` llega como cadena numérica.
- `GET /rest/api/3/project/{key}`: `200`, `401` o `404`. La clave distingue mayúsculas.
- **Con credenciales malas, un proyecto público responde `200` como anónimo.** Solo lo delata la cabecera `x-seraph-loginreason: AUTHENTICATED_FAILED` (`AUTHENTICATION_DENIED` si exige CAPTCHA).
- Autenticación `Basic base64(correo:token)`. Los tokens con permisos acotados solo valen en `https://api.atlassian.com/ex/jira/{cloudId}`; los demás, en `https://{sitio}.atlassian.net`.
- `GET https://{sitio}.atlassian.net/_edge/tenant_info` da `{"cloudId":"…"}` sin credenciales. No está documentado: si falla, se trata como token rechazado.

## Decisions

### 1. Biblioteca

**`src/http.rs` (nuevo, privado).** Sale de `azure.rs` sin cambiar su comportamiento: `config_value`, `send_request`, `HttpResponse`, `parse_json`, `is_http_url`, `encode_segment`, `percent_decode`, `loopback_base`.

- `send_request(request: Request<'_>, cancel) -> Result<HttpResponse, WorkItemError>`, con `Request { provider: Provider, url: &str, basic: Option<Basic<'_>>, body: Option<&str> }` y `Basic { user: &str, token: &str }` (Azure DevOps usa `user = ""`). Sin `basic` no se manda `Authorization`.
- `HttpResponse` gana `login_reason: String`, leída con `-w "\n%header{x-seraph-loginreason}\n%{http_code}"`. Las dos últimas líneas son la cabecera y el estado.
- Se conservan `--disable` como primer argumento, la configuración por `stdin`, la ausencia de `--location`, los límites y la ocultación del token y de `base64(user:token)`. Los mensajes nombran al proveedor (`Provider::label()`: «Azure DevOps» o «Jira»).

**`src/model.rs`.**

- `Provider::Jira` (se serializa `"jira"`) y `Provider::label()`.
- `WorkItem` y `WorkItemSummary` ganan `pub key: String` después de `id`: `"#42"` en Azure DevOps, `"PROJ-12"` en Jira. `id` sigue siendo `u64`.
- `format_as_request`: la primera línea usa `key` en lugar de `#{id}`, y la referencia, `Referencia en {label}: {web_url}`. El resultado para Azure DevOps no cambia.
- `suggested_kind_for_type`: añade `"error"` (así se llama «Bug» en Jira en español).

**`src/keychain.rs`.** Añade `DEFAULT_JIRA_SERVICE = "es.javiermartinez.harness-openspec.jira"`.

**`src/jira.rs` (nuevo).**

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraTarget {
    /// Nombre del sitio: `equipo` en `equipo.atlassian.net`.
    pub site: String,
    pub project_key: String,
    pub email: String,
    /// Solo con tokens de permisos acotados, que se usan en `api.atlassian.com`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_id: Option<String>,
    /// Solo pruebas: `http://127.0.0.1:<puerto>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}
```

- `parse_jira_url(input: &str) -> Result<(String, String), WorkItemError>` devuelve sitio en minúsculas y clave en mayúsculas.
  - Solo `https`, sin puerto ni credenciales, con anfitrión `<sitio>.atlassian.net`; `<sitio>` es una sola etiqueta `[a-z0-9-]`, sin guion al principio ni al final.
  - La clave sale de `/browse/CLAVE-12`, `/browse/CLAVE`, `/projects/CLAVE[/…]` en cualquier punto de la ruta (`/jira/software/projects/CLAVE/boards/1`, `/jira/software/c/projects/CLAVE/…`, `/jira/core/projects/CLAVE/…`) o `/jira/servicedesk/projects/CLAVE/…`. Consulta y fragmento se ignoran.
  - Clave válida: `[A-Z][A-Z0-9_]+`.
  - Error: `InvalidTarget("Usa la dirección de un proyecto o una tarea de Jira Cloud, como https://equipo.atlassian.net/browse/PROJ-12.")`.
- `JiraTarget::web_url()` → `https://{site}.atlassian.net/browse/{project_key}`.
- Raíz de la API: `base_url` (validada con `loopback_base`; con `cloud_id`, `{base_url}/ex/jira/{cloud_id}`), `https://api.atlassian.com/ex/jira/{cloud_id}` o `https://{site}.atlassian.net`. Antes de cada petición se vuelven a validar `site` y `project_key` con las reglas de arriba y `cloud_id` con `[A-Za-z0-9-]+`: vienen de un archivo editable y el token no puede salir a otro servidor.
- Estados, en este orden:
  - `login_reason` contiene `AUTHENTICATION_DENIED`: `Unauthorized("Jira pide un CAPTCHA a esta cuenta. Entra en Jira con el navegador y vuelve a intentarlo.")`.
  - `401`, o `login_reason` contiene `AUTHENTICATED_FAILED` (**aunque el estado sea `200` o `404`**), o `200` con cuerpo HTML: `Unauthorized("Jira rechazó el correo o el token (caducado, no válido o sin permiso de lectura «read:jira-work»).")`.
  - `403`: `Forbidden("La cuenta no tiene permiso para leer tareas en este proyecto de Jira.")`.
  - `404`: en una tarea, `NotFound("No existe la tarea {clave} o la cuenta no puede verla.")`; en el resto, `NotFound("No se encontró el proyecto {CLAVE} en Jira o la cuenta no puede verlo.")`.
  - `429`: `Other("Jira ha limitado las peticiones. Espera un momento y vuelve a intentarlo.")`.
  - `3xx` y los demás: como en Azure DevOps, con «Jira».
- `JiraClient`:
  - `connect(target, token, cancel) -> Result<JiraTarget, WorkItemError>`: con `cloud_id = None`, `GET /rest/api/3/project/{key}`. Si da `Unauthorized` y no es CAPTCHA, pide `tenant_info` **sin credenciales** y repite contra `/ex/jira/{cloudId}`. Devuelve el destino con el que funcionó; si fallan ambos, el primer error. No busca `cloudId` ante otros errores.
  - `get_item(target, token, reference: &str, cancel) -> Result<WorkItem, _>`: `GET /rest/api/3/issue/{reference}?fields=*all,-comment,-worklog&expand=renderedFields,names`. `reference` es el identificador interno de Jira (`id`, solo cifras) o `CLAVE-N`. Un número **no** se convierte en `{project_key}-N`: eso solo lo hace la búsqueda.
  - `search(target, token, query, include_closed, cancel) -> Result<Vec<WorkItemSummary>, _>`.
- Referencia directa: `12`, `#12` (→ `{project_key}-12`), `PROJ-12` sin distinguir mayúsculas, `…/browse/PROJ-12` y `?selectedIssue=PROJ-12` en direcciones del propio sitio. Si el enlace es de otro proyecto o la tarea no existe, resultado vacío. Una clave suelta de otro proyecto se busca como texto («UTF-8», «SHA-256»).
- Texto: `project = "CLAVE" [AND statusCategory != Done] [AND summary ~ "texto*"] ORDER BY updated DESC`, `maxResults=30`, `fields=summary,issuetype,status,assignee`. Los caracteres con significado en la búsqueda (`+ - & | ! ( ) { } [ ] ^ ~ * ? \ / : "` y los de control) pasan a espacio. Si no queda nada, resultado vacío sin llamar a Jira.
- Normalización:
  - `web_url` = `https://{site}.atlassian.net/browse/{key}`; nunca la `self` de la respuesta.
  - `description` = `html_to_text(renderedFields.description)`. Si hay `environment`, se añade como párrafo `Entorno:\n…`.
  - Con `names`, el campo cuyo nombre recortado y en minúsculas es `acceptance criteria`, `criterios de aceptación` o `criterios de aceptacion` va a `acceptance_criteria`; `steps to reproduce` o `pasos para reproducir`, a `repro_steps`. Se usa su HTML; si no lo hay y el valor es una cadena, esa cadena.
  - `tags` = `labels`. `attachments` = `fields.attachment[]` (`filename`, `size`).
  - `links`: `parent` (`Tarea superior: resumen`), y cada `issuelinks[]` con `inwardIssue` (`type.inward`) u `outwardIssue` (`type.outward`): etiqueta `{relación} {clave}: {resumen}`. La dirección se construye con la clave.

### 2. Puente

`src-tauri/src/work_items.rs` pasa a tener proveedor. `Project` gana `jira: Option<JiraTarget>` con el mismo trato que `azure_devops`. `RunManager` recibe `SecretStores { azure_devops, jira }` (cada uno `Arc<dyn SecretStore>`). Quitar un proyecto borra las dos credenciales.

| Comando | Argumentos | Devuelve |
| --- | --- | --- |
| `work_items_status` | `projectId`, `provider` | `WorkItemsStatus` |
| `connect_work_items` | `projectId`, `provider`, `input: { url, email, token }` (`email` y `token` admiten `null`) | `WorkItemsStatus` |
| `disconnect_work_items` | `projectId`, `provider` | `WorkItemsStatus` |
| `search_work_items` | `projectId`, `provider`, `query`, `includeClosed` | `WorkItemSummary[]` |
| `get_work_item` | `projectId`, `provider`, `workItemId` | `ImportedWorkItem` |

`provider`: `"azuredevops"` o `"jira"`. `WorkItemsStatus`: `{ configured: { label, webUrl, email: string | null } | null, hasToken, suggestedUrl: string | null }`. `label` es `organización/proyecto` o `sitio/CLAVE`. Se retiran los cinco comandos anteriores.

Errores por campo: los de Azure DevOps no cambian. En Jira, `url`: «Escribe la dirección del proyecto en Jira.» o el error de la dirección; `email`: «Escribe el correo de tu cuenta de Atlassian.» (vacío) o «Escribe un correo válido.» (sin `@`, con espacios, `:` o caracteres de control); `token`: «Escribe un token de API de Atlassian.» si no hay ninguno. El token guardado solo se reutiliza con el mismo sitio y el mismo correo; si cambian, se pide otro.

### 3. Interfaz

- `AzureWorkItems.svelte` → `WorkItems.svelte` con `provider: WorkItemProvider` (`'azuredevops' | 'jira'`), y su test. Los textos de cada proveedor están en un único objeto dentro de `ui/src/lib/workItems.ts`.
- `ProjectView.svelte`: dos botones, `Importar de Azure DevOps` e `Importar de Jira`. Solo un panel abierto a la vez; el botón del abierto dice `Cerrar Azure DevOps` o `Cerrar Jira`. Junto a cada botón conectado, su `label`: `azureDevops.organization/azureDevops.project` o `jira.site/jira.projectKey`. Cambiar de panel lo monta de nuevo (`{#key}`), sin arrastrar estado.
- `WorkItems.svelte` muestra `item.key` en lugar de `#{item.id}`. La cabecera de la conexión muestra `configured.label`.
- Formulario de Jira: `Dirección del proyecto` (ayuda «Por ejemplo, https://equipo.atlassian.net/browse/PROJ»), `Correo de Atlassian` (`type="email"`, prerrelleno con `configured.email`) y `Token de API` (ayuda «Créalo en id.atlassian.com; si lleva permisos, basta con «read:jira-work». Se guarda en el llavero de macOS y nunca llega a los agentes.»). Identificadores: `work-items-url`, `work-items-email`, `work-items-token` y `work-items-query`, sin prefijo de proveedor.
- Buscador de Jira: marcador «Clave (PROJ-12), número, texto del título o enlace».
- El resto (vista previa, confirmación, tipo sugerido y foco) no cambia.

## Risks

- `tenant_info` no está documentado: solo se usa si la dirección del sitio rechaza el token.
- Sin organización real no se puede comprobar la respuesta exacta a un token acotado en la dirección del sitio. Se cubre con cualquier `401` o `AUTHENTICATED_FAILED`.
