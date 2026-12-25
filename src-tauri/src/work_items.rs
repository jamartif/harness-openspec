//! Lectura de tareas y bugs externos para convertirlos en peticiones.
//!
//! El token vive solo en el almacén de secretos: ni `projects.json` ni los
//! errores ni los encargos de los agentes lo contienen.

use std::collections::BTreeMap;
use std::sync::Arc;

use harness_work_items::{
    format_as_request, parse_azure_target, suggest_azure_from_remote, AzureClient, AzureTarget,
    SecretStore, WorkItem, WorkItemError, WorkItemSummary,
};
use harness_workspace::list_remotes;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::error::AppError;
use crate::projects::{Project, ProjectStore};

const CHECK_FIELDS: &str = "Revisa los campos marcados.";
const URL_REQUIRED: &str = "Escribe la dirección del proyecto en Azure DevOps.";
const TOKEN_REQUIRED: &str = "Escribe un token de acceso personal de lectura.";
const TOKEN_INVALID: &str = "El token no puede tener espacios ni caracteres especiales.";
const NOT_CONNECTED: &str = "Este proyecto no está conectado a Azure DevOps.";
const TOKEN_MISSING: &str =
    "No se encontró el token de Azure DevOps en el llavero. Vuelve a conectar el proyecto.";

/// Conexión guardada, sin credenciales.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AzureConnectionInfo {
    pub organization: String,
    pub project: String,
    pub web_url: String,
}

/// Estado de la conexión de un proyecto con Azure DevOps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AzureDevOpsStatus {
    pub configured: Option<AzureConnectionInfo>,
    pub has_token: bool,
    pub suggested_url: Option<String>,
}

/// Tarea leída y el texto con el que se rellena la petición.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedWorkItem {
    pub item: WorkItem,
    pub request_text: String,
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

pub(crate) async fn forget_token(
    secrets: &Arc<dyn SecretStore>,
    project_id: &str,
) -> Result<(), AppError> {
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
    secrets: &Arc<dyn SecretStore>,
    project_id: &str,
) -> Result<AzureDevOpsStatus, AppError> {
    let project = projects.get(project_id)?;
    let Some(target) = &project.azure_devops else {
        return Ok(AzureDevOpsStatus {
            configured: None,
            has_token: false,
            suggested_url: suggested_url(&project).await,
        });
    };
    Ok(AzureDevOpsStatus {
        configured: Some(AzureConnectionInfo {
            organization: target.organization.clone(),
            project: target.project.clone(),
            web_url: target.web_url(),
        }),
        has_token: read_token(secrets, project_id).await?.is_some(),
        suggested_url: None,
    })
}

pub(crate) async fn save(
    projects: &ProjectStore,
    secrets: &Arc<dyn SecretStore>,
    project_id: &str,
    url: &str,
    token: Option<&str>,
) -> Result<AzureDevOpsStatus, AppError> {
    let project = projects.get(project_id)?;
    let mut fields = BTreeMap::new();

    let mut target = None;
    if url.trim().is_empty() {
        fields.insert("url".to_owned(), URL_REQUIRED.to_owned());
    } else {
        match parse_azure_target(url) {
            Ok(parsed) => target = Some(parsed),
            Err(err) => {
                fields.insert("url".to_owned(), err.to_string());
            }
        }
    }

    let typed = token.map(str::trim).filter(|token| !token.is_empty());
    if typed.is_some_and(|token| !token.chars().all(|c| c.is_ascii_graphic())) {
        fields.insert("token".to_owned(), TOKEN_INVALID.to_owned());
    }
    let previous = read_token(secrets, project_id).await?;
    let effective = typed.map(str::to_owned).or_else(|| previous.clone());
    if effective.is_none() {
        fields.insert("token".to_owned(), TOKEN_REQUIRED.to_owned());
    }
    let (Some(mut target), Some(effective), true) = (target, effective, fields.is_empty()) else {
        return Err(AppError::invalid(CHECK_FIELDS, fields));
    };
    if let Some(current) = &project.azure_devops {
        if same_project(current, &target) {
            target.base_url = current.base_url.clone();
        }
    }

    AzureClient::verify(&target, &effective, &CancellationToken::new())
        .await
        .map_err(app_error)?;

    if typed.is_some() {
        store_token(secrets, project_id, &effective).await?;
    }
    let saved = projects.modify(project_id, |project| {
        project.azure_devops = Some(target);
        Ok(())
    });
    if let Err(err) = saved {
        // Sin conexión guardada no debe quedar un token que nadie vaya a borrar.
        if typed.is_some() {
            let _ = match &previous {
                Some(previous) => store_token(secrets, project_id, previous).await,
                None => forget_token(secrets, project_id).await,
            };
        }
        return Err(err);
    }
    status(projects, secrets, project_id).await
}

fn same_project(left: &AzureTarget, right: &AzureTarget) -> bool {
    left.organization == right.organization && left.project == right.project
}

pub(crate) async fn disconnect(
    projects: &ProjectStore,
    secrets: &Arc<dyn SecretStore>,
    project_id: &str,
) -> Result<AzureDevOpsStatus, AppError> {
    projects.get(project_id)?;
    // Primero el token: si el llavero falla, la conexión sigue visible para reintentarlo.
    forget_token(secrets, project_id).await?;
    projects.modify(project_id, |project| {
        project.azure_devops = None;
        Ok(())
    })?;
    status(projects, secrets, project_id).await
}

async fn connection(
    projects: &ProjectStore,
    secrets: &Arc<dyn SecretStore>,
    project_id: &str,
) -> Result<(AzureTarget, String), AppError> {
    let target = projects
        .get(project_id)?
        .azure_devops
        .ok_or_else(|| AppError::invalid_simple(NOT_CONNECTED))?;
    let token = read_token(secrets, project_id)
        .await?
        .ok_or_else(|| AppError::invalid_simple(TOKEN_MISSING))?;
    Ok((target, token))
}

pub(crate) async fn search(
    projects: &ProjectStore,
    secrets: &Arc<dyn SecretStore>,
    project_id: &str,
    query: &str,
    include_closed: bool,
) -> Result<Vec<WorkItemSummary>, AppError> {
    let (target, token) = connection(projects, secrets, project_id).await?;
    AzureClient::search(
        &target,
        &token,
        query,
        include_closed,
        &CancellationToken::new(),
    )
    .await
    .map_err(app_error)
}

pub(crate) async fn read(
    projects: &ProjectStore,
    secrets: &Arc<dyn SecretStore>,
    project_id: &str,
    work_item_id: u64,
) -> Result<ImportedWorkItem, AppError> {
    let (target, token) = connection(projects, secrets, project_id).await?;
    let item = AzureClient::get_item(&target, &token, work_item_id, &CancellationToken::new())
        .await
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

        let status = commands::azure_devops_status(&env.manager, &id)
            .await
            .unwrap();
        assert!(!status.has_token);

        let status = commands::save_azure_devops(
            &env.manager,
            &id,
            "https://dev.azure.com/org/proj/_workitems",
            Some(&format!(" {TOKEN}\n")),
        )
        .await
        .unwrap();
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            json!({
                "configured": {
                    "organization": "org",
                    "project": "proj",
                    "webUrl": "https://dev.azure.com/org/proj",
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
        commands::save_azure_devops(&env.manager, &id, "org/proj", None)
            .await
            .unwrap();

        let found = commands::search_azure_work_items(&env.manager, &id, "", false)
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, 42);

        let imported = commands::get_azure_work_item(&env.manager, &id, 42)
            .await
            .unwrap();
        assert_eq!(imported.item.suggested_kind, SuggestedKind::Bug);
        assert_eq!(
            imported.request_text,
            "#42 (Bug): Falla al guardar\n\nNo guarda\n\nReferencia en Azure DevOps: https://dev.azure.com/org/proj/_workitems/edit/42"
        );
        let err = commands::get_azure_work_item(&env.manager, &id, 7)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);

        let status = commands::disconnect_azure_devops(&env.manager, &id)
            .await
            .unwrap();
        assert_eq!(status.configured, None);
        assert_eq!(env.secrets.get(&id).unwrap(), None);
        assert!(!stored_json(&env).contains("azureDevops"));
        let err = commands::search_azure_work_items(&env.manager, &id, "", false)
            .await
            .unwrap_err();
        assert_eq!(err.message, NOT_CONNECTED);
    }

    #[tokio::test]
    async fn un_token_rechazado_no_cambia_nada() {
        let env = TestEnv::new();
        let id = project(&env, &server().await).await;
        env.secrets.set(&id, TOKEN).unwrap();
        let before = stored_json(&env);

        let err = commands::save_azure_devops(&env.manager, &id, "org/proj", Some("token-malo"))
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
        let err = commands::save_azure_devops(&env.manager, &id, " ", None)
            .await
            .unwrap_err();
        let fields = err.fields.unwrap();
        assert_eq!(fields["url"], URL_REQUIRED);
        assert_eq!(fields["token"], TOKEN_REQUIRED);

        let err = commands::save_azure_devops(
            &env.manager,
            &id,
            "https://evil.example/org/proj",
            Some("con espacio"),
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
        let status = commands::azure_devops_status(&env.manager, &id)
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
        env.secrets.set(&id, TOKEN).unwrap();
        commands::remove_project(&env.manager, &id).await.unwrap();
        assert_eq!(env.secrets.get(&id).unwrap(), None);
    }
}
