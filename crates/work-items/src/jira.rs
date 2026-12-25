//! Direcciones y cliente de solo lectura de Jira Cloud (API REST v3).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::html::html_to_text;
use crate::http::{
    encode_segment, loopback_base, parse_json, percent_decode, redact_error_with_user,
    send_request, Basic, HttpResponse, Request,
};
use crate::model::{
    suggested_kind_for_type, Provider, WorkItem, WorkItemAttachment, WorkItemError, WorkItemLink,
    WorkItemSummary,
};

const INVALID_TARGET_MESSAGE: &str =
    "Usa la dirección de un proyecto o una tarea de Jira Cloud, como https://equipo.atlassian.net/browse/PROJ-12.";
const CAPTCHA_MESSAGE: &str =
    "Jira pide un CAPTCHA a esta cuenta. Entra en Jira con el navegador y vuelve a intentarlo.";
const UNAUTHORIZED_MESSAGE: &str =
    "Jira rechazó el correo o el token (caducado, no válido o sin permiso de lectura «read:jira-work»).";
const FORBIDDEN_MESSAGE: &str =
    "La cuenta no tiene permiso para leer tareas en este proyecto de Jira.";
const RATE_LIMIT_MESSAGE: &str =
    "Jira ha limitado las peticiones. Espera un momento y vuelve a intentarlo.";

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

impl JiraTarget {
    pub fn web_url(&self) -> String {
        format!(
            "https://{}.atlassian.net/browse/{}",
            self.site, self.project_key
        )
    }

    fn validate(&self) -> Result<(), WorkItemError> {
        if !is_valid_site(&self.site) || !is_valid_project_key(&self.project_key) {
            return Err(invalid_target());
        }
        if let Some(cloud_id) = &self.cloud_id {
            if !is_valid_cloud_id(cloud_id) {
                return Err(invalid_target());
            }
        }
        if let Some(base) = &self.base_url {
            if loopback_base(base).is_none() {
                return Err(invalid_target());
            }
        }
        Ok(())
    }

    fn site_root(&self) -> Result<String, WorkItemError> {
        match &self.base_url {
            Some(base) => loopback_base(base).ok_or_else(invalid_target),
            None => Ok(format!("https://{}.atlassian.net", self.site)),
        }
    }

    fn root(&self) -> Result<String, WorkItemError> {
        self.validate()?;
        match &self.cloud_id {
            Some(cloud_id) => {
                if let Some(base) = &self.base_url {
                    let base = loopback_base(base).ok_or_else(invalid_target)?;
                    Ok(format!("{base}/ex/jira/{cloud_id}"))
                } else {
                    Ok(format!("https://api.atlassian.com/ex/jira/{cloud_id}"))
                }
            }
            None => self.site_root(),
        }
    }
}

fn invalid_target() -> WorkItemError {
    WorkItemError::InvalidTarget(INVALID_TARGET_MESSAGE.to_owned())
}

fn is_valid_site(site: &str) -> bool {
    !site.is_empty()
        && !site.starts_with('-')
        && !site.ends_with('-')
        && site
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn is_valid_project_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    bytes.len() >= 2
        && bytes[0].is_ascii_uppercase()
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || *byte == b'_')
}

fn is_valid_cloud_id(cloud_id: &str) -> bool {
    !cloud_id.is_empty()
        && cloud_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn parse_key_number(text: &str) -> Option<String> {
    let upper = text.trim().to_ascii_uppercase();
    let (key, number) = upper.split_once('-')?;
    if !is_valid_project_key(key)
        || number.is_empty()
        || !number.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    Some(format!("{key}-{number}"))
}

fn project_key_from_browse(segment: &str) -> Option<String> {
    let upper = segment.trim().to_ascii_uppercase();
    if is_valid_project_key(&upper) {
        return Some(upper);
    }
    let reference = parse_key_number(&upper)?;
    reference.split_once('-').map(|(key, _)| key.to_owned())
}

fn project_key_from_path(path: &str) -> Option<String> {
    let segments = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(percent_decode)
        .collect::<Option<Vec<_>>>()?;
    for (index, segment) in segments.iter().enumerate() {
        if segment.eq_ignore_ascii_case("browse") {
            if let Some(next) = segments.get(index + 1) {
                if let Some(key) = project_key_from_browse(next) {
                    return Some(key);
                }
            }
        }
        if segment.eq_ignore_ascii_case("projects") {
            if let Some(next) = segments.get(index + 1) {
                let candidate = next.to_ascii_uppercase();
                if is_valid_project_key(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// Interpreta una dirección de proyecto o tarea de Jira Cloud.
pub fn parse_jira_url(input: &str) -> Result<(String, String), WorkItemError> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(invalid_target());
    }
    let scheme_end = trimmed.find("://").ok_or_else(invalid_target)?;
    if !trimmed[..scheme_end].eq_ignore_ascii_case("https") {
        return Err(invalid_target());
    }
    let authority_end = trimmed[scheme_end + 3..]
        .find(['/', '?', '#'])
        .map(|index| scheme_end + 3 + index)
        .unwrap_or(trimmed.len());
    let authority = &trimmed[scheme_end + 3..authority_end];
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return Err(invalid_target());
    }
    let url = Url::parse(trimmed).map_err(|_| invalid_target())?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid_target());
    }
    let host = url
        .host_str()
        .ok_or_else(invalid_target)?
        .to_ascii_lowercase();
    let site = host
        .strip_suffix(".atlassian.net")
        .ok_or_else(invalid_target)?;
    if site.contains('.') || !is_valid_site(site) {
        return Err(invalid_target());
    }
    let key = project_key_from_path(url.path()).ok_or_else(invalid_target)?;
    Ok((site.to_owned(), key))
}

fn is_positive_digits(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && text.parse::<u64>().is_ok_and(|value| value > 0)
}

fn reference_from_url(target: &JiraTarget, input: &str) -> Option<String> {
    let url = Url::parse(input).ok()?;
    let expected_host = format!("{}.atlassian.net", target.site);
    if url.scheme() != "https"
        || !url
            .host_str()
            .is_some_and(|host| host.eq_ignore_ascii_case(&expected_host))
    {
        return None;
    }
    let segments = url
        .path()
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    for (index, segment) in segments.iter().enumerate() {
        if segment.eq_ignore_ascii_case("browse") {
            if let Some(next) = segments.get(index + 1) {
                if let Some(decoded) = percent_decode(next) {
                    if let Some(reference) = parse_key_number(&decoded) {
                        return Some(reference);
                    }
                }
            }
        }
    }
    for (name, value) in url.query_pairs() {
        if name.eq_ignore_ascii_case("selectedIssue") {
            if let Some(reference) = parse_key_number(value.trim()) {
                return Some(reference);
            }
        }
    }
    None
}

fn direct_reference(target: &JiraTarget, query: &str) -> Option<String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(digits) = trimmed.strip_prefix('#') {
        if is_positive_digits(digits) {
            return Some(format!("{}-{}", target.project_key, digits));
        }
    }
    if is_positive_digits(trimmed) {
        return Some(format!("{}-{}", target.project_key, trimmed));
    }
    if let Some(reference) = parse_key_number(trimmed) {
        // «UTF-8» o «SHA-256» parecen claves: si no son de este proyecto, son texto.
        let own = reference
            .split_once('-')
            .is_some_and(|(key, _)| key == target.project_key);
        return own.then_some(reference);
    }
    reference_from_url(target, trimmed)
}

/// Un número es el identificador interno que da Jira, no el número de la clave.
fn normalize_reference(reference: &str) -> Result<String, WorkItemError> {
    let trimmed = reference.trim();
    if is_positive_digits(trimmed) {
        return Ok(trimmed.to_owned());
    }
    parse_key_number(trimmed).ok_or_else(invalid_target)
}

fn sanitize_search_text(input: &str) -> String {
    let replaced = input
        .chars()
        .map(|character| match character {
            '+' | '-' | '&' | '|' | '!' | '(' | ')' | '{' | '}' | '[' | ']' | '^' | '~' | '*'
            | '?' | '\\' | '/' | ':' | '"' => ' ',
            control if control.is_control() => ' ',
            other => other,
        })
        .collect::<String>();
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn build_jql(project_key: &str, text: Option<&str>, include_closed: bool) -> String {
    let mut jql = format!("project = \"{project_key}\"");
    if !include_closed {
        jql.push_str(" AND statusCategory != Done");
    }
    if let Some(text) = text {
        jql.push_str(&format!(" AND summary ~ \"{text}*\""));
    }
    jql.push_str(" ORDER BY updated DESC");
    jql
}

fn browse_url(site: &str, key: &str) -> String {
    format!(
        "https://{site}.atlassian.net/browse/{}",
        encode_segment(key)
    )
}

enum NotFoundScope<'a> {
    Project(&'a str),
    Item(&'a str),
}

fn check_status(
    response: &HttpResponse,
    not_found: &NotFoundScope<'_>,
) -> Result<(), WorkItemError> {
    if response.login_reason.contains("AUTHENTICATION_DENIED") {
        return Err(WorkItemError::Unauthorized(CAPTCHA_MESSAGE.to_owned()));
    }
    if response.status == 401
        || response.login_reason.contains("AUTHENTICATED_FAILED")
        || (response.status == 200 && response.body.trim_start().starts_with('<'))
    {
        return Err(WorkItemError::Unauthorized(UNAUTHORIZED_MESSAGE.to_owned()));
    }
    match response.status {
        403 => Err(WorkItemError::Forbidden(FORBIDDEN_MESSAGE.to_owned())),
        404 => Err(WorkItemError::NotFound(match not_found {
            NotFoundScope::Project(key) => {
                format!("No se encontró el proyecto {key} en Jira o la cuenta no puede verlo.")
            }
            NotFoundScope::Item(key) => {
                format!("No existe la tarea {key} o la cuenta no puede verla.")
            }
        })),
        429 => Err(WorkItemError::Other(RATE_LIMIT_MESSAGE.to_owned())),
        status if (300..400).contains(&status) => Err(WorkItemError::Other(format!(
            "Jira respondió con una redirección inesperada (HTTP {status})."
        ))),
        status if status != 200 => Err(WorkItemError::Other(format!(
            "Jira respondió con un error inesperado (HTTP {status})."
        ))),
        _ => Ok(()),
    }
}

fn non_empty_str(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn issue_id(value: &Value) -> Option<u64> {
    match value.get("id")? {
        Value::String(text) => text.trim().parse().ok(),
        Value::Number(number) => number.as_u64(),
        _ => None,
    }
}

struct CoreFields {
    title: String,
    item_type: String,
    state: String,
    assigned_to: Option<String>,
}

fn core_fields(fields: Option<&Value>) -> CoreFields {
    let title = fields
        .and_then(|fields| fields.get("summary"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let item_type = fields
        .and_then(|fields| fields.get("issuetype"))
        .and_then(|value| value.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let state = fields
        .and_then(|fields| fields.get("status"))
        .and_then(|value| value.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let assigned_to = fields
        .and_then(|fields| fields.get("assignee"))
        .and_then(|value| match value {
            Value::String(text) => Some(text.as_str()),
            Value::Object(object) => object.get("displayName").and_then(Value::as_str),
            _ => None,
        })
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    CoreFields {
        title,
        item_type,
        state,
        assigned_to,
    }
}

fn rendered_or_field_text(value: &Value, field_id: &str) -> Option<String> {
    if let Some(html) = value
        .get("renderedFields")
        .and_then(|rendered| rendered.get(field_id))
        .and_then(Value::as_str)
    {
        if !html.trim().is_empty() {
            return Some(html.to_owned());
        }
    }
    value
        .get("fields")
        .and_then(|fields| fields.get(field_id))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn custom_field_ids(value: &Value) -> (Option<String>, Option<String>) {
    let mut acceptance = None;
    let mut steps = None;
    if let Some(names) = value.get("names").and_then(Value::as_object) {
        for (field_id, name) in names {
            let Some(name) = name.as_str() else {
                continue;
            };
            let normalized = name.trim().to_lowercase();
            if matches!(
                normalized.as_str(),
                "acceptance criteria" | "criterios de aceptación" | "criterios de aceptacion"
            ) {
                if acceptance.is_none() {
                    acceptance = Some(field_id.clone());
                }
            } else if matches!(
                normalized.as_str(),
                "steps to reproduce" | "pasos para reproducir"
            ) && steps.is_none()
            {
                steps = Some(field_id.clone());
            }
        }
    }
    (acceptance, steps)
}

fn linked_item(issue: &Value, relation: Option<&str>, site: &str) -> Option<WorkItemLink> {
    let key = non_empty_str(issue.get("key"))?;
    let summary = issue
        .pointer("/fields/summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let relation = relation.map(str::trim).unwrap_or("");
    let label = if relation.is_empty() {
        format!("{key}: {summary}")
    } else {
        format!("{relation} {key}: {summary}")
    };
    Some(WorkItemLink {
        label,
        url: browse_url(site, key),
    })
}

fn parse_links(fields: Option<&Value>, target: &JiraTarget) -> Vec<WorkItemLink> {
    let mut links = Vec::new();
    if let Some(parent) = fields.and_then(|fields| fields.get("parent")) {
        if let Some(key) = non_empty_str(parent.get("key")) {
            let summary = parent
                .pointer("/fields/summary")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let label = if summary.is_empty() {
                "Tarea superior".to_owned()
            } else {
                format!("Tarea superior: {summary}")
            };
            links.push(WorkItemLink {
                label,
                url: browse_url(&target.site, key),
            });
        }
    }
    if let Some(issue_links) = fields
        .and_then(|fields| fields.get("issuelinks"))
        .and_then(Value::as_array)
    {
        for link in issue_links {
            let link_type = link.get("type");
            if let Some(issue) = link.get("inwardIssue") {
                let relation = link_type
                    .and_then(|value| value.get("inward"))
                    .and_then(Value::as_str);
                if let Some(item) = linked_item(issue, relation, &target.site) {
                    links.push(item);
                }
            }
            if let Some(issue) = link.get("outwardIssue") {
                let relation = link_type
                    .and_then(|value| value.get("outward"))
                    .and_then(Value::as_str);
                if let Some(item) = linked_item(issue, relation, &target.site) {
                    links.push(item);
                }
            }
        }
    }
    links
}

fn normalize_item(value: &Value, target: &JiraTarget, fallback_key: &str) -> WorkItem {
    let fields = value.get("fields");
    let core = core_fields(fields);
    let id = issue_id(value).unwrap_or(0);
    let key = non_empty_str(value.get("key"))
        .map(str::to_owned)
        .unwrap_or_else(|| fallback_key.to_owned());
    let mut description = rendered_or_field_text(value, "description")
        .map(|text| html_to_text(&text))
        .unwrap_or_default();
    if let Some(environment_text) = rendered_or_field_text(value, "environment") {
        let environment = html_to_text(&environment_text);
        if !environment.is_empty() {
            if !description.is_empty() {
                description.push_str("\n\n");
            }
            description.push_str("Entorno:\n");
            description.push_str(&environment);
        }
    }
    let (acceptance_id, steps_id) = custom_field_ids(value);
    let acceptance_criteria = acceptance_id
        .as_deref()
        .and_then(|field_id| rendered_or_field_text(value, field_id))
        .map(|text| html_to_text(&text))
        .unwrap_or_default();
    let repro_steps = steps_id
        .as_deref()
        .and_then(|field_id| rendered_or_field_text(value, field_id))
        .map(|text| html_to_text(&text))
        .unwrap_or_default();
    let tags = fields
        .and_then(|fields| fields.get("labels"))
        .and_then(Value::as_array)
        .map(|labels| {
            labels
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let attachments = fields
        .and_then(|fields| fields.get("attachment"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|attachment| {
                    let name = non_empty_str(attachment.get("filename"))?;
                    Some(WorkItemAttachment {
                        name: name.to_owned(),
                        size_bytes: attachment.get("size").and_then(Value::as_u64),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let links = parse_links(fields, target);
    let web_url = browse_url(&target.site, &key);
    let suggested_kind = suggested_kind_for_type(&core.item_type);

    WorkItem {
        provider: Provider::Jira,
        id,
        key,
        title: core.title,
        item_type: core.item_type,
        state: core.state,
        assigned_to: core.assigned_to,
        suggested_kind,
        description,
        repro_steps,
        acceptance_criteria,
        tags,
        web_url,
        links,
        attachments,
    }
}

fn summary_from_item(item: WorkItem) -> WorkItemSummary {
    WorkItemSummary {
        id: item.id,
        key: item.key,
        title: item.title,
        item_type: item.item_type,
        state: item.state,
        assigned_to: item.assigned_to,
        suggested_kind: item.suggested_kind,
        web_url: item.web_url,
    }
}

fn summary_from_issue(value: &Value, target: &JiraTarget) -> Option<WorkItemSummary> {
    let id = issue_id(value)?;
    let key = non_empty_str(value.get("key"))?.to_owned();
    let fields = value.get("fields");
    let core = core_fields(fields);
    let suggested_kind = suggested_kind_for_type(&core.item_type);
    Some(WorkItemSummary {
        id,
        web_url: browse_url(&target.site, &key),
        key,
        title: core.title,
        item_type: core.item_type,
        state: core.state,
        assigned_to: core.assigned_to,
        suggested_kind,
    })
}

/// Cliente de solo lectura para la API REST v3 de Jira Cloud.
#[derive(Debug, Clone, Copy, Default)]
pub struct JiraClient;

impl JiraClient {
    /// Comprueba que la cuenta puede leer el proyecto.
    pub async fn connect(
        target: &JiraTarget,
        token: &str,
        cancel: &CancellationToken,
    ) -> Result<JiraTarget, WorkItemError> {
        connect_inner(target, token, cancel)
            .await
            .map_err(|error| redact_error_with_user(error, &target.email, token))
    }

    /// Lee y normaliza una tarea por su identificador interno o su clave.
    pub async fn get_item(
        target: &JiraTarget,
        token: &str,
        reference: &str,
        cancel: &CancellationToken,
    ) -> Result<WorkItem, WorkItemError> {
        get_item_inner(target, token, reference, cancel)
            .await
            .map_err(|error| redact_error_with_user(error, &target.email, token))
    }

    /// Busca tareas por texto o va directo a una clave, número o enlace.
    pub async fn search(
        target: &JiraTarget,
        token: &str,
        query: &str,
        include_closed: bool,
        cancel: &CancellationToken,
    ) -> Result<Vec<WorkItemSummary>, WorkItemError> {
        search_inner(target, token, query, include_closed, cancel)
            .await
            .map_err(|error| redact_error_with_user(error, &target.email, token))
    }
}

fn jira_request<'a>(
    url: &'a str,
    email: &'a str,
    token: &'a str,
    body: Option<&'a str>,
) -> Request<'a> {
    Request {
        provider: Provider::Jira,
        url,
        basic: Some(Basic { user: email, token }),
        body,
    }
}

async fn check_project(
    target: &JiraTarget,
    token: &str,
    cancel: &CancellationToken,
) -> Result<(), WorkItemError> {
    let root = target.root()?;
    let url = format!(
        "{root}/rest/api/3/project/{}",
        encode_segment(&target.project_key)
    );
    let response = send_request(jira_request(&url, &target.email, token, None), cancel).await?;
    check_status(&response, &NotFoundScope::Project(&target.project_key))?;
    parse_json(&response.body, Provider::Jira, UNAUTHORIZED_MESSAGE)?;
    Ok(())
}

async fn fetch_cloud_id(
    target: &JiraTarget,
    cancel: &CancellationToken,
) -> Result<Option<String>, WorkItemError> {
    let base = target.site_root()?;
    let url = format!("{base}/_edge/tenant_info");
    let response = match send_request(
        Request {
            provider: Provider::Jira,
            url: &url,
            basic: None,
            body: None,
        },
        cancel,
    )
    .await
    {
        Ok(response) => response,
        Err(WorkItemError::Cancelled) => return Err(WorkItemError::Cancelled),
        Err(_) => return Ok(None),
    };
    if response.status != 200 || response.body.trim_start().starts_with('<') {
        return Ok(None);
    }
    let Ok(value) = serde_json::from_str::<Value>(&response.body) else {
        return Ok(None);
    };
    let Some(cloud_id) = value.get("cloudId").and_then(Value::as_str).map(str::trim) else {
        return Ok(None);
    };
    if !is_valid_cloud_id(cloud_id) {
        return Ok(None);
    }
    Ok(Some(cloud_id.to_owned()))
}

async fn connect_inner(
    target: &JiraTarget,
    token: &str,
    cancel: &CancellationToken,
) -> Result<JiraTarget, WorkItemError> {
    target.validate()?;
    let first_error = match check_project(target, token, cancel).await {
        Ok(()) => return Ok(target.clone()),
        Err(error) => error,
    };
    let is_unauthorized = matches!(&first_error, WorkItemError::Unauthorized(_));
    let is_captcha = matches!(
        &first_error,
        WorkItemError::Unauthorized(message) if message == CAPTCHA_MESSAGE
    );
    if !is_unauthorized || is_captcha || target.cloud_id.is_some() {
        return Err(first_error);
    }
    let Some(cloud_id) = fetch_cloud_id(target, cancel).await? else {
        return Err(first_error);
    };
    let mut retry = target.clone();
    retry.cloud_id = Some(cloud_id);
    match check_project(&retry, token, cancel).await {
        Ok(()) => Ok(retry),
        Err(_) => Err(first_error),
    }
}

async fn get_item_inner(
    target: &JiraTarget,
    token: &str,
    reference: &str,
    cancel: &CancellationToken,
) -> Result<WorkItem, WorkItemError> {
    target.validate()?;
    let normalized = normalize_reference(reference)?;
    let root = target.root()?;
    let url = format!(
        "{root}/rest/api/3/issue/{}?fields=*all,-comment,-worklog&expand=renderedFields,names",
        encode_segment(&normalized)
    );
    let response = send_request(jira_request(&url, &target.email, token, None), cancel).await?;
    check_status(&response, &NotFoundScope::Item(&normalized))?;
    let value = parse_json(&response.body, Provider::Jira, UNAUTHORIZED_MESSAGE)?;
    Ok(normalize_item(&value, target, &normalized))
}

async fn search_inner(
    target: &JiraTarget,
    token: &str,
    query: &str,
    include_closed: bool,
    cancel: &CancellationToken,
) -> Result<Vec<WorkItemSummary>, WorkItemError> {
    target.validate()?;
    if let Some(reference) = direct_reference(target, query) {
        let key = reference.split_once('-').map(|(key, _)| key).unwrap_or("");
        if key != target.project_key {
            return Ok(Vec::new());
        }
        return match get_item_inner(target, token, &reference, cancel).await {
            Ok(item) => Ok(vec![summary_from_item(item)]),
            Err(WorkItemError::NotFound(_)) => Ok(Vec::new()),
            Err(error) => Err(error),
        };
    }

    let trimmed = query.trim();
    let text = if trimmed.is_empty() {
        None
    } else {
        let sanitized = sanitize_search_text(trimmed);
        if sanitized.is_empty() {
            return Ok(Vec::new());
        }
        Some(sanitized)
    };
    let jql = build_jql(&target.project_key, text.as_deref(), include_closed);
    let root = target.root()?;
    let url = format!(
        "{root}/rest/api/3/search/jql?jql={}&maxResults=30&fields=summary,issuetype,status,assignee",
        encode_segment(&jql)
    );
    let response = send_request(jira_request(&url, &target.email, token, None), cancel).await?;
    check_status(&response, &NotFoundScope::Project(&target.project_key))?;
    let value = parse_json(&response.body, Provider::Jira, UNAUTHORIZED_MESSAGE)?;
    Ok(value
        .get("issues")
        .and_then(Value::as_array)
        .map(|issues| {
            issues
                .iter()
                .filter_map(|issue| summary_from_issue(issue, target))
                .collect()
        })
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashMap;

    use base64::engine::general_purpose::STANDARD;
    use base64::Engine as _;
    use serde_json::json;
    use tokio::net::TcpListener;

    use crate::model::SuggestedKind;
    use crate::test_support::{html_response, json_response, TestServer};

    fn target(base_url: Option<&str>) -> JiraTarget {
        JiraTarget {
            site: "equipo".to_owned(),
            project_key: "PROJ".to_owned(),
            email: "ada@example.com".to_owned(),
            cloud_id: None,
            base_url: base_url.map(str::to_owned),
        }
    }

    fn expected_basic(email: &str, token: &str) -> String {
        format!("Basic {}", STANDARD.encode(format!("{email}:{token}")))
    }

    fn json_with_login(
        status: u16,
        login_reason: &str,
        body: Value,
    ) -> (u16, Vec<(String, String)>, String) {
        (
            status,
            vec![
                ("Content-Type".to_owned(), "application/json".to_owned()),
                ("x-seraph-loginreason".to_owned(), login_reason.to_owned()),
            ],
            body.to_string(),
        )
    }

    fn query_params(request_target: &str) -> HashMap<String, String> {
        let url = Url::parse(&format!("http://localhost{request_target}")).unwrap();
        url.query_pairs().into_owned().collect()
    }

    fn sample_issue() -> Value {
        json!({
            "id": "10042",
            "key": "PROJ-12",
            "self": "https://evil.example/issue/10042",
            "fields": {
                "summary": "Error al guardar",
                "issuetype": { "name": "Error" },
                "status": { "name": "En curso" },
                "assignee": { "displayName": "Ada Lovelace" },
                "labels": ["app", "urgente"],
                "attachment": [
                    { "filename": "log completo.txt", "size": 2048 },
                    { "filename": "captura.png" }
                ],
                "parent": {
                    "key": "PROJ-1",
                    "fields": { "summary": "Superior" }
                },
                "issuelinks": [
                    {
                        "type": { "name": "Blocks", "inward": "está bloqueada por", "outward": "bloquea" },
                        "inwardIssue": { "key": "PROJ-2", "fields": { "summary": "Bloqueante" } }
                    },
                    {
                        "type": { "name": "Relates", "inward": "es bloqueada por", "outward": "bloquea" },
                        "outwardIssue": { "key": "PROJ-3", "fields": { "summary": "Relacionada" } }
                    }
                ]
            },
            "renderedFields": {
                "description": "<div>No guarda &amp; pierde datos.<br>Usa <code>Ctrl+S</code>.</div>",
                "environment": "<p>Producción</p>",
                "customfield_100": "<p>Guarda sin errores &lt;3</p>",
                "customfield_200": "<ol><li>Abrir</li><li>Guardar</li></ol>"
            },
            "names": {
                "customfield_100": "  Criterios de aceptación ",
                "customfield_200": "Pasos para reproducir",
                "customfield_300": "Campo cualquiera"
            }
        })
    }

    #[test]
    fn interpreta_direcciones_validas() {
        let cases = [
            (
                "https://equipo.atlassian.net/browse/PROJ-12",
                "equipo",
                "PROJ",
            ),
            (
                "https://Equipo.Atlassian.Net/browse/proj-12",
                "equipo",
                "PROJ",
            ),
            (
                "https://mi-equipo-2.atlassian.net/browse/AB_1-3",
                "mi-equipo-2",
                "AB_1",
            ),
            ("https://equipo.atlassian.net/browse/PROJ", "equipo", "PROJ"),
            (
                "https://equipo.atlassian.net/projects/PROJ",
                "equipo",
                "PROJ",
            ),
            (
                "https://equipo.atlassian.net/projects/PROJ/boards/1",
                "equipo",
                "PROJ",
            ),
            (
                "https://equipo.atlassian.net/jira/software/projects/PROJ/boards/1",
                "equipo",
                "PROJ",
            ),
            (
                "https://equipo.atlassian.net/jira/software/c/projects/PROJ/queues/1",
                "equipo",
                "PROJ",
            ),
            (
                "https://equipo.atlassian.net/jira/core/projects/PROJ/board",
                "equipo",
                "PROJ",
            ),
            (
                "https://equipo.atlassian.net/jira/servicedesk/projects/PROJ/queues/1",
                "equipo",
                "PROJ",
            ),
            (
                "https://equipo.atlassian.net/browse/PROJ-12?atlOrigin=abc#frag",
                "equipo",
                "PROJ",
            ),
        ];
        for (input, site, key) in cases {
            let (got_site, got_key) = parse_jira_url(input).unwrap();
            assert_eq!(
                (got_site.as_str(), got_key.as_str()),
                (site, key),
                "{input}"
            );
        }
    }

    #[test]
    fn rechaza_direcciones_ajenas_o_inseguras() {
        let invalid = [
            "",
            "   ",
            "http://equipo.atlassian.net/browse/PROJ-12",
            "https://equipo.atlassian.net:444/browse/PROJ-12",
            "https://equipo.atlassian.net:443/browse/PROJ-12",
            "https://user:pass@equipo.atlassian.net/browse/PROJ-12",
            "https://evil.example/browse/PROJ-12",
            "https://equipo.atlassian.net.evil/browse/PROJ-12",
            "https://a.equipo.atlassian.net/browse/PROJ-12",
            "https://-equipo.atlassian.net/browse/PROJ-12",
            "https://equipo-.atlassian.net/browse/PROJ-12",
            "https://equipo_x.atlassian.net/browse/PROJ-12",
            "https://equipo.atlassian.net/",
            "https://equipo.atlassian.net/browse/1PROJ-12",
            "https://equipo.atlassian.net/browse/P",
            "https://equipo.atlassian.net/browse/PROJ-ABC",
            "ftp://equipo.atlassian.net/browse/PROJ-12",
        ];
        for value in invalid {
            let error = parse_jira_url(value).unwrap_err();
            assert_eq!(error, invalid_target(), "debería rechazar {value:?}");
        }
    }

    #[test]
    fn objetivo_de_jira_serializa_y_calcula_su_direccion_web() {
        let plain = target(None);
        assert_eq!(plain.web_url(), "https://equipo.atlassian.net/browse/PROJ");
        let value = serde_json::to_value(&plain).unwrap();
        assert_eq!(value["site"], "equipo");
        assert_eq!(value["projectKey"], "PROJ");
        assert_eq!(value["email"], "ada@example.com");
        assert!(value.get("cloudId").is_none());
        assert!(value.get("baseUrl").is_none());

        let parsed: JiraTarget = serde_json::from_value(json!({
            "site": "equipo",
            "projectKey": "PROJ",
            "email": "ada@example.com"
        }))
        .unwrap();
        assert_eq!(parsed, plain);

        let full = JiraTarget {
            cloud_id: Some("cloud-123".to_owned()),
            base_url: Some("http://127.0.0.1:9".to_owned()),
            ..plain
        };
        let value = serde_json::to_value(&full).unwrap();
        assert_eq!(value["cloudId"], "cloud-123");
        assert_eq!(value["baseUrl"], "http://127.0.0.1:9");
    }

    #[tokio::test]
    async fn conecta_directamente_al_sitio() {
        let token = "token-jira-directo";
        let basic = expected_basic("ada@example.com", token);
        let expected = basic.clone();
        let server = TestServer::start(move |request| {
            if request.method == "GET"
                && request.target == "/rest/api/3/project/PROJ"
                && request.header("authorization") == Some(expected.as_str())
            {
                json_response(200, json!({ "key": "PROJ" }))
            } else {
                json_response(401, json!({}))
            }
        })
        .await;
        let target = target(Some(&server.base_url));
        let cancel = CancellationToken::new();
        let connected = JiraClient::connect(&target, token, &cancel).await.unwrap();
        assert_eq!(connected, target);

        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[0].target, "/rest/api/3/project/PROJ");
        assert_eq!(requests[0].header("authorization"), Some(basic.as_str()));
        assert!(requests[0]
            .header("accept")
            .is_some_and(|value| value.contains("application/json")));
    }

    #[tokio::test]
    async fn conecta_con_token_acotado_por_tenant_info_sin_credenciales() {
        let token = "token-jira-acotado";
        let basic = expected_basic("ada@example.com", token);
        let expected = basic.clone();
        let server = TestServer::start(move |request| {
            match (request.method.as_str(), request.target.as_str()) {
                ("GET", "/rest/api/3/project/PROJ") => json_response(401, json!({})),
                ("GET", "/_edge/tenant_info") => {
                    if request.header("authorization").is_some() {
                        json_response(500, json!({}))
                    } else {
                        json_response(200, json!({ "cloudId": "cloud-123" }))
                    }
                }
                ("GET", "/ex/jira/cloud-123/rest/api/3/project/PROJ") => {
                    if request.header("authorization") == Some(expected.as_str()) {
                        json_response(200, json!({ "key": "PROJ" }))
                    } else {
                        json_response(401, json!({}))
                    }
                }
                _ => json_response(404, json!({})),
            }
        })
        .await;
        let target = target(Some(&server.base_url));
        let cancel = CancellationToken::new();
        let connected = JiraClient::connect(&target, token, &cancel).await.unwrap();
        assert_eq!(connected.cloud_id.as_deref(), Some("cloud-123"));
        assert_eq!(connected.site, target.site);
        assert_eq!(connected.project_key, target.project_key);
        assert_eq!(connected.base_url, target.base_url);

        let requests = server.requests();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0].target, "/rest/api/3/project/PROJ");
        assert_eq!(requests[0].header("authorization"), Some(basic.as_str()));
        assert_eq!(requests[1].method, "GET");
        assert_eq!(requests[1].target, "/_edge/tenant_info");
        assert_eq!(requests[1].header("authorization"), None);
        assert_eq!(
            requests[2].target,
            "/ex/jira/cloud-123/rest/api/3/project/PROJ"
        );
        assert_eq!(requests[2].header("authorization"), Some(basic.as_str()));
    }

    #[tokio::test]
    async fn si_falla_tenant_info_devuelve_el_primer_error() {
        let token = "token-jira-tenant";
        let server = TestServer::start(|request| {
            if request.target == "/_edge/tenant_info" {
                json_response(500, json!({}))
            } else {
                json_response(401, json!({}))
            }
        })
        .await;
        let target = target(Some(&server.base_url));
        let cancel = CancellationToken::new();
        let error = JiraClient::connect(&target, token, &cancel)
            .await
            .unwrap_err();
        assert_eq!(
            error,
            WorkItemError::Unauthorized(UNAUTHORIZED_MESSAGE.to_owned())
        );
        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].target, "/_edge/tenant_info");
    }

    #[tokio::test]
    async fn no_pide_tenant_info_ante_captcha_ni_otros_errores() {
        let token = "token-jira-captcha";
        let cancel = CancellationToken::new();

        let captcha_server = TestServer::start(|_| {
            json_with_login(200, "AUTHENTICATION_DENIED", json!({ "key": "PROJ" }))
        })
        .await;
        let captcha_target = target(Some(&captcha_server.base_url));
        let error = JiraClient::connect(&captcha_target, token, &cancel)
            .await
            .unwrap_err();
        assert_eq!(
            error,
            WorkItemError::Unauthorized(CAPTCHA_MESSAGE.to_owned())
        );
        assert_eq!(captcha_server.requests().len(), 1);

        for status in [403_u16, 404_u16] {
            let server = TestServer::start(move |_| json_response(status, json!({}))).await;
            let target = target(Some(&server.base_url));
            let error = JiraClient::connect(&target, token, &cancel)
                .await
                .unwrap_err();
            if status == 403 {
                assert_eq!(
                    error,
                    WorkItemError::Forbidden(FORBIDDEN_MESSAGE.to_owned())
                );
            } else {
                assert_eq!(
                    error,
                    WorkItemError::NotFound(
                        "No se encontró el proyecto PROJ en Jira o la cuenta no puede verlo."
                            .to_owned()
                    )
                );
            }
            assert_eq!(server.requests().len(), 1, "{status}");
        }
    }

    #[tokio::test]
    async fn credencial_mala_con_estado_200_es_unauthorized_en_las_tres_operaciones() {
        let token = "token-jira-anonimo";
        let cancel = CancellationToken::new();
        let server = TestServer::start(|_| {
            json_with_login(200, "AUTHENTICATED_FAILED", json!({ "issues": [] }))
        })
        .await;
        let main_target = target(Some(&server.base_url));
        let expected = WorkItemError::Unauthorized(UNAUTHORIZED_MESSAGE.to_owned());

        assert_eq!(
            JiraClient::connect(&main_target, token, &cancel)
                .await
                .unwrap_err(),
            expected
        );
        assert_eq!(
            JiraClient::get_item(&main_target, token, "PROJ-12", &cancel)
                .await
                .unwrap_err(),
            expected
        );
        assert_eq!(
            JiraClient::search(&main_target, token, "hola", false, &cancel)
                .await
                .unwrap_err(),
            expected
        );

        let server_404 =
            TestServer::start(|_| json_with_login(404, "AUTHENTICATED_FAILED", json!({}))).await;
        let target_404 = target(Some(&server_404.base_url));
        assert_eq!(
            JiraClient::get_item(&target_404, token, "PROJ-12", &cancel)
                .await
                .unwrap_err(),
            expected
        );
        assert_eq!(
            JiraClient::search(&target_404, token, "hola", false, &cancel)
                .await
                .unwrap_err(),
            expected
        );
    }

    #[tokio::test]
    async fn clasifica_los_estados_de_error() {
        let token = "token-jira-estados";
        let cancel = CancellationToken::new();

        async fn item_error(
            server: TestServer,
            token: &str,
            cancel: &CancellationToken,
        ) -> WorkItemError {
            let target = target(Some(&server.base_url));
            JiraClient::get_item(&target, token, "PROJ-12", cancel)
                .await
                .unwrap_err()
        }

        let server_401 = TestServer::start(|_| json_response(401, json!({}))).await;
        assert_eq!(
            item_error(server_401, token, &cancel).await,
            WorkItemError::Unauthorized(UNAUTHORIZED_MESSAGE.to_owned())
        );

        let server_html = TestServer::start(|_| html_response(200, "  <html>login</html>")).await;
        assert_eq!(
            item_error(server_html, token, &cancel).await,
            WorkItemError::Unauthorized(UNAUTHORIZED_MESSAGE.to_owned())
        );

        let server_403 = TestServer::start(|_| json_response(403, json!({}))).await;
        assert_eq!(
            item_error(server_403, token, &cancel).await,
            WorkItemError::Forbidden(FORBIDDEN_MESSAGE.to_owned())
        );

        let server_404 = TestServer::start(|_| json_response(404, json!({}))).await;
        assert_eq!(
            item_error(server_404, token, &cancel).await,
            WorkItemError::NotFound(
                "No existe la tarea PROJ-12 o la cuenta no puede verla.".to_owned()
            )
        );

        let server_429 = TestServer::start(|_| json_response(429, json!({}))).await;
        assert_eq!(
            item_error(server_429, token, &cancel).await,
            WorkItemError::Other(RATE_LIMIT_MESSAGE.to_owned())
        );

        let server_302 = TestServer::start(|_| {
            (
                302,
                vec![(
                    "Location".to_owned(),
                    "https://equipo.atlassian.net/otro".to_owned(),
                )],
                String::new(),
            )
        })
        .await;
        assert_eq!(
            item_error(server_302, token, &cancel).await,
            WorkItemError::Other(
                "Jira respondió con una redirección inesperada (HTTP 302).".to_owned()
            )
        );

        let server_500 = TestServer::start(|_| json_response(500, json!({}))).await;
        assert_eq!(
            item_error(server_500, token, &cancel).await,
            WorkItemError::Other("Jira respondió con un error inesperado (HTTP 500).".to_owned())
        );

        let server_invalid = TestServer::start(|_| {
            (
                200,
                vec![("Content-Type".to_owned(), "application/json".to_owned())],
                "no es json".to_owned(),
            )
        })
        .await;
        assert_eq!(
            item_error(server_invalid, token, &cancel).await,
            WorkItemError::Other("Jira devolvió una respuesta que no es JSON válido.".to_owned())
        );

        // El 404 de la búsqueda nombra el proyecto.
        let server_search_404 = TestServer::start(|_| json_response(404, json!({}))).await;
        let target_404 = target(Some(&server_search_404.base_url));
        assert_eq!(
            JiraClient::search(&target_404, token, "hola", false, &cancel)
                .await
                .unwrap_err(),
            WorkItemError::NotFound(
                "No se encontró el proyecto PROJ en Jira o la cuenta no puede verlo.".to_owned()
            )
        );
    }

    #[tokio::test]
    async fn no_sigue_redirecciones_ni_reenvia_credenciales() {
        let token = "token-jira-redireccion";
        let basic = expected_basic("ada@example.com", token);
        let target_server = TestServer::start(|_| json_response(200, json!({}))).await;
        let location = format!("{}/rest/api/3/project/PROJ", target_server.base_url);
        let redirect_server = {
            let location = location.clone();
            TestServer::start(move |request| {
                assert_eq!(request.header("authorization"), Some(basic.as_str()));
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
        let target = target(Some(&redirect_server.base_url));
        let cancel = CancellationToken::new();
        let error = JiraClient::connect(&target, token, &cancel)
            .await
            .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("redirección"), "{message}");
        assert!(!message.contains(token));
        assert!(!message.contains(&STANDARD.encode(format!("ada@example.com:{token}"))));
        assert_eq!(redirect_server.requests().len(), 1);
        assert_eq!(target_server.requests().len(), 0);
    }

    #[tokio::test]
    async fn normaliza_una_tarea_completa() {
        let token = "token-jira-completo";
        let basic = expected_basic("ada@example.com", token);
        let expected = basic.clone();
        let server = TestServer::start(move |request| {
            if request.method == "GET"
                && request.target
                    == "/rest/api/3/issue/PROJ-12?fields=*all,-comment,-worklog&expand=renderedFields,names"
                && request.header("authorization") == Some(expected.as_str())
            {
                json_response(200, sample_issue())
            } else {
                json_response(404, json!({}))
            }
        })
        .await;
        let target = target(Some(&server.base_url));
        let cancel = CancellationToken::new();
        let item = JiraClient::get_item(&target, token, "PROJ-12", &cancel)
            .await
            .unwrap();

        assert_eq!(item.provider, Provider::Jira);
        assert_eq!(item.id, 10042);
        assert_eq!(item.key, "PROJ-12");
        assert_eq!(item.title, "Error al guardar");
        assert_eq!(item.item_type, "Error");
        assert_eq!(item.state, "En curso");
        assert_eq!(item.assigned_to.as_deref(), Some("Ada Lovelace"));
        assert_eq!(item.suggested_kind, SuggestedKind::Bug);
        assert_eq!(
            item.description,
            "No guarda & pierde datos.\nUsa `Ctrl+S`.\n\nEntorno:\nProducción"
        );
        assert_eq!(item.repro_steps, "1. Abrir\n2. Guardar");
        assert_eq!(item.acceptance_criteria, "Guarda sin errores <3");
        assert_eq!(item.tags, vec!["app".to_owned(), "urgente".to_owned()]);
        assert_eq!(item.web_url, "https://equipo.atlassian.net/browse/PROJ-12");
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
                    label: "Tarea superior: Superior".to_owned(),
                    url: "https://equipo.atlassian.net/browse/PROJ-1".to_owned(),
                },
                WorkItemLink {
                    label: "está bloqueada por PROJ-2: Bloqueante".to_owned(),
                    url: "https://equipo.atlassian.net/browse/PROJ-2".to_owned(),
                },
                WorkItemLink {
                    label: "bloquea PROJ-3: Relacionada".to_owned(),
                    url: "https://equipo.atlassian.net/browse/PROJ-3".to_owned(),
                },
            ]
        );

        let request = crate::model::format_as_request(&item);
        assert!(
            request.contains("PROJ-12 (Error): Error al guardar"),
            "{request}"
        );
        assert!(
            request.contains("Referencia en Jira: https://equipo.atlassian.net/browse/PROJ-12"),
            "{request}"
        );

        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].header("authorization"), Some(basic.as_str()));
        assert!(!requests[0].target.contains(token));
    }

    #[tokio::test]
    async fn usa_criterios_y_pasos_en_ingles_o_como_cadena_sin_html() {
        let token = "token-jira-campos";
        let server = TestServer::start(|_| {
            json_response(
                200,
                json!({
                    "id": "10050",
                    "key": "PROJ-20",
                    "fields": {
                        "summary": "Con criterios en inglés",
                        "issuetype": { "name": "Task" },
                        "status": { "name": "Abierta" },
                        "environment": "<p>Staging</p>",
                        "customfield_10": "Acepta con texto plano",
                        "customfield_20": "<p>Paso uno</p>"
                    },
                    "renderedFields": {
                        "description": "<p>Descripción</p>"
                    },
                    "names": {
                        "customfield_10": "Acceptance Criteria",
                        "customfield_20": "steps to reproduce"
                    }
                }),
            )
        })
        .await;
        let target = target(Some(&server.base_url));
        let cancel = CancellationToken::new();
        let item = JiraClient::get_item(&target, token, "PROJ-20", &cancel)
            .await
            .unwrap();

        assert_eq!(item.key, "PROJ-20");
        assert_eq!(item.description, "Descripción\n\nEntorno:\nStaging");
        assert_eq!(item.acceptance_criteria, "Acepta con texto plano");
        assert_eq!(item.repro_steps, "Paso uno");
        assert_eq!(item.suggested_kind, SuggestedKind::Change);
        assert_eq!(
            server.requests()[0].target,
            "/rest/api/3/issue/PROJ-20?fields=*all,-comment,-worklog&expand=renderedFields,names"
        );
    }

    #[tokio::test]
    async fn normaliza_la_referencia_en_get_item() {
        let token = "token-jira-referencia";
        let basic = expected_basic("ada@example.com", token);
        let server = TestServer::start(move |request| {
            let known = ["10042", "PROJ-12"].iter().any(|reference| {
                request.target
                    == format!("/rest/api/3/issue/{reference}?fields=*all,-comment,-worklog&expand=renderedFields,names")
            });
            if known && request.header("authorization") == Some(basic.as_str()) {
                json_response(200, sample_issue())
            } else {
                json_response(404, json!({}))
            }
        })
        .await;
        let target = target(Some(&server.base_url));
        let cancel = CancellationToken::new();
        // Un número es el `id` de Jira: no se convierte en `PROJ-10042`.
        for reference in ["10042", " 10042 ", "proj-12", " PROJ-12 "] {
            let item = JiraClient::get_item(&target, token, reference, &cancel)
                .await
                .unwrap();
            assert_eq!(item.key, "PROJ-12", "{reference}");
        }
        assert_eq!(server.requests().len(), 4);
    }

    #[tokio::test]
    async fn busca_por_texto_sin_salir_de_las_comillas() {
        let token = "token-jira-busqueda";
        let basic = expected_basic("ada@example.com", token);
        let server = TestServer::start(move |request| {
            if request.target.starts_with("/rest/api/3/search/jql?")
                && request.header("authorization") == Some(basic.as_str())
            {
                json_response(
                    200,
                    json!({
                        "issues": [
                            {
                                "id": "10001",
                                "key": "PROJ-7",
                                "self": "https://evil.example/issue/10001",
                                "fields": {
                                    "summary": "Error de guardado",
                                    "issuetype": { "name": "Error" },
                                    "status": { "name": "En curso" },
                                    "assignee": { "displayName": "Ada" }
                                }
                            },
                            {
                                "id": "10002",
                                "key": "PROJ-8",
                                "fields": {
                                    "summary": "Mejora",
                                    "issuetype": { "name": "Task" },
                                    "status": { "name": "Abierta" },
                                    "assignee": null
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
        let target = target(Some(&server.base_url));
        let cancel = CancellationToken::new();
        let results = JiraClient::search(
            &target,
            token,
            "hola \"mundo\" AND (+foo) [x] \\ ok",
            false,
            &cancel,
        )
        .await
        .unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].id, 10001);
        assert_eq!(results[0].key, "PROJ-7");
        assert_eq!(results[0].title, "Error de guardado");
        assert_eq!(results[0].item_type, "Error");
        assert_eq!(results[0].state, "En curso");
        assert_eq!(results[0].assigned_to.as_deref(), Some("Ada"));
        assert_eq!(results[0].suggested_kind, SuggestedKind::Bug);
        assert_eq!(
            results[0].web_url,
            "https://equipo.atlassian.net/browse/PROJ-7"
        );
        assert_eq!(results[1].id, 10002);
        assert_eq!(results[1].key, "PROJ-8");
        assert_eq!(results[1].assigned_to, None);
        assert_eq!(results[1].suggested_kind, SuggestedKind::Change);

        let first = query_params(&server.requests()[0].target);
        assert_eq!(
            first.get("jql").map(String::as_str),
            Some("project = \"PROJ\" AND statusCategory != Done AND summary ~ \"hola mundo AND foo x ok*\" ORDER BY updated DESC")
        );
        assert_eq!(first.get("maxResults").map(String::as_str), Some("30"));
        assert_eq!(
            first.get("fields").map(String::as_str),
            Some("summary,issuetype,status,assignee")
        );

        JiraClient::search(&target, token, "hola", true, &cancel)
            .await
            .unwrap();
        JiraClient::search(&target, token, "   ", false, &cancel)
            .await
            .unwrap();
        JiraClient::search(&target, token, "   ", true, &cancel)
            .await
            .unwrap();
        let requests = server.requests();
        assert_eq!(requests.len(), 4);
        let second = query_params(&requests[1].target);
        assert_eq!(
            second.get("jql").map(String::as_str),
            Some("project = \"PROJ\" AND summary ~ \"hola*\" ORDER BY updated DESC")
        );
        let third = query_params(&requests[2].target);
        assert_eq!(
            third.get("jql").map(String::as_str),
            Some("project = \"PROJ\" AND statusCategory != Done ORDER BY updated DESC")
        );
        let fourth = query_params(&requests[3].target);
        assert_eq!(
            fourth.get("jql").map(String::as_str),
            Some("project = \"PROJ\" ORDER BY updated DESC")
        );
    }

    #[tokio::test]
    async fn texto_que_solo_tiene_simbolos_no_llama_a_jira() {
        let token = "token-jira-simbolos";
        let server = TestServer::start(|_| json_response(200, json!({ "issues": [] }))).await;
        let target = target(Some(&server.base_url));
        let cancel = CancellationToken::new();
        let results = JiraClient::search(&target, token, "\" + * ( ) \\", false, &cancel)
            .await
            .unwrap();
        assert!(results.is_empty());
        assert!(server.requests().is_empty());
    }

    #[tokio::test]
    async fn busca_directamente_por_numero_clave_y_enlace() {
        let token = "token-jira-directo-busqueda";
        let basic = expected_basic("ada@example.com", token);
        let server = TestServer::start(move |request| {
            if request.method == "GET"
                && request.target
                    == "/rest/api/3/issue/PROJ-12?fields=*all,-comment,-worklog&expand=renderedFields,names"
                && request.header("authorization") == Some(basic.as_str())
            {
                json_response(200, sample_issue())
            } else {
                json_response(404, json!({}))
            }
        })
        .await;
        let target = target(Some(&server.base_url));
        let cancel = CancellationToken::new();
        for query in [
            "12",
            "#12",
            "proj-12",
            "https://equipo.atlassian.net/browse/PROJ-12",
            "https://equipo.atlassian.net/jira/software/projects/PROJ/boards/1?selectedIssue=PROJ-12",
        ] {
            let results = JiraClient::search(&target, token, query, false, &cancel)
                .await
                .unwrap();
            assert_eq!(results.len(), 1, "{query}");
            assert_eq!(results[0].id, 10042);
            assert_eq!(results[0].key, "PROJ-12");
            assert_eq!(results[0].title, "Error al guardar");
            assert_eq!(results[0].suggested_kind, SuggestedKind::Bug);
        }
        assert_eq!(server.requests().len(), 5);

        let other = "https://equipo.atlassian.net/browse/OTRO-12";
        let results = JiraClient::search(&target, token, other, false, &cancel)
            .await
            .unwrap();
        assert!(results.is_empty());
        assert_eq!(server.requests().len(), 5);

        let missing = JiraClient::search(&target, token, "PROJ-999", false, &cancel)
            .await
            .unwrap();
        assert!(missing.is_empty());
        assert_eq!(server.requests().len(), 6);
    }

    #[tokio::test]
    async fn lo_que_parece_clave_de_otro_proyecto_se_busca_como_texto() {
        let server = TestServer::start(|_| json_response(200, json!({ "issues": [] }))).await;
        let target = target(Some(&server.base_url));
        JiraClient::search(&target, "token", "UTF-8", true, &CancellationToken::new())
            .await
            .unwrap();
        let request = &server.requests()[0].target;
        assert!(request.starts_with("/rest/api/3/search/jql?"), "{request}");
        assert!(request.contains("UTF%208"), "{request}");
    }

    #[tokio::test]
    async fn rechaza_destino_manipulado_sin_peticion() {
        let server = TestServer::start(|_| json_response(200, json!({}))).await;
        let base = target(Some(&server.base_url));
        let tampered = [
            JiraTarget {
                site: "equipo.atlassian.net.evil".to_owned(),
                ..base.clone()
            },
            JiraTarget {
                site: "Equipo".to_owned(),
                ..base.clone()
            },
            JiraTarget {
                project_key: "proj".to_owned(),
                ..base.clone()
            },
            JiraTarget {
                cloud_id: Some("cloud/../evil".to_owned()),
                ..base.clone()
            },
            JiraTarget {
                cloud_id: Some(String::new()),
                ..base.clone()
            },
            JiraTarget {
                base_url: Some("https://evil.example".to_owned()),
                ..base.clone()
            },
            JiraTarget {
                base_url: Some("http://localhost:9".to_owned()),
                ..base.clone()
            },
            JiraTarget {
                base_url: Some("http://127.0.0.1:9/otra".to_owned()),
                ..base.clone()
            },
            JiraTarget {
                base_url: Some("http://127.0.0.1:9@evil.example:80".to_owned()),
                ..base.clone()
            },
        ];
        let cancel = CancellationToken::new();
        for target in tampered {
            for error in [
                JiraClient::connect(&target, "token", &cancel)
                    .await
                    .unwrap_err(),
                JiraClient::get_item(&target, "token", "PROJ-12", &cancel)
                    .await
                    .unwrap_err(),
                JiraClient::search(&target, "token", "hola", false, &cancel)
                    .await
                    .unwrap_err(),
            ] {
                assert_eq!(error, invalid_target());
            }
        }
        assert!(server.requests().is_empty());
    }

    #[tokio::test]
    async fn ningun_error_contiene_el_token_ni_su_base64() {
        let token = "token-jira-secreto-99";
        let email = "ada@example.com";
        let raw = STANDARD.encode(token);
        let basic = STANDARD.encode(format!("{email}:{token}"));
        let cancel = CancellationToken::new();

        let mut errors = Vec::new();
        for status in [401_u16, 403_u16, 429_u16, 500_u16] {
            let server = TestServer::start(move |_| json_response(status, json!({}))).await;
            let target = target(Some(&server.base_url));
            errors.push(
                JiraClient::connect(&target, token, &cancel)
                    .await
                    .unwrap_err(),
            );
            errors.push(
                JiraClient::get_item(&target, token, "PROJ-12", &cancel)
                    .await
                    .unwrap_err(),
            );
            errors.push(
                JiraClient::search(&target, token, "hola", false, &cancel)
                    .await
                    .unwrap_err(),
            );
        }

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let unreachable = target(Some(&format!("http://{address}")));
        errors.push(
            JiraClient::connect(&unreachable, token, &cancel)
                .await
                .unwrap_err(),
        );
        errors.push(
            JiraClient::get_item(&unreachable, token, "PROJ-12", &cancel)
                .await
                .unwrap_err(),
        );

        for error in errors {
            let message = error.to_string();
            assert!(!message.contains(token), "{message}");
            assert!(!message.contains(&raw), "{message}");
            assert!(!message.contains(&basic), "{message}");
        }
    }
}
