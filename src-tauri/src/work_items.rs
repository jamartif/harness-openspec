//! Lectura de tareas y bugs externos para convertirlos en peticiones.
//!
//! Los tokens viven solo en el almacén de secretos: ni `projects.json` ni los
//! errores ni los encargos de los agentes los contienen.

use std::collections::BTreeMap;
use std::sync::Arc;

use harness_work_items::{
    format_as_request, parse_azure_target, parse_jira_url, suggest_azure_from_remote, AzureClient,
    AzureTarget, JiraClient, JiraTarget, KeychainSecretStore, Provider, SecretStore, WorkItem,
    WorkItemError, WorkItemSummary, DEFAULT_AZURE_SERVICE, DEFAULT_JIRA_SERVICE,
};
use harness_workspace::list_remotes;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::error::AppError;
use crate::projects::{Project, ProjectStore};

const CHECK_FIELDS: &str = "Revisa los campos marcados.";
const AZURE_URL_REQUIRED: &str = "Escribe la dirección del proyecto en Azure DevOps.";
const AZURE_TOKEN_REQUIRED: &str = "Escribe un token de acceso personal de lectura.";
const JIRA_URL_REQUIRED: &str = "Escribe la dirección del proyecto en Jira.";
const JIRA_TOKEN_REQUIRED: &str = "Escribe un token de API de Atlassian.";
const EMAIL_REQUIRED: &str = "Escribe el correo de tu cuenta de Atlassian.";
const EMAIL_INVALID: &str = "Escribe un correo válido.";
const TOKEN_INVALID: &str = "El token no puede tener espacios ni caracteres especiales.";

/// Almacén de credenciales de cada proveedor.
#[derive(Clone)]
pub struct SecretStores {
    pub azure_devops: Arc<dyn SecretStore>,
    pub jira: Arc<dyn SecretStore>,
}

impl SecretStores {
    /// Llavero de macOS, con un servicio por proveedor.
    pub fn keychain() -> Self {
        Self {
            azure_devops: Arc::new(KeychainSecretStore::new(DEFAULT_AZURE_SERVICE)),
            jira: Arc::new(KeychainSecretStore::new(DEFAULT_JIRA_SERVICE)),
        }
    }

    fn of(&self, provider: Provider) -> &Arc<dyn SecretStore> {
        match provider {
            Provider::AzureDevOps => &self.azure_devops,
            Provider::Jira => &self.jira,
        }
    }
}

/// Conexión guardada, sin credenciales.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItemsConnection {
    pub label: String,
    pub web_url: String,
    pub email: Option<String>,
}

/// Estado de la conexión de un proyecto con un proveedor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItemsStatus {
    pub configured: Option<WorkItemsConnection>,
    pub has_token: bool,
    pub suggested_url: Option<String>,
}

/// Lo que llega del formulario de conexión.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInput {
    pub url: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
}

/// Tarea leída y el texto con el que se rellena la petición.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedWorkItem {
    pub item: WorkItem,
    pub request_text: String,
}

/// Destino de lectura de un proyecto.
enum Target {
    Azure(AzureTarget),
    Jira(JiraTarget),
}

impl Target {
    fn of(project: &Project, provider: Provider) -> Option<Self> {
        match provider {
            Provider::AzureDevOps => project.azure_devops.clone().map(Self::Azure),
            Provider::Jira => project.jira.clone().map(Self::Jira),
        }
    }

    fn connection(&self) -> WorkItemsConnection {
        match self {
            Self::Azure(target) => WorkItemsConnection {
                label: format!("{}/{}", target.organization, target.project),
                web_url: target.web_url(),
                email: None,
            },
            Self::Jira(target) => WorkItemsConnection {
                label: format!("{}/{}", target.site, target.project_key),
                web_url: target.web_url(),
                email: Some(target.email.clone()),
            },
        }
    }

    /// Comprueba que se puede leer y devuelve el destino con el que ha funcionado.
    async fn verified(self, token: &str) -> Result<Self, WorkItemError> {
        let cancel = CancellationToken::new();
        match self {
            Self::Azure(target) => {
                AzureClient::verify(&target, token, &cancel).await?;
                Ok(Self::Azure(target))
            }
            Self::Jira(target) => JiraClient::connect(&target, token, &cancel)
                .await
                .map(Self::Jira),
        }
    }
}

fn app_error(error: WorkItemError) -> AppError {
    let message = error.to_string();
    match error {
        WorkItemError::InvalidTarget(_) => AppError::invalid_simple(message),
        WorkItemError::NotFound(_) => AppError::not_found(message),
        _ => AppError::other(message),
    }
}

/// El llavero puede tardar si macOS pide permiso: no debe ocupar el hilo de la app.
async fn with_secrets<T, F>(secrets: &Arc<dyn SecretStore>, action: F) -> Result<T, AppError>
where
    T: Send + 'static,
    F: FnOnce(&dyn SecretStore) -> Result<T, WorkItemError> + Send + 'static,
{
    let secrets = Arc::clone(secrets);
    tokio::task::spawn_blocking(move || action(secrets.as_ref()))
        .await
        .map_err(|_| AppError::other("No se pudo usar el llavero de macOS."))?
        .map_err(app_error)
}

async fn read_token(
    secrets: &Arc<dyn SecretStore>,
    project_id: &str,
) -> Result<Option<String>, AppError> {
    let account = project_id.to_owned();
    let token = with_secrets(secrets, move |store| store.get(&account)).await?;
    Ok(token.filter(|token| !token.is_empty()))
}

async fn forget_token(secrets: &Arc<dyn SecretStore>, project_id: &str) -> Result<(), AppError> {
    let account = project_id.to_owned();
    with_secrets(secrets, move |store| store.delete(&account)).await
}

async fn store_token(
    secrets: &Arc<dyn SecretStore>,
    project_id: &str,
    token: &str,
) -> Result<(), AppError> {
    let account = project_id.to_owned();
    let token = token.to_owned();
    with_secrets(secrets, move |store| store.set(&account, &token)).await
}

async fn suggested_url(project: &Project) -> Option<String> {
    list_remotes(&project.config.repo)
        .await
        .iter()
        .find_map(|remote| suggest_azure_from_remote(&remote.url))
        .map(|target| target.web_url())
}

pub(crate) async fn status(
    projects: &ProjectStore,
    secrets: &SecretStores,
    project_id: &str,
    provider: Provider,
) -> Result<WorkItemsStatus, AppError> {
    let project = projects.get(project_id)?;
    let Some(target) = Target::of(&project, provider) else {
        return Ok(WorkItemsStatus {
            configured: None,
            has_token: false,
            suggested_url: match provider {
                Provider::AzureDevOps => suggested_url(&project).await,
                Provider::Jira => None,
            },
        });
    };
    Ok(WorkItemsStatus {
        configured: Some(target.connection()),
        has_token: read_token(secrets.of(provider), project_id)
            .await?
            .is_some(),
        suggested_url: None,
    })
}

/// Valida la dirección de Azure DevOps. El segundo valor dice si sirve el token guardado.
fn azure_form(
    project: &Project,
    input: &ConnectionInput,
    fields: &mut BTreeMap<String, String>,
) -> (Option<Target>, bool) {
    if input.url.trim().is_empty() {
        fields.insert("url".to_owned(), AZURE_URL_REQUIRED.to_owned());
        return (None, true);
    }
    match parse_azure_target(&input.url) {
        Ok(mut target) => {
            if let Some(current) = &project.azure_devops {
                if current.organization == target.organization && current.project == target.project
                {
                    target.base_url = current.base_url.clone();
                }
            }
            (Some(Target::Azure(target)), true)
        }
        Err(err) => {
            fields.insert("url".to_owned(), err.to_string());
            (None, true)
        }
    }
}

/// Valida la dirección y el correo de Jira. El token es de una cuenta y de un
/// sitio: si cambia alguno, el guardado no se envía.
fn jira_form(
    project: &Project,
    input: &ConnectionInput,
    fields: &mut BTreeMap<String, String>,
) -> (Option<Target>, bool) {
    let mut address = None;
    if input.url.trim().is_empty() {
        fields.insert("url".to_owned(), JIRA_URL_REQUIRED.to_owned());
    } else {
        match parse_jira_url(&input.url) {
            Ok(parsed) => address = Some(parsed),
            Err(err) => {
                fields.insert("url".to_owned(), err.to_string());
            }
        }
    }
    let email = input.email.as_deref().unwrap_or("").trim();
    if email.is_empty() {
        fields.insert("email".to_owned(), EMAIL_REQUIRED.to_owned());
    } else if !valid_email(email) {
        fields.insert("email".to_owned(), EMAIL_INVALID.to_owned());
    }
    let current = project.jira.as_ref();
    let Some((site, project_key)) = address else {
        return (None, current.is_some_and(|current| current.email == email));
    };
    let same_account =
        current.is_some_and(|current| current.site == site && current.email == email);
    let base_url = current
        .filter(|current| current.site == site)
        .and_then(|current| current.base_url.clone());
    let target = JiraTarget {
        site,
        project_key,
        email: email.to_owned(),
        cloud_id: None,
        base_url,
    };
    (Some(Target::Jira(target)), same_account)
}

fn valid_email(email: &str) -> bool {
    // En la cabecera Basic, los dos puntos separan el correo del token.
    let clean = !email
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == ':');
    clean
        && email
            .split_once('@')
            .is_some_and(|(user, host)| !user.is_empty() && !host.is_empty())
}

pub(crate) async fn connect(
    projects: &ProjectStore,
    secrets: &SecretStores,
    project_id: &str,
    provider: Provider,
    input: &ConnectionInput,
) -> Result<WorkItemsStatus, AppError> {
    let project = projects.get(project_id)?;
    let store = secrets.of(provider);
    let mut fields = BTreeMap::new();
    let (target, reusable) = match provider {
        Provider::AzureDevOps => azure_form(&project, input, &mut fields),
        Provider::Jira => jira_form(&project, input, &mut fields),
    };

    let typed = input
        .token
        .as_deref()
        .map(str::trim)
        .filter(|token| !token.is_empty());
    if typed.is_some_and(|token| !token.chars().all(|c| c.is_ascii_graphic())) {
        fields.insert("token".to_owned(), TOKEN_INVALID.to_owned());
    }
    let previous = read_token(store, project_id).await?;
    let effective = typed
        .map(str::to_owned)
        .or_else(|| previous.clone().filter(|_| reusable));
    if effective.is_none() {
        let message = match provider {
            Provider::AzureDevOps => AZURE_TOKEN_REQUIRED,
            Provider::Jira => JIRA_TOKEN_REQUIRED,
        };
        fields.insert("token".to_owned(), message.to_owned());
    }
    let (Some(target), Some(effective), true) = (target, effective, fields.is_empty()) else {
        return Err(AppError::invalid(CHECK_FIELDS, fields));
    };

    let target = target.verified(&effective).await.map_err(app_error)?;

    if typed.is_some() {
        store_token(store, project_id, &effective).await?;
    }
    let saved = projects.modify(project_id, |project| {
        match target {
            Target::Azure(target) => project.azure_devops = Some(target),
            Target::Jira(target) => project.jira = Some(target),
        }
        Ok(())
    });
    if let Err(err) = saved {
        // Sin conexión guardada no debe quedar un token que nadie vaya a borrar.
        if typed.is_some() {
            let _ = match &previous {
                Some(previous) => store_token(store, project_id, previous).await,
                None => forget_token(store, project_id).await,
            };
        }
        return Err(err);
    }
    status(projects, secrets, project_id, provider).await
}

pub(crate) async fn disconnect(
    projects: &ProjectStore,
    secrets: &SecretStores,
    project_id: &str,
    provider: Provider,
) -> Result<WorkItemsStatus, AppError> {
    projects.get(project_id)?;
    // Primero el token: si el llavero falla, la conexión sigue visible para reintentarlo.
    forget_token(secrets.of(provider), project_id).await?;
    projects.modify(project_id, |project| {
        match provider {
            Provider::AzureDevOps => project.azure_devops = None,
            Provider::Jira => project.jira = None,
        }
        Ok(())
    })?;
    status(projects, secrets, project_id, provider).await
}

/// Borra los tokens de un proyecto que ya se ha quitado de la lista.
pub(crate) async fn forget_project(secrets: &SecretStores, project: &Project) {
    for provider in [Provider::AzureDevOps, Provider::Jira] {
        if Target::of(project, provider).is_some() {
            let _ = forget_token(secrets.of(provider), &project.id).await;
        }
    }
}

async fn connection(
    projects: &ProjectStore,
    secrets: &SecretStores,
    project_id: &str,
    provider: Provider,
) -> Result<(Target, String), AppError> {
    let name = provider.label();
    let target = Target::of(&projects.get(project_id)?, provider).ok_or_else(|| {
        AppError::invalid_simple(format!("Este proyecto no está conectado a {name}."))
    })?;
    let token = read_token(secrets.of(provider), project_id)
        .await?
        .ok_or_else(|| {
            AppError::invalid_simple(format!(
                "No se encontró el token de {name} en el llavero. Vuelve a conectar el proyecto."
            ))
        })?;
    Ok((target, token))
}

pub(crate) async fn search(
    projects: &ProjectStore,
    secrets: &SecretStores,
    project_id: &str,
    provider: Provider,
    query: &str,
    include_closed: bool,
) -> Result<Vec<WorkItemSummary>, AppError> {
    let (target, token) = connection(projects, secrets, project_id, provider).await?;
    let cancel = CancellationToken::new();
    match target {
        Target::Azure(target) => {
            AzureClient::search(&target, &token, query, include_closed, &cancel).await
        }
        Target::Jira(target) => {
            JiraClient::search(&target, &token, query, include_closed, &cancel).await
        }
    }
    .map_err(app_error)
}

pub(crate) async fn read(
    projects: &ProjectStore,
    secrets: &SecretStores,
    project_id: &str,
    provider: Provider,
    work_item_id: u64,
) -> Result<ImportedWorkItem, AppError> {
    let (target, token) = connection(projects, secrets, project_id, provider).await?;
    let cancel = CancellationToken::new();
    let item = match target {
        Target::Azure(target) => {
            AzureClient::get_item(&target, &token, work_item_id, &cancel).await
        }
        Target::Jira(target) => {
            JiraClient::get_item(&target, &token, &work_item_id.to_string(), &cancel).await
        }
    }
    .map_err(app_error)?;
    let request_text = format_as_request(&item);
    Ok(ImportedWorkItem { item, request_text })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use harness_work_items::SuggestedKind;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::commands;
    use crate::error::ErrorCode;
    use crate::test_support::{git_ok, TestEnv};

    const TOKEN: &str = "token-de-prueba-123";
    const AZURE: Provider = Provider::AzureDevOps;
    const JIRA: Provider = Provider::Jira;
    const EMAIL: &str = "ada@example.com";

    fn form(url: &str, email: Option<&str>, token: Option<&str>) -> ConnectionInput {
        ConnectionInput {
            url: url.to_owned(),
            email: email.map(str::to_owned),
            token: token.map(str::to_owned),
        }
    }

    /// Servidor mínimo: acepta solo `TOKEN` y conoce la tarea 42.
    async fn server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut data = Vec::new();
                    let mut chunk = [0u8; 4096];
                    loop {
                        let Ok(read) = stream.read(&mut chunk).await else {
                            return;
                        };
                        data.extend_from_slice(&chunk[..read]);
                        let text = String::from_utf8_lossy(&data).to_string();
                        let done = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                            let length = head
                                .lines()
                                .find_map(|line| {
                                    line.to_ascii_lowercase()
                                        .strip_prefix("content-length:")
                                        .and_then(|value| value.trim().parse::<usize>().ok())
                                })
                                .unwrap_or(0);
                            body.len() >= length
                        });
                        if done || read == 0 {
                            break;
                        }
                    }
                    let text = String::from_utf8_lossy(&data).to_string();
                    if let Some((status, body)) = jira_reply(&text) {
                        let body = body.to_string();
                        let response = format!(
                            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(response.as_bytes()).await;
                        let _ = stream.shutdown().await;
                        return;
                    }
                    // Basic de «:token-de-prueba-123».
                    let (status, body) = if !text.contains("Basic OnRva2VuLWRlLXBydWViYS0xMjM=") {
                        ("401 Unauthorized", json!({}))
                    } else if text.contains("/wiql?") {
                        ("200 OK", json!({"workItems": [{"id": 42}]}))
                    } else if text.contains("/workitems/42?") || text.contains("ids=42") {
                        let item = json!({"id": 42, "fields": {
                            "System.Title": "Falla al guardar",
                            "System.WorkItemType": "Bug",
                            "System.State": "Active",
                            "System.Description": "<div>No guarda</div>",
                        }});
                        if text.contains("ids=42") {
                            ("200 OK", json!({"value": [item]}))
                        } else {
                            ("200 OK", item)
                        }
                    } else {
                        ("404 Not Found", json!({}))
                    };
                    let body = body.to_string();
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        base
    }

    /// Jira que solo acepta un token acotado, a través de `/ex/jira/nube-1`.
    fn jira_reply(text: &str) -> Option<(&'static str, serde_json::Value)> {
        if text.contains("/_edge/tenant_info") {
            return Some(("200 OK", json!({"cloudId": "nube-1"})));
        }
        if !text.contains("/rest/api/3/") {
            return None;
        }
        // Basic de «ada@example.com:token-de-prueba-123».
        let known = text.contains("Basic YWRhQGV4YW1wbGUuY29tOnRva2VuLWRlLXBydWViYS0xMjM=");
        if !known || !text.contains("/ex/jira/nube-1/") {
            return Some(("401 Unauthorized", json!({})));
        }
        let issue = json!({"id": "1012", "key": "PROJ-12", "fields": {
            "summary": "Falla al guardar",
            "issuetype": {"name": "Error"},
            "status": {"name": "Por hacer"},
        }, "renderedFields": {"description": "<p>No guarda</p>"}, "names": {}});
        Some(if text.contains("/project/PROJ") {
            ("200 OK", json!({"key": "PROJ"}))
        } else if text.contains("/search/jql") {
            ("200 OK", json!({"issues": [issue]}))
        } else if text.contains("/issue/1012") {
            ("200 OK", issue)
        } else {
            ("404 Not Found", json!({}))
        })
    }

    #[tokio::test]
    async fn jira_conecta_con_token_acotado_e_importa() {
        let env = TestEnv::new();
        let id = project(&env, "http://127.0.0.1:9").await;
        let base = server().await;
        env.manager
            .projects()
            .modify(&id, |project| {
                project.jira = Some(JiraTarget {
                    site: "equipo".to_owned(),
                    project_key: "OTRO".to_owned(),
                    email: "otra@example.com".to_owned(),
                    cloud_id: None,
                    base_url: Some(base),
                });
                Ok(())
            })
            .unwrap();
        env.secrets.set(&id, "azure-intacto").unwrap();
        env.jira_secrets.set(&id, "token-de-otra-cuenta").unwrap();
        let url = "https://equipo.atlassian.net/browse/PROJ-12";

        // El token guardado es de otra cuenta: no se reutiliza.
        let err =
            commands::connect_work_items(&env.manager, &id, JIRA, form(url, Some(EMAIL), None))
                .await
                .unwrap_err();
        assert_eq!(err.fields.unwrap()["token"], JIRA_TOKEN_REQUIRED);

        let status = commands::connect_work_items(
            &env.manager,
            &id,
            JIRA,
            form(url, Some(" ada@example.com "), Some(TOKEN)),
        )
        .await
        .unwrap();
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            json!({
                "configured": {
                    "label": "equipo/PROJ",
                    "webUrl": "https://equipo.atlassian.net/browse/PROJ",
                    "email": EMAIL,
                },
                "hasToken": true,
                "suggestedUrl": null,
            })
        );
        let saved = env.manager.projects().get(&id).unwrap();
        assert_eq!(saved.jira.unwrap().cloud_id.as_deref(), Some("nube-1"));
        assert!(!stored_json(&env).contains(TOKEN));

        // Guardar la configuración del proyecto conserva la conexión.
        let mut edited = env.manager.projects().get(&id).unwrap();
        edited.jira = None;
        let edited = commands::update_project(&env.manager, edited)
            .await
            .unwrap();
        assert!(edited.jira.is_some());

        let found = commands::search_work_items(&env.manager, &id, JIRA, "guardar", false)
            .await
            .unwrap();
        assert_eq!(found[0].key, "PROJ-12");
        let imported = commands::get_work_item(&env.manager, &id, JIRA, found[0].id)
            .await
            .unwrap();
        assert_eq!(imported.item.suggested_kind, SuggestedKind::Bug);
        assert_eq!(
            imported.request_text,
            "PROJ-12 (Error): Falla al guardar\n\nNo guarda\n\nReferencia en Jira: https://equipo.atlassian.net/browse/PROJ-12"
        );

        let status = commands::disconnect_work_items(&env.manager, &id, JIRA)
            .await
            .unwrap();
        assert_eq!(status.configured, None);
        assert_eq!(env.jira_secrets.get(&id).unwrap(), None);
        assert_eq!(
            env.secrets.get(&id).unwrap().as_deref(),
            Some("azure-intacto")
        );
        assert!(env
            .manager
            .projects()
            .get(&id)
            .unwrap()
            .azure_devops
            .is_some());
    }

    #[tokio::test]
    async fn jira_valida_los_campos() {
        let env = TestEnv::new();
        let id = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap()
            .project
            .id;
        let err = commands::connect_work_items(&env.manager, &id, JIRA, form("", None, None))
            .await
            .unwrap_err();
        let fields = err.fields.unwrap();
        assert_eq!(fields["url"], JIRA_URL_REQUIRED);
        assert_eq!(fields["email"], EMAIL_REQUIRED);
        assert_eq!(fields["token"], JIRA_TOKEN_REQUIRED);
        for email in [
            "ada",
            "@example.com",
            "ada@",
            "a:b@example.com",
            "a b@example.com",
        ] {
            let err = commands::connect_work_items(
                &env.manager,
                &id,
                JIRA,
                form(
                    "https://evil.example/browse/PROJ",
                    Some(email),
                    Some("con espacio"),
                ),
            )
            .await
            .unwrap_err();
            let fields = err.fields.unwrap();
            assert!(fields["url"].contains("atlassian.net"));
            assert_eq!(fields["email"], EMAIL_INVALID, "{email}");
            assert_eq!(fields["token"], TOKEN_INVALID);
        }
    }

    /// Proyecto que apunta al servidor local, todavía sin token.
    async fn project(env: &TestEnv, base: &str) -> String {
        let id = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap()
            .project
            .id;
        env.manager
            .projects()
            .modify(&id, |project| {
                project.azure_devops =
                    Some(AzureTarget::with_loopback_base_url("org", "proj", base));
                Ok(())
            })
            .unwrap();
        id
    }

    fn stored_json(env: &TestEnv) -> String {
        fs::read_to_string(env.manager.projects().path()).unwrap()
    }

    #[tokio::test]
    async fn conecta_busca_importa_y_desconecta_sin_escribir_el_token() {
        let env = TestEnv::new();
        let id = project(&env, &server().await).await;

        let status = commands::work_items_status(&env.manager, &id, AZURE)
            .await
            .unwrap();
        assert!(!status.has_token);

        let status = commands::connect_work_items(
            &env.manager,
            &id,
            AZURE,
            form(
                "https://dev.azure.com/org/proj/_workitems",
                None,
                Some(&format!(" {TOKEN}\n")),
            ),
        )
        .await
        .unwrap();
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            json!({
                "configured": {
                    "label": "org/proj",
                    "webUrl": "https://dev.azure.com/org/proj",
                    "email": null,
                },
                "hasToken": true,
                "suggestedUrl": null,
            })
        );
        assert_eq!(env.secrets.get(&id).unwrap().as_deref(), Some(TOKEN));
        assert!(stored_json(&env).contains("azureDevops"));
        assert!(!stored_json(&env).contains(TOKEN));

        // Guardar la configuración del proyecto no pierde la conexión.
        let mut edited = env.manager.projects().get(&id).unwrap();
        edited.azure_devops = None;
        edited.name = "Otro nombre".to_owned();
        let edited = commands::update_project(&env.manager, edited)
            .await
            .unwrap();
        assert!(edited.azure_devops.is_some());

        // Sin escribir otro token se conserva el guardado.
        commands::connect_work_items(&env.manager, &id, AZURE, form("org/proj", None, None))
            .await
            .unwrap();

        let found = commands::search_work_items(&env.manager, &id, AZURE, "", false)
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, 42);

        let imported = commands::get_work_item(&env.manager, &id, AZURE, 42)
            .await
            .unwrap();
        assert_eq!(imported.item.suggested_kind, SuggestedKind::Bug);
        assert_eq!(
            imported.request_text,
            "#42 (Bug): Falla al guardar\n\nNo guarda\n\nReferencia en Azure DevOps: https://dev.azure.com/org/proj/_workitems/edit/42"
        );
        let err = commands::get_work_item(&env.manager, &id, AZURE, 7)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);

        let status = commands::disconnect_work_items(&env.manager, &id, AZURE)
            .await
            .unwrap();
        assert_eq!(status.configured, None);
        assert_eq!(env.secrets.get(&id).unwrap(), None);
        assert!(!stored_json(&env).contains("azureDevops"));
        let err = commands::search_work_items(&env.manager, &id, AZURE, "", false)
            .await
            .unwrap_err();
        assert_eq!(
            err.message,
            "Este proyecto no está conectado a Azure DevOps."
        );
    }

    #[tokio::test]
    async fn un_token_rechazado_no_cambia_nada() {
        let env = TestEnv::new();
        let id = project(&env, &server().await).await;
        env.secrets.set(&id, TOKEN).unwrap();
        let before = stored_json(&env);

        let err = commands::connect_work_items(
            &env.manager,
            &id,
            AZURE,
            form("org/proj", None, Some("token-malo")),
        )
        .await
        .unwrap_err();
        assert!(err.message.contains("rechazó el token"), "{}", err.message);
        assert!(!err.message.contains("token-malo"));
        assert_eq!(env.secrets.get(&id).unwrap().as_deref(), Some(TOKEN));
        assert_eq!(stored_json(&env), before);
    }

    #[tokio::test]
    async fn valida_los_campos_antes_de_conectar() {
        let env = TestEnv::new();
        let id = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap()
            .project
            .id;
        let err = commands::connect_work_items(&env.manager, &id, AZURE, form(" ", None, None))
            .await
            .unwrap_err();
        let fields = err.fields.unwrap();
        assert_eq!(fields["url"], AZURE_URL_REQUIRED);
        assert_eq!(fields["token"], AZURE_TOKEN_REQUIRED);

        let err = commands::connect_work_items(
            &env.manager,
            &id,
            AZURE,
            form("https://evil.example/org/proj", None, Some("con espacio")),
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        let fields = err.fields.unwrap();
        assert!(fields["url"].contains("dev.azure.com"));
        assert_eq!(fields["token"], TOKEN_INVALID);
        assert_eq!(env.secrets.get(&id).unwrap(), None);
    }

    #[tokio::test]
    async fn sugiere_la_conexion_desde_el_remoto() {
        let env = TestEnv::new();
        git_ok(
            &env.repo,
            &[
                "remote",
                "add",
                "origin",
                "https://alguien:clave@dev.azure.com/org/Mi%20Proy/_git/repo",
            ],
        );
        let id = commands::add_project(&env.manager, env.repo.to_str().unwrap())
            .await
            .unwrap()
            .project
            .id;
        let status = commands::work_items_status(&env.manager, &id, AZURE)
            .await
            .unwrap();
        assert_eq!(status.configured, None);
        assert_eq!(
            status.suggested_url.as_deref(),
            Some("https://dev.azure.com/org/Mi%20Proy")
        );
    }

    #[tokio::test]
    async fn quitar_el_proyecto_borra_el_token() {
        let env = TestEnv::new();
        let id = project(&env, "http://127.0.0.1:9").await;
        env.manager
            .projects()
            .modify(&id, |project| {
                project.jira = Some(JiraTarget {
                    site: "equipo".to_owned(),
                    project_key: "PROJ".to_owned(),
                    email: EMAIL.to_owned(),
                    cloud_id: None,
                    base_url: None,
                });
                Ok(())
            })
            .unwrap();
        env.secrets.set(&id, TOKEN).unwrap();
        env.jira_secrets.set(&id, TOKEN).unwrap();
        commands::remove_project(&env.manager, &id).await.unwrap();
        assert_eq!(env.secrets.get(&id).unwrap(), None);
        assert_eq!(env.jira_secrets.get(&id).unwrap(), None);
    }
}
