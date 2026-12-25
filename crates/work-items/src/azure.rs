//! Direcciones, remotos y cliente REST 7.1 de Azure DevOps (solo lectura).

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use harness_runner::{filtered_env, run, Ending, ProcessSpec};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::html::html_to_text;
use crate::model::{
    suggested_kind_for_type, Provider, WorkItem, WorkItemAttachment, WorkItemError, WorkItemLink,
    WorkItemSummary,
};

const CURL: &str = "/usr/bin/curl";
const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const INVALID_TARGET_MESSAGE: &str =
    "Usa una dirección de Azure DevOps, como https://dev.azure.com/organizacion/proyecto.";
const UNAUTHORIZED_MESSAGE: &str =
    "Azure DevOps rechazó el token (caducado o no válido). Usa un token con permiso de lectura «Work Items (Read)».";
const FORBIDDEN_MESSAGE: &str =
    "El token no tiene permiso para leer tareas en este proyecto (necesita «Work Items: Read»).";
const PROJECT_NOT_FOUND_MESSAGE: &str =
    "No se encontró la organización o el proyecto en Azure DevOps.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AzureTarget {
    pub organization: String,
    pub project: String,
    /// `None`: `https://dev.azure.com`. Solo en tests locales se admite `http://127.0.0.1:<puerto>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

impl AzureTarget {
    pub fn web_url(&self) -> String {
        format!(
            "https://dev.azure.com/{}/{}",
            encode_segment(&self.organization),
            encode_segment(&self.project)
        )
    }

    /// Constructor para tests contra un servidor local.
    pub fn with_loopback_base_url(
        organization: impl Into<String>,
        project: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Self {
        Self {
            organization: organization.into(),
            project: project.into(),
            base_url: Some(base_url.into().trim_end_matches('/').to_owned()),
        }
    }

    /// Raíz de la API. `base_url` viene de un archivo editable, así que solo se
    /// admite el propio equipo: el token no puede salir hacia otro servidor.
    fn root(&self) -> Result<String, WorkItemError> {
        let Some(base) = self.base_url.as_deref() else {
            return Ok("https://dev.azure.com".to_owned());
        };
        let url = Url::parse(base).map_err(|_| invalid_target())?;
        let loopback = url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none();
        if !loopback {
            return Err(invalid_target());
        }
        Ok(url.as_str().trim_end_matches('/').to_owned())
    }

    fn project_root(&self) -> Result<String, WorkItemError> {
        Ok(format!(
            "{}/{}/{}",
            self.root()?,
            encode_segment(&self.organization),
            encode_segment(&self.project)
        ))
    }
}

fn invalid_target() -> WorkItemError {
    WorkItemError::InvalidTarget(INVALID_TARGET_MESSAGE.to_owned())
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn encode_segment(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            output.push(byte as char);
        } else {
            output.push('%');
            output.push(HEX[(byte >> 4) as usize] as char);
            output.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    output
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(raw: &str) -> Result<String, WorkItemError> {
    let bytes = raw.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                output.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(output).map_err(|_| invalid_target())
}

fn decode_segment(raw: &str) -> Result<String, WorkItemError> {
    let decoded = percent_decode(raw)?;
    if decoded.is_empty()
        || decoded == "."
        || decoded == ".."
        || decoded.contains('/')
        || decoded.contains('\\')
        || decoded.chars().any(char::is_control)
    {
        return Err(invalid_target());
    }
    Ok(decoded)
}

fn validate_raw_segment(raw: &str) -> Result<(), WorkItemError> {
    if raw.is_empty() || raw == "." || raw == ".." {
        return Err(invalid_target());
    }
    decode_segment(raw).map(|_| ())
}

/// Interpreta una dirección de proyecto de Azure DevOps.
pub fn parse_azure_target(input: &str) -> Result<AzureTarget, WorkItemError> {
    // Los nombres de proyecto pueden llevar espacios.
    let input = input.trim().replace(' ', "%20");
    let input = input.as_str();
    if input.is_empty()
        || input.contains('?')
        || input.contains('#')
        || input.contains('\\')
        || input
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(invalid_target());
    }

    if input.contains("://") {
        if let Some(credentials) = input.split("://").nth(1) {
            let authority = credentials.split('/').next().unwrap_or(credentials);
            if authority.contains('@') {
                return Err(invalid_target());
            }
        }
        let scheme_end = input.find("://").map(|index| index + 3).unwrap_or(0);
        let after_scheme = &input[scheme_end..];
        let raw_path = after_scheme
            .find('/')
            .map(|index| &after_scheme[index..])
            .unwrap_or("");
        let raw_path_trimmed = raw_path.trim_matches('/');
        if raw_path_trimmed.is_empty() {
            return Err(invalid_target());
        }
        let raw_segments: Vec<&str> = raw_path_trimmed.split('/').collect();
        for segment in &raw_segments {
            validate_raw_segment(segment)?;
        }

        let url = Url::parse(input).map_err(|_| invalid_target())?;
        if url.scheme() != "https"
            || url.port().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(invalid_target());
        }
        let host = url
            .host_str()
            .ok_or_else(invalid_target)?
            .to_ascii_lowercase();
        let segments: Vec<&str> = raw_segments;

        if host == "dev.azure.com" {
            if segments.len() < 2 {
                return Err(invalid_target());
            }
            return Ok(AzureTarget {
                organization: decode_segment(segments[0])?,
                project: decode_segment(segments[1])?,
                base_url: None,
            });
        }

        if let Some(organization_raw) = host.strip_suffix(".visualstudio.com") {
            if organization_raw.is_empty() || organization_raw.contains('.') {
                return Err(invalid_target());
            }
            let mut index = 0usize;
            if segments[0].eq_ignore_ascii_case("DefaultCollection") {
                index = 1;
            }
            if segments.len() <= index {
                return Err(invalid_target());
            }
            return Ok(AzureTarget {
                organization: decode_segment(organization_raw)?,
                project: decode_segment(segments[index])?,
                base_url: None,
            });
        }

        return Err(invalid_target());
    }

    // Forma corta <organizacion>/<proyecto>.
    if input.contains(':') || input.contains('@') {
        return Err(invalid_target());
    }
    let segments: Vec<&str> = input.split('/').collect();
    if segments.len() != 2 {
        return Err(invalid_target());
    }
    validate_raw_segment(segments[0])?;
    validate_raw_segment(segments[1])?;
    let organization = decode_segment(segments[0])?;
    let project = decode_segment(segments[1])?;
    if organization.contains('.') || segments[0].contains('.') {
        return Err(invalid_target());
    }
    Ok(AzureTarget {
        organization,
        project,
        base_url: None,
    })
}

fn strip_url_credentials(value: &str) -> String {
    let Some(scheme_end) = value.find("://") else {
        return value.to_owned();
    };
    let authority_start = scheme_end + 3;
    let rest = &value[authority_start..];
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    match authority.rsplit_once('@') {
        Some((_, host)) => format!(
            "{}{}{}",
            &value[..authority_start],
            host,
            &rest[authority_end..]
        ),
        None => value.to_owned(),
    }
}

fn target_from_ssh_path(path: &str) -> Option<AzureTarget> {
    let trimmed = path.trim_start_matches('/');
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() < 4 || parts[0] != "v3" {
        return None;
    }
    let organization = decode_segment(parts[1]).ok()?;
    let project = decode_segment(parts[2]).ok()?;
    Some(AzureTarget {
        organization,
        project,
        base_url: None,
    })
}

/// Sugiere organización y proyecto a partir de un remoto git de Azure DevOps.
pub fn suggest_azure_from_remote(remote_url: &str) -> Option<AzureTarget> {
    let raw = remote_url.trim();
    if raw.is_empty() {
        return None;
    }

    if let Some(rest) = raw
        .strip_prefix("git@ssh.dev.azure.com:")
        .or_else(|| raw.strip_prefix("ssh.dev.azure.com:"))
    {
        return target_from_ssh_path(rest);
    }

    if raw.starts_with("ssh://") {
        let cleaned = strip_url_credentials(raw);
        let url = Url::parse(&cleaned).ok()?;
        if !url
            .host_str()
            .is_some_and(|host| host.eq_ignore_ascii_case("ssh.dev.azure.com"))
        {
            return None;
        }
        return target_from_ssh_path(url.path());
    }

    if !raw.starts_with("https://") {
        return None;
    }
    let cleaned = strip_url_credentials(raw);
    let end = cleaned.find(['?', '#']).unwrap_or(cleaned.len());
    parse_azure_target(&cleaned[..end]).ok()
}

fn parse_leading_id(rest: &str) -> Option<u64> {
    let digits_len = rest
        .bytes()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if digits_len == 0 {
        return None;
    }
    let next = rest.as_bytes().get(digits_len).copied();
    if next.is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-') {
        return None;
    }
    rest[..digits_len].parse::<u64>().ok()
}

/// Reconoce `123`, `#123` y enlaces de tarea de Azure DevOps.
pub fn parse_work_item_query_id(query: &str) -> Option<u64> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
        let id = digits.parse::<u64>().ok()?;
        return (id > 0).then_some(id);
    }

    let lower = trimmed.to_ascii_lowercase();
    for marker in ["/_workitems/edit/", "workitems/"] {
        if let Some(position) = lower.find(marker) {
            let rest = &trimmed[position + marker.len()..];
            let id = parse_leading_id(rest)?;
            if id > 0 {
                return Some(id);
            }
        }
    }
    None
}

fn base64_token(token: &str) -> String {
    STANDARD.encode(format!(":{token}"))
}

/// Oculta el token y sus formas en base64 de un mensaje.
pub fn redact_secret(text: &str, token: &str) -> String {
    if token.is_empty() {
        return text.to_owned();
    }
    let encoded = STANDARD.encode(token);
    let basic = base64_token(token);
    let mut secrets = vec![token, encoded.as_str(), basic.as_str()];
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    let mut result = text.to_owned();
    for secret in secrets {
        if !secret.is_empty() && result.contains(secret) {
            result = result.replace(secret, "***");
        }
    }
    result
}

fn redact_error(error: WorkItemError, token: &str) -> WorkItemError {
    let encoded = STANDARD.encode(token);
    let basic = base64_token(token);
    error.redacted(&[token, encoded.as_str(), basic.as_str()])
}

fn config_value(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for character in value.chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            '"' => output.push_str("\\\""),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            control if control.is_control() => output.push(' '),
            other => output.push(other),
        }
    }
    output.push('"');
    output
}

struct HttpResponse {
    status: u16,
    body: String,
}

async fn send_request(
    token: &str,
    url: &str,
    body: Option<&str>,
    cancel: &CancellationToken,
) -> Result<HttpResponse, WorkItemError> {
    let basic = base64_token(token);
    let mut config = String::new();
    config.push_str("url = ");
    config.push_str(&config_value(url));
    config.push('\n');
    config.push_str("header = ");
    config.push_str(&config_value("Accept: application/json"));
    config.push('\n');
    config.push_str("header = ");
    config.push_str(&config_value(&format!("Authorization: Basic {basic}")));
    config.push('\n');
    if let Some(body) = body {
        config.push_str("request = ");
        config.push_str(&config_value("POST"));
        config.push('\n');
        config.push_str("header = ");
        config.push_str(&config_value("Content-Type: application/json"));
        config.push('\n');
        config.push_str("data = ");
        config.push_str(&config_value(body));
        config.push('\n');
    }

    let spec = ProcessSpec {
        program: PathBuf::from(CURL),
        // `--disable` va primero: sin él, curl leería el `.curlrc` del usuario,
        // que podría activar redirecciones o trazas con la cabecera.
        args: [
            "--disable",
            "--silent",
            "--show-error",
            "--config",
            "-",
            "-w",
            "\n%{http_code}",
        ]
        .into_iter()
        .map(OsString::from)
        .collect(),
        cwd: PathBuf::from("/"),
        env: filtered_env(OsStr::new(SYSTEM_PATH)),
        stdin: Some(config.into_bytes()),
        timeout: HTTP_TIMEOUT,
        max_output_bytes: MAX_OUTPUT_BYTES,
        proc_dir: None,
    };
    let output = run(spec, cancel).await.map_err(|error| {
        WorkItemError::Network(redact_secret(
            &format!("No se pudo ejecutar curl para conectar con Azure DevOps: {error}"),
            token,
        ))
    })?;

    match output.ending {
        Ending::Cancelled => Err(WorkItemError::Cancelled),
        Ending::TimedOut => Err(WorkItemError::Network(
            "Azure DevOps tardó demasiado en responder.".to_owned(),
        )),
        Ending::Stopped => Err(WorkItemError::Network(
            "La consulta a Azure DevOps se detuvo de forma inesperada.".to_owned(),
        )),
        Ending::Exited(code) => {
            if output.truncated {
                return Err(WorkItemError::Other(
                    "La respuesta de Azure DevOps era demasiado grande.".to_owned(),
                ));
            }
            let stdout = String::from_utf8_lossy(&output.stdout);
            let parsed = stdout
                .rfind('\n')
                .and_then(|boundary| {
                    let status = stdout[boundary + 1..].trim().parse::<u16>().ok()?;
                    Some((status, stdout[..boundary].to_owned()))
                })
                .filter(|(status, _)| *status != 0);
            match parsed {
                Some((status, body)) if code == Some(0) => Ok(HttpResponse { status, body }),
                _ => {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    let detail = redact_secret(stderr.trim(), token);
                    let message =
                        if detail.is_empty() {
                            format!(
                            "No se pudo conectar con Azure DevOps (curl terminó con código {}).",
                            code.map_or_else(|| "desconocido".to_owned(), |value| value.to_string())
                        )
                        } else {
                            format!("No se pudo conectar con Azure DevOps: {detail}")
                        };
                    Err(WorkItemError::Network(message))
                }
            }
        }
    }
}

enum NotFoundScope {
    Project,
    Item(u64),
}

fn check_status(status: u16, body: &str, not_found: &NotFoundScope) -> Result<(), WorkItemError> {
    if status == 401 || status == 203 || (status == 200 && body.trim_start().starts_with('<')) {
        return Err(WorkItemError::Unauthorized(UNAUTHORIZED_MESSAGE.to_owned()));
    }
    if status == 403 {
        return Err(WorkItemError::Forbidden(FORBIDDEN_MESSAGE.to_owned()));
    }
    if status == 404 {
        return Err(match not_found {
            NotFoundScope::Project => WorkItemError::NotFound(PROJECT_NOT_FOUND_MESSAGE.to_owned()),
            NotFoundScope::Item(id) => {
                WorkItemError::NotFound(format!("No existe la tarea #{id} en este proyecto."))
            }
        });
    }
    if (300..400).contains(&status) {
        return Err(WorkItemError::Other(format!(
            "Azure DevOps respondió con una redirección inesperada (HTTP {status})."
        )));
    }
    if status != 200 {
        return Err(WorkItemError::Other(format!(
            "Azure DevOps respondió con un error inesperado (HTTP {status})."
        )));
    }
    Ok(())
}

fn parse_json(body: &str) -> Result<Value, WorkItemError> {
    serde_json::from_str(body).map_err(|_| {
        if body.trim_start().starts_with('<') {
            WorkItemError::Unauthorized(UNAUTHORIZED_MESSAGE.to_owned())
        } else {
            WorkItemError::Other(
                "Azure DevOps devolvió una respuesta que no es JSON válido.".to_owned(),
            )
        }
    })
}

fn field_string(fields: Option<&serde_json::Map<String, Value>>, key: &str) -> String {
    fields
        .and_then(|map| map.get(key))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

fn assigned_to(fields: Option<&serde_json::Map<String, Value>>) -> Option<String> {
    let value = fields.and_then(|map| map.get("System.AssignedTo"))?;
    let name = match value {
        Value::String(text) => text.as_str(),
        Value::Object(object) => object.get("displayName").and_then(Value::as_str)?,
        _ => return None,
    };
    let trimmed = name.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

struct CoreFields {
    title: String,
    item_type: String,
    state: String,
    assigned_to: Option<String>,
}

fn core_fields(value: &Value) -> CoreFields {
    let fields = value.get("fields").and_then(Value::as_object);
    CoreFields {
        title: field_string(fields, "System.Title"),
        item_type: field_string(fields, "System.WorkItemType"),
        state: field_string(fields, "System.State"),
        assigned_to: assigned_to(fields),
    }
}

fn item_web_url(value: &Value, target: &AzureTarget, id: u64) -> String {
    value
        .pointer("/_links/html/href")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| is_http_url(url))
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{}/_workitems/edit/{id}", target.web_url()))
}

fn is_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn work_item_id_from_url(url: &str) -> Option<u64> {
    let lower = url.to_ascii_lowercase();
    for marker in ["/workitems/", "/workitem/"] {
        if let Some(position) = lower.rfind(marker) {
            if let Some(id) = parse_leading_id(&url[position + marker.len()..]) {
                if id > 0 {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn attachment_name_from_url(url: &str) -> Option<String> {
    if let Some(query) = url.split_once('?').map(|(_, query)| query) {
        for pair in query.split('&') {
            if let Some((key, value)) = pair.split_once('=') {
                if key.eq_ignore_ascii_case("filename") && !value.is_empty() {
                    return Some(percent_decode(value).unwrap_or_else(|_| value.to_owned()));
                }
            }
        }
    }
    let without_query = url.split('?').next().unwrap_or(url);
    let last = without_query.trim_end_matches('/').rsplit('/').next()?;
    if last.is_empty() {
        return None;
    }
    Some(percent_decode(last).unwrap_or_else(|_| last.to_owned()))
}

fn parse_relations(
    value: &Value,
    target: &AzureTarget,
) -> (Vec<WorkItemLink>, Vec<WorkItemAttachment>) {
    let mut links = Vec::new();
    let mut attachments = Vec::new();
    let Some(relations) = value.get("relations").and_then(Value::as_array) else {
        return (links, attachments);
    };
    for relation in relations {
        let rel = relation.get("rel").and_then(Value::as_str).unwrap_or("");
        let url = relation.get("url").and_then(Value::as_str).unwrap_or("");
        let attributes = relation.get("attributes");
        let label = attributes
            .and_then(|value| value.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();

        if rel == "AttachedFile" {
            let name = attributes
                .and_then(|value| value.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .or_else(|| attachment_name_from_url(url))
                .unwrap_or_else(|| "Adjunto".to_owned());
            let size_bytes = attributes
                .and_then(|value| value.get("resourceSize"))
                .and_then(Value::as_u64);
            attachments.push(WorkItemAttachment { name, size_bytes });
            continue;
        }

        let linked = (rel != "Hyperlink")
            .then(|| work_item_id_from_url(url))
            .flatten();
        if let Some(linked_id) = linked {
            links.push(WorkItemLink {
                label,
                url: format!("{}/_workitems/edit/{linked_id}", target.web_url()),
            });
        } else if (rel == "Hyperlink"
            || rel == "ArtifactLink"
            || rel.starts_with("System.LinkTypes."))
            && is_http_url(url)
        {
            links.push(WorkItemLink {
                label,
                url: url.to_owned(),
            });
        }
    }
    (links, attachments)
}

fn summary_from_item(item: WorkItem) -> WorkItemSummary {
    WorkItemSummary {
        id: item.id,
        title: item.title,
        item_type: item.item_type,
        state: item.state,
        assigned_to: item.assigned_to,
        suggested_kind: item.suggested_kind,
        web_url: item.web_url,
    }
}

/// Cliente de solo lectura para la API REST 7.1 de Azure DevOps.
#[derive(Debug, Clone, Copy, Default)]
pub struct AzureClient;

impl AzureClient {
    /// Comprueba que el token puede consultar el proyecto.
    pub async fn verify(
        target: &AzureTarget,
        token: &str,
        cancel: &CancellationToken,
    ) -> Result<(), WorkItemError> {
        verify_inner(target, token, cancel)
            .await
            .map_err(|error| redact_error(error, token))
    }

    /// Lee y normaliza una tarea o bug por su identificador.
    pub async fn get_item(
        target: &AzureTarget,
        token: &str,
        id: u64,
        cancel: &CancellationToken,
    ) -> Result<WorkItem, WorkItemError> {
        get_item_inner(target, token, id, cancel)
            .await
            .map_err(|error| redact_error(error, token))
    }

    /// Busca tareas recientes por texto o va directo a un número o enlace.
    pub async fn search(
        target: &AzureTarget,
        token: &str,
        query: &str,
        include_closed: bool,
        cancel: &CancellationToken,
    ) -> Result<Vec<WorkItemSummary>, WorkItemError> {
        search_inner(target, token, query, include_closed, cancel)
            .await
            .map_err(|error| redact_error(error, token))
    }
}

async fn verify_inner(
    target: &AzureTarget,
    token: &str,
    cancel: &CancellationToken,
) -> Result<(), WorkItemError> {
    let url = format!(
        "{}/_apis/wit/wiql?$top=1&api-version=7.1",
        target.project_root()?
    );
    let body = json!({
        "query": "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project"
    })
    .to_string();
    let response = send_request(token, &url, Some(&body), cancel).await?;
    check_status(response.status, &response.body, &NotFoundScope::Project)?;
    parse_json(&response.body)?;
    Ok(())
}

async fn get_item_inner(
    target: &AzureTarget,
    token: &str,
    id: u64,
    cancel: &CancellationToken,
) -> Result<WorkItem, WorkItemError> {
    let url = format!(
        "{}/_apis/wit/workitems/{id}?$expand=relations&api-version=7.1",
        target.project_root()?
    );
    let response = send_request(token, &url, None, cancel).await?;
    check_status(response.status, &response.body, &NotFoundScope::Item(id))?;
    let value = parse_json(&response.body)?;

    let core = core_fields(&value);
    let fields = value.get("fields").and_then(Value::as_object);
    let description = html_to_text(&field_string(fields, "System.Description"));
    let repro_steps = html_to_text(&field_string(fields, "Microsoft.VSTS.TCM.ReproSteps"));
    let acceptance_criteria = html_to_text(&field_string(
        fields,
        "Microsoft.VSTS.Common.AcceptanceCriteria",
    ));
    let tags = field_string(fields, "System.Tags")
        .split(';')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect();
    let (links, attachments) = parse_relations(&value, target);

    Ok(WorkItem {
        provider: Provider::AzureDevOps,
        id: value.get("id").and_then(Value::as_u64).unwrap_or(id),
        title: core.title,
        suggested_kind: suggested_kind_for_type(&core.item_type),
        item_type: core.item_type,
        state: core.state,
        assigned_to: core.assigned_to,
        description,
        repro_steps,
        acceptance_criteria,
        tags,
        web_url: item_web_url(&value, target, id),
        links,
        attachments,
    })
}

fn build_wiql(query: &str, include_closed: bool) -> String {
    let mut wiql =
        String::from("SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project");
    if !include_closed {
        wiql.push_str(
            " AND [System.State] NOT IN ('Closed', 'Removed', 'Done', 'Completed', 'Resolved', 'Cerrado', 'Eliminado')",
        );
    }
    let trimmed = query.trim();
    if !trimmed.is_empty() {
        let single_line = trimmed
            .chars()
            .map(|character| match character {
                '\r' | '\n' => ' ',
                other => other,
            })
            .collect::<String>();
        let escaped = single_line.replace('\'', "''");
        wiql.push_str(&format!(" AND [System.Title] CONTAINS '{escaped}'"));
    }
    wiql.push_str(" ORDER BY [System.ChangedDate] DESC");
    wiql
}

async fn search_inner(
    target: &AzureTarget,
    token: &str,
    query: &str,
    include_closed: bool,
    cancel: &CancellationToken,
) -> Result<Vec<WorkItemSummary>, WorkItemError> {
    if let Some(id) = parse_work_item_query_id(query) {
        return match get_item_inner(target, token, id, cancel).await {
            Ok(item) => Ok(vec![summary_from_item(item)]),
            Err(WorkItemError::NotFound(_)) => Ok(Vec::new()),
            Err(error) => Err(error),
        };
    }

    let wiql = build_wiql(query, include_closed);
    let url = format!(
        "{}/_apis/wit/wiql?$top=30&api-version=7.1",
        target.project_root()?
    );
    let body = json!({ "query": wiql }).to_string();
    let response = send_request(token, &url, Some(&body), cancel).await?;
    check_status(response.status, &response.body, &NotFoundScope::Project)?;
    let value = parse_json(&response.body)?;

    let ids: Vec<u64> = value
        .get("workItems")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("id").and_then(Value::as_u64))
                .collect()
        })
        .unwrap_or_default();
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let ids_joined = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let batch_url = format!(
        "{}/_apis/wit/workitems?ids={ids_joined}&fields=System.Id,System.Title,System.WorkItemType,System.State,System.AssignedTo&api-version=7.1",
        target.project_root()?
    );
    let batch_response = send_request(token, &batch_url, None, cancel).await?;
    check_status(
        batch_response.status,
        &batch_response.body,
        &NotFoundScope::Project,
    )?;
    let batch_value = parse_json(&batch_response.body)?;

    let mut by_id: HashMap<u64, WorkItemSummary> = HashMap::new();
    if let Some(items) = batch_value.get("value").and_then(Value::as_array) {
        for item in items {
            let Some(id) = item.get("id").and_then(Value::as_u64) else {
                continue;
            };
            let core = core_fields(item);
            let summary = WorkItemSummary {
                id,
                title: core.title,
                item_type: core.item_type.clone(),
                state: core.state,
                assigned_to: core.assigned_to,
                suggested_kind: suggested_kind_for_type(&core.item_type),
                web_url: item_web_url(item, target, id),
            };
            by_id.insert(id, summary);
        }
    }

    Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    #[derive(Clone, Debug)]
    struct RecordedRequest {
        method: String,
        target: String,
        headers: Vec<(String, String)>,
        body: String,
    }

    impl RecordedRequest {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(header, _)| header == name)
                .map(|(_, value)| value.as_str())
        }
    }

    type HandlerResponse = (u16, Vec<(String, String)>, String);

    struct TestServer {
        base_url: String,
        requests: Arc<Mutex<Vec<RecordedRequest>>>,
        cancel: CancellationToken,
        task: tokio::task::JoinHandle<()>,
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.cancel.cancel();
            self.task.abort();
        }
    }

    impl TestServer {
        async fn start<F>(handler: F) -> Self
        where
            F: Fn(&RecordedRequest) -> HandlerResponse + Send + Sync + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let requests = Arc::new(Mutex::new(Vec::new()));
            let cancel = CancellationToken::new();
            let handler = Arc::new(handler);
            let requests_for_task = Arc::clone(&requests);
            let cancel_for_task = cancel.clone();
            let task = tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = cancel_for_task.cancelled() => break,
                        accepted = listener.accept() => {
                            let Ok((mut stream, _)) = accepted else { break };
                            let handler = Arc::clone(&handler);
                            let requests = Arc::clone(&requests_for_task);
                            tokio::spawn(async move {
                                let Some(request) = read_request(&mut stream).await else {
                                    return;
                                };
                                requests.lock().unwrap().push(request.clone());
                                let (status, headers, body) = handler(&request);
                                let reason = match status {
                                    200 => "OK",
                                    203 => "Non-Authoritative Information",
                                    302 => "Found",
                                    401 => "Unauthorized",
                                    403 => "Forbidden",
                                    404 => "Not Found",
                                    500 => "Internal Server Error",
                                    _ => "Status",
                                };
                                let mut response = format!(
                                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
                                    body.len()
                                );
                                for (name, value) in headers {
                                    response.push_str(&format!("{name}: {value}\r\n"));
                                }
                                response.push_str("\r\n");
                                response.push_str(&body);
                                let _ = stream.write_all(response.as_bytes()).await;
                                let _ = stream.shutdown().await;
                            });
                        }
                    }
                }
            });
            Self {
                base_url: format!("http://{address}"),
                requests,
                cancel,
                task,
            }
        }

        fn requests(&self) -> Vec<RecordedRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    async fn read_request(stream: &mut TcpStream) -> Option<RecordedRequest> {
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 2048];
        let header_end = loop {
            let read = stream.read(&mut chunk).await.ok()?;
            if read == 0 {
                return None;
            }
            buffer.extend_from_slice(&chunk[..read]);
            if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                break position + 4;
            }
        };
        let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
        let mut lines = head.split("\r\n");
        let request_line = lines.next()?;
        let mut parts = request_line.split_whitespace();
        let method = parts.next()?.to_owned();
        let target = parts.next()?.to_owned();
        let mut headers = Vec::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
            }
        }
        let content_length = headers
            .iter()
            .find(|(name, _)| name == "content-length")
            .and_then(|(_, value)| value.parse::<usize>().ok())
            .unwrap_or(0);
        let expects_continue = headers.iter().any(|(name, value)| {
            name == "expect" && value.to_ascii_lowercase().contains("100-continue")
        });
        if expects_continue {
            let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await;
        }
        while buffer.len() < header_end + content_length {
            let read = stream.read(&mut chunk).await.ok()?;
            if read == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..read]);
        }
        let end = (header_end + content_length).min(buffer.len());
        let body = String::from_utf8_lossy(&buffer[header_end..end]).to_string();
        Some(RecordedRequest {
            method,
            target,
            headers,
            body,
        })
    }

    fn json_response(status: u16, body: Value) -> HandlerResponse {
        (
            status,
            vec![("Content-Type".to_owned(), "application/json".to_owned())],
            body.to_string(),
        )
    }

    fn html_response(status: u16, body: &str) -> HandlerResponse {
        (
            status,
            vec![("Content-Type".to_owned(), "text/html".to_owned())],
            body.to_owned(),
        )
    }

    fn expected_basic(token: &str) -> String {
        format!("Basic {}", STANDARD.encode(format!(":{token}")))
    }

    #[test]
    fn interpreta_direcciones_validas() {
        assert_eq!(
            parse_azure_target("https://dev.azure.com/org/proj").unwrap(),
            AzureTarget {
                organization: "org".to_owned(),
                project: "proj".to_owned(),
                base_url: None,
            }
        );
        assert_eq!(
            parse_azure_target(" https://dev.azure.com/org/proj/_workitems/edit/3 ").unwrap(),
            AzureTarget {
                organization: "org".to_owned(),
                project: "proj".to_owned(),
                base_url: None,
            }
        );
        let encoded = parse_azure_target("https://dev.azure.com/Mi%20Org/Mi%20Proy").unwrap();
        assert_eq!(encoded.organization, "Mi Org");
        assert_eq!(encoded.project, "Mi Proy");
        assert_eq!(
            encoded.web_url(),
            "https://dev.azure.com/Mi%20Org/Mi%20Proy"
        );
        assert_eq!(
            parse_azure_target("org/proj").unwrap(),
            AzureTarget {
                organization: "org".to_owned(),
                project: "proj".to_owned(),
                base_url: None,
            }
        );
        assert_eq!(
            parse_azure_target("https://org.visualstudio.com/DefaultCollection/proj/_boards/1")
                .unwrap(),
            AzureTarget {
                organization: "org".to_owned(),
                project: "proj".to_owned(),
                base_url: None,
            }
        );
        assert_eq!(
            parse_azure_target("https://org.visualstudio.com/proj").unwrap(),
            AzureTarget {
                organization: "org".to_owned(),
                project: "proj".to_owned(),
                base_url: None,
            }
        );
    }

    #[test]
    fn rechaza_direcciones_ajenas_o_inseguras() {
        let invalid = [
            "",
            "   ",
            "http://dev.azure.com/org/proj",
            "https://dev.azure.com.evil/org/proj",
            "https://evil.com/org/proj",
            "https://user:pass@dev.azure.com/org/proj",
            "https://dev.azure.com/org/proj?x=1",
            "https://dev.azure.com/org/proj#frag",
            "https://dev.azure.com/org",
            "https://dev.azure.com/./proj",
            "https://dev.azure.com/org/..",
            "https://dev.azure.com/org/%2e%2e",
            "https://dev.azure.com/org//proj",
            "org/proj/extra",
            "org",
            "evil.com/proj",
            "user:pass@dev.azure.com/org/proj",
            "ftp://dev.azure.com/org/proj",
            "https://dev.azure.com:444/org/proj",
        ];
        for value in invalid {
            assert!(
                matches!(
                    parse_azure_target(value),
                    Err(WorkItemError::InvalidTarget(_))
                ),
                "debería rechazar {value:?}"
            );
        }
    }

    #[test]
    fn sugiere_desde_remotos() {
        let expected = AzureTarget {
            organization: "org".to_owned(),
            project: "proj".to_owned(),
            base_url: None,
        };
        for remote in [
            "https://dev.azure.com/org/proj/_git/repo",
            "https://user:secret@dev.azure.com/org/proj/_git/repo",
            "git@ssh.dev.azure.com:v3/org/proj/repo",
            "ssh://git@ssh.dev.azure.com/v3/org/proj/repo",
            "https://org.visualstudio.com/DefaultCollection/proj/_git/repo",
            "https://org.visualstudio.com/proj/_git/repo",
        ] {
            assert_eq!(
                suggest_azure_from_remote(remote),
                Some(expected.clone()),
                "{remote}"
            );
        }
        for remote in [
            "https://github.com/org/repo.git",
            "git@github.com:org/repo.git",
            "ssh://git@ssh.dev.azure.com/v3/org",
            "git@ssh.dev.azure.com:v3/org/proj",
            "",
        ] {
            assert_eq!(suggest_azure_from_remote(remote), None, "{remote}");
        }
    }

    #[test]
    fn reconoce_consultas_por_numero_y_enlace() {
        assert_eq!(parse_work_item_query_id("123"), Some(123));
        assert_eq!(parse_work_item_query_id(" #123 "), Some(123));
        assert_eq!(
            parse_work_item_query_id("https://dev.azure.com/org/proj/_workitems/edit/42"),
            Some(42)
        );
        assert_eq!(
            parse_work_item_query_id("https://dev.azure.com/org/proj/_workitems/edit/42/"),
            Some(42)
        );
        assert_eq!(
            parse_work_item_query_id("https://dev.azure.com/org/proj/_apis/wit/workitems/7"),
            Some(7)
        );
        for value in ["", "0", "#0", "#abc", "12abc", "texto", "hola 12"] {
            assert_eq!(parse_work_item_query_id(value), None, "{value}");
        }
    }

    #[test]
    fn admite_espacios_en_el_nombre_del_proyecto() {
        for value in ["org/Mi Proyecto", "https://dev.azure.com/org/Mi Proyecto"] {
            let target = parse_azure_target(value).unwrap();
            assert_eq!(target.project, "Mi Proyecto");
            assert_eq!(target.web_url(), "https://dev.azure.com/org/Mi%20Proyecto");
        }
    }

    #[tokio::test]
    async fn no_envia_el_token_a_otro_servidor() {
        let cancel = CancellationToken::new();
        for base in [
            "https://evil.example",
            "http://evil.example:80",
            "http://localhost:9",
            "http://127.0.0.1",
            "http://127.0.0.1.evil.example:9",
            "http://127.0.0.1:9@evil.example:80",
            "http://127.0.0.1:9/otra",
            "no es una url",
        ] {
            let target = AzureTarget {
                organization: "org".to_owned(),
                project: "proj".to_owned(),
                base_url: Some(base.to_owned()),
            };
            assert!(
                matches!(
                    AzureClient::verify(&target, "token", &cancel).await,
                    Err(WorkItemError::InvalidTarget(_))
                ),
                "{base}"
            );
        }
    }

    #[test]
    fn redacta_token_y_base64() {
        let token = "secreto-123";
        let basic = STANDARD.encode(format!(":{token}"));
        let raw = STANDARD.encode(token);
        let text = format!("token {token} basic {basic} raw {raw}");
        let redacted = redact_secret(&text, token);
        assert!(!redacted.contains(token));
        assert!(!redacted.contains(&basic));
        assert!(!redacted.contains(&raw));
        assert!(redacted.contains("***"));
    }

    #[test]
    fn objetivo_local_serializa_base_url_solo_si_existe() {
        let target = AzureTarget::with_loopback_base_url("org", "proj", "http://127.0.0.1:9/");
        assert_eq!(target.base_url.as_deref(), Some("http://127.0.0.1:9"));
        assert_eq!(target.web_url(), "https://dev.azure.com/org/proj");
        let value = serde_json::to_value(&target).unwrap();
        assert_eq!(value["baseUrl"], "http://127.0.0.1:9");
        let plain = serde_json::to_value(AzureTarget {
            organization: "org".to_owned(),
            project: "proj".to_owned(),
            base_url: None,
        })
        .unwrap();
        assert!(plain.get("baseUrl").is_none());
        assert_eq!(
            serde_json::from_value::<AzureTarget>(plain)
                .unwrap()
                .base_url,
            None
        );
    }

    #[tokio::test]
    async fn verifica_con_basic_y_clasifica_errores() {
        let token = "token-secreto-1";
        let server = TestServer::start(|request| match request.header("authorization") {
            Some(value) if value == expected_basic(token) => {
                json_response(200, json!({ "workItems": [] }))
            }
            _ => json_response(401, json!({ "message": "no" })),
        })
        .await;
        let target = AzureTarget::with_loopback_base_url("org", "proj", &server.base_url);
        let cancel = CancellationToken::new();

        AzureClient::verify(&target, token, &cancel).await.unwrap();
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "POST");
        assert_eq!(
            requests[0].target,
            "/org/proj/_apis/wit/wiql?$top=1&api-version=7.1"
        );
        assert_eq!(
            requests[0].header("authorization"),
            Some(expected_basic(token).as_str())
        );
        assert!(requests[0]
            .header("accept")
            .is_some_and(|value| value.contains("application/json")));
        let body: Value = serde_json::from_str(&requests[0].body).unwrap();
        assert_eq!(
            body["query"],
            "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project"
        );

        // 401
        let server_401 = TestServer::start(|_| json_response(401, json!({}))).await;
        let target_401 = AzureTarget::with_loopback_base_url("org", "proj", &server_401.base_url);
        let error = AzureClient::verify(&target_401, token, &cancel)
            .await
            .unwrap_err();
        assert_eq!(
            error,
            WorkItemError::Unauthorized(UNAUTHORIZED_MESSAGE.to_owned())
        );
        assert!(!error.to_string().contains(token));
        // 203 con HTML
        let server_203 = TestServer::start(|_| html_response(203, "<html>login</html>")).await;
        let target_203 = AzureTarget::with_loopback_base_url("org", "proj", &server_203.base_url);
        assert!(matches!(
            AzureClient::verify(&target_203, token, &cancel).await,
            Err(WorkItemError::Unauthorized(_))
        ));
        // 200 HTML
        let server_html = TestServer::start(|_| html_response(200, "  <html>login</html>")).await;
        let target_html = AzureTarget::with_loopback_base_url("org", "proj", &server_html.base_url);
        assert!(matches!(
            AzureClient::verify(&target_html, token, &cancel).await,
            Err(WorkItemError::Unauthorized(_))
        ));
        // 403
        let server_403 = TestServer::start(|_| json_response(403, json!({}))).await;
        let target_403 = AzureTarget::with_loopback_base_url("org", "proj", &server_403.base_url);
        assert_eq!(
            AzureClient::verify(&target_403, token, &cancel)
                .await
                .unwrap_err(),
            WorkItemError::Forbidden(FORBIDDEN_MESSAGE.to_owned())
        );
        // 404 del proyecto
        let server_404 = TestServer::start(|_| json_response(404, json!({}))).await;
        let target_404 = AzureTarget::with_loopback_base_url("org", "proj", &server_404.base_url);
        assert_eq!(
            AzureClient::verify(&target_404, token, &cancel)
                .await
                .unwrap_err(),
            WorkItemError::NotFound(PROJECT_NOT_FOUND_MESSAGE.to_owned())
        );
        // 404 de la tarea
        assert_eq!(
            AzureClient::get_item(&target_404, token, 17, &cancel)
                .await
                .unwrap_err(),
            WorkItemError::NotFound("No existe la tarea #17 en este proyecto.".to_owned())
        );
        // 500 no leak
        let server_500 = TestServer::start(|_| json_response(500, json!({}))).await;
        let target_500 = AzureTarget::with_loopback_base_url("org", "proj", &server_500.base_url);
        let error = AzureClient::verify(&target_500, token, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(error, WorkItemError::Other(_)));
        assert!(!error.to_string().contains(token));
    }

    #[tokio::test]
    async fn no_sigue_redirecciones_ni_reenvia_credenciales() {
        let token = "token-redirect";
        let target_server = TestServer::start(|_| json_response(200, json!({}))).await;
        let redirect_location = format!(
            "{}/org/proj/_apis/wit/wiql?$top=1&api-version=7.1",
            target_server.base_url
        );
        let redirect_server = {
            let location = redirect_location.clone();
            TestServer::start(move |request| {
                assert_eq!(
                    request.header("authorization"),
                    Some(expected_basic(token).as_str())
                );
                (
                    302,
                    vec![
                        ("Content-Type".to_owned(), "text/html".to_owned()),
                        ("Location".to_owned(), location.clone()),
                    ],
                    String::new(),
                )
            })
            .await
        };
        let target = AzureTarget::with_loopback_base_url("org", "proj", &redirect_server.base_url);
        let cancel = CancellationToken::new();
        let error = AzureClient::verify(&target, token, &cancel)
            .await
            .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("redirección"), "{message}");
        assert!(!message.contains(token));
        assert!(!message.contains(&STANDARD.encode(format!(":{token}"))));
        assert_eq!(redirect_server.requests().len(), 1);
        assert_eq!(target_server.requests().len(), 0);
    }

    #[tokio::test]
    async fn busca_con_wiql_lote_y_conserva_el_orden() {
        let token = "token-busqueda";
        let server = TestServer::start(|request| {
            assert_eq!(
                request.header("authorization"),
                Some(expected_basic(token).as_str())
            );
            if request.method == "POST" && request.target.starts_with("/org/proj/_apis/wit/wiql") {
                json_response(
                    200,
                    json!({
                        "workItems": [{ "id": 3 }, { "id": 1 }, { "id": 2 }]
                    }),
                )
            } else if request.method == "GET"
                && request
                    .target
                    .starts_with("/org/proj/_apis/wit/workitems?")
            {
                json_response(
                    200,
                    json!({
                        "count": 3,
                        "value": [
                            {
                                "id": 1,
                                "fields": {
                                    "System.Title": "Primera",
                                    "System.WorkItemType": "Task",
                                    "System.State": "Active",
                                    "System.AssignedTo": { "displayName": "Ada" }
                                },
                                "_links": { "html": { "href": "https://dev.azure.com/org/proj/_workitems/edit/1" } }
                            },
                            {
                                "id": 2,
                                "fields": {
                                    "System.Title": "Segunda",
                                    "System.WorkItemType": "Bug",
                                    "System.State": "Active",
                                    "System.AssignedTo": "Grace"
                                }
                            },
                            {
                                "id": 3,
                                "fields": {
                                    "System.Title": "Tercera",
                                    "System.WorkItemType": "Defect",
                                    "System.State": "Resolved"
                                }
                            }
                        ]
                    }),
                )
            } else {
                json_response(404, json!({}))
            }
        })
        .await;
        let target = AzureTarget::with_loopback_base_url("org", "proj", &server.base_url);
        let cancel = CancellationToken::new();

        let results = AzureClient::search(&target, token, " O'Brien\n\"x\" \\ y ", false, &cancel)
            .await
            .unwrap();
        assert_eq!(
            results.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![3, 1, 2]
        );
        assert_eq!(results[0].title, "Tercera");
        assert_eq!(results[0].suggested_kind, crate::model::SuggestedKind::Bug);
        assert_eq!(
            results[0].web_url,
            "https://dev.azure.com/org/proj/_workitems/edit/3"
        );
        assert_eq!(results[1].assigned_to.as_deref(), Some("Ada"));
        assert_eq!(
            results[1].suggested_kind,
            crate::model::SuggestedKind::Change
        );
        assert_eq!(
            results[1].web_url,
            "https://dev.azure.com/org/proj/_workitems/edit/1"
        );
        assert_eq!(results[2].assigned_to.as_deref(), Some("Grace"));
        assert_eq!(results[2].suggested_kind, crate::model::SuggestedKind::Bug);

        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].method, "POST");
        assert_eq!(
            requests[0].target,
            "/org/proj/_apis/wit/wiql?$top=30&api-version=7.1"
        );
        assert!(requests[0]
            .header("content-type")
            .is_some_and(|value| value.contains("application/json")));
        let body: Value = serde_json::from_str(&requests[0].body).unwrap();
        let wiql = body["query"].as_str().unwrap();
        assert!(wiql.starts_with(
            "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project"
        ));
        assert!(wiql.contains(
            "[System.State] NOT IN ('Closed', 'Removed', 'Done', 'Completed', 'Resolved', 'Cerrado', 'Eliminado')"
        ));
        assert!(wiql.contains("AND [System.Title] CONTAINS 'O''Brien \"x\" \\ y'"));
        assert!(wiql.ends_with("ORDER BY [System.ChangedDate] DESC"));
        assert!(!wiql.contains('\n'));

        assert_eq!(requests[1].method, "GET");
        assert!(requests[1].target.contains("ids=3,1,2"));
        assert!(requests[1].target.contains(
            "fields=System.Id,System.Title,System.WorkItemType,System.State,System.AssignedTo"
        ));
        assert!(requests[1].target.contains("api-version=7.1"));

        // Incluir cerradas y sin texto: sin filtro de estado ni CONTAINS.
        let server_empty = TestServer::start(|request| {
            if request.method == "POST" {
                json_response(200, json!({ "workItems": [] }))
            } else {
                json_response(404, json!({}))
            }
        })
        .await;
        let target_empty =
            AzureTarget::with_loopback_base_url("org", "proj", &server_empty.base_url);
        let empty = AzureClient::search(&target_empty, token, "   ", true, &cancel)
            .await
            .unwrap();
        assert!(empty.is_empty());
        let body: Value = serde_json::from_str(&server_empty.requests()[0].body).unwrap();
        let wiql = body["query"].as_str().unwrap();
        assert!(!wiql.contains("NOT IN"));
        assert!(!wiql.contains("CONTAINS"));
        assert!(wiql.ends_with("ORDER BY [System.ChangedDate] DESC"));
        assert_eq!(server_empty.requests().len(), 1);
    }

    #[tokio::test]
    async fn busca_directamente_por_numero_y_enlace() {
        let token = "token-directo";
        let server = TestServer::start(|request| {
            if request.method == "GET"
                && request
                    .target
                    .starts_with("/org/proj/_apis/wit/workitems/7?")
            {
                json_response(
                    200,
                    json!({
                        "id": 7,
                        "fields": {
                            "System.Title": "Directa",
                            "System.WorkItemType": "Bug",
                            "System.State": "Active",
                            "System.Description": "<p>Hola</p>"
                        },
                        "_links": { "html": { "href": "https://dev.azure.com/org/proj/_workitems/edit/7" } }
                    }),
                )
            } else {
                json_response(404, json!({}))
            }
        })
        .await;
        let target = AzureTarget::with_loopback_base_url("org", "proj", &server.base_url);
        let cancel = CancellationToken::new();

        for query in [
            "7",
            "#7",
            "https://dev.azure.com/org/proj/_workitems/edit/7",
        ] {
            let results = AzureClient::search(&target, token, query, false, &cancel)
                .await
                .unwrap();
            assert_eq!(results.len(), 1, "{query}");
            assert_eq!(results[0].id, 7);
            assert_eq!(results[0].suggested_kind, crate::model::SuggestedKind::Bug);
            assert_eq!(
                results[0].web_url,
                "https://dev.azure.com/org/proj/_workitems/edit/7"
            );
        }
        assert_eq!(server.requests().len(), 3);
        for request in server.requests() {
            assert_eq!(request.method, "GET");
            assert_eq!(
                request.target,
                "/org/proj/_apis/wit/workitems/7?$expand=relations&api-version=7.1"
            );
        }

        let missing = AzureClient::search(&target, token, "#999", false, &cancel)
            .await
            .unwrap();
        assert!(missing.is_empty());
    }

    #[tokio::test]
    async fn normaliza_un_bug_completo_sin_filtrar_el_token() {
        let token = "token-completo";
        let server = TestServer::start(|_| {
            json_response(
                200,
                json!({
                    "id": 42,
                    "fields": {
                        "System.Title": "Error al guardar",
                        "System.WorkItemType": "Bug",
                        "System.State": "Active",
                        "System.AssignedTo": { "displayName": "Ada Lovelace" },
                        "System.Description": "<div>No guarda &amp; pierde datos.<br>Usa <code>Ctrl+S</code>.</div>",
                        "Microsoft.VSTS.TCM.ReproSteps": "<ol><li>Abrir</li><li>Guardar</li></ol>",
                        "Microsoft.VSTS.Common.AcceptanceCriteria": "<p>Guarda sin errores &lt;3</p>",
                        "System.Tags": " app ; urgente;  "
                    },
                    "_links": {
                        "html": { "href": "https://dev.azure.com/org/proj/_workitems/edit/42" }
                    },
                    "relations": [
                        {
                            "rel": "AttachedFile",
                            "url": "https://dev.azure.com/org/proj/_apis/wit/attachments/abc?fileName=log%20completo.txt",
                            "attributes": { "name": "log completo.txt", "resourceSize": 2048 }
                        },
                        {
                            "rel": "AttachedFile",
                            "url": "https://dev.azure.com/org/proj/_apis/wit/attachments/def?fileName=captura.png",
                            "attributes": {}
                        },
                        {
                            "rel": "Hyperlink",
                            "url": "https://example.com/doc",
                            "attributes": { "name": "Documentación" }
                        },
                        {
                            "rel": "ArtifactLink",
                            "url": "https://example.com/artifact",
                            "attributes": { "name": "Artefacto" }
                        },
                        {
                            "rel": "ArtifactLink",
                            "url": "vstfs:///Git/Commit/abc",
                            "attributes": { "name": "Commit" }
                        },
                        {
                            "rel": "System.LinkTypes.Related",
                            "url": "https://dev.azure.com/org/proj/_apis/wit/workItems/9",
                            "attributes": { "name": "Relacionada #9" }
                        }
                    ]
                }),
            )
        })
        .await;
        let target = AzureTarget::with_loopback_base_url("org", "proj", &server.base_url);
        let cancel = CancellationToken::new();
        let item = AzureClient::get_item(&target, token, 42, &cancel)
            .await
            .unwrap();

        assert_eq!(item.provider, Provider::AzureDevOps);
        assert_eq!(item.id, 42);
        assert_eq!(item.title, "Error al guardar");
        assert_eq!(item.item_type, "Bug");
        assert_eq!(item.state, "Active");
        assert_eq!(item.assigned_to.as_deref(), Some("Ada Lovelace"));
        assert_eq!(item.suggested_kind, crate::model::SuggestedKind::Bug);
        assert_eq!(item.description, "No guarda & pierde datos.\nUsa `Ctrl+S`.");
        assert_eq!(item.repro_steps, "1. Abrir\n2. Guardar");
        assert_eq!(item.acceptance_criteria, "Guarda sin errores <3");
        assert_eq!(item.tags, vec!["app".to_owned(), "urgente".to_owned()]);
        assert_eq!(
            item.web_url,
            "https://dev.azure.com/org/proj/_workitems/edit/42"
        );
        assert_eq!(
            item.attachments,
            vec![
                WorkItemAttachment {
                    name: "log completo.txt".to_owned(),
                    size_bytes: Some(2048),
                },
                WorkItemAttachment {
                    name: "captura.png".to_owned(),
                    size_bytes: None,
                },
            ]
        );
        assert_eq!(
            item.links,
            vec![
                WorkItemLink {
                    label: "Documentación".to_owned(),
                    url: "https://example.com/doc".to_owned(),
                },
                WorkItemLink {
                    label: "Artefacto".to_owned(),
                    url: "https://example.com/artifact".to_owned(),
                },
                WorkItemLink {
                    label: "Relacionada #9".to_owned(),
                    url: "https://dev.azure.com/org/proj/_workitems/edit/9".to_owned(),
                },
            ]
        );
        let request = crate::model::format_as_request(&item);
        assert!(request.contains("#42 (Bug): Error al guardar"));
        assert!(request.contains("No guarda & pierde datos."));
        assert!(request.contains("Pasos para reproducir:\n1. Abrir\n2. Guardar"));
        assert!(request.contains("Criterios de aceptación:\nGuarda sin errores <3"));
        assert!(request.contains(
            "Referencia en Azure DevOps: https://dev.azure.com/org/proj/_workitems/edit/42"
        ));
        assert!(request.contains("- Documentación: https://example.com/doc"));
        assert!(request
            .contains("Adjuntos en la tarea (no descargados): log completo.txt, captura.png"));

        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].header("authorization"),
            Some(expected_basic(token).as_str())
        );
        assert!(!requests[0].target.contains(token));
    }

    #[tokio::test]
    async fn error_de_red_no_muestra_el_token() {
        let token = "token-sin-servidor";
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let target =
            AzureTarget::with_loopback_base_url("org", "proj", format!("http://{address}"));
        let cancel = CancellationToken::new();
        let error = AzureClient::verify(&target, token, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(error, WorkItemError::Network(_)));
        let message = error.to_string();
        assert!(!message.contains(token));
        assert!(!message.contains(&STANDARD.encode(format!(":{token}"))));
    }
}
