//! Peticiones HTTP comunes a los proveedores externos.
//!
//! Siempre se llama a `/usr/bin/curl` con `--disable` como primer argumento y
//! la configuración por `stdin`, para que el token no aparezca en los
//! argumentos del proceso ni en un `.curlrc` ajeno.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use harness_runner::{filtered_env, run, Ending, ProcessSpec};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::model::{Provider, WorkItemError};

const CURL: &str = "/usr/bin/curl";
const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const HEX: &[u8; 16] = b"0123456789ABCDEF";

pub(crate) struct Basic<'a> {
    pub user: &'a str,
    pub token: &'a str,
}

pub(crate) struct Request<'a> {
    pub provider: Provider,
    pub url: &'a str,
    pub basic: Option<Basic<'a>>,
    pub body: Option<&'a str>,
}

pub(crate) struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub login_reason: String,
}

pub(crate) fn config_value(value: &str) -> String {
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

fn basic_encoded(user: &str, token: &str) -> String {
    STANDARD.encode(format!("{user}:{token}"))
}

pub(crate) fn redact_secret_with_user(text: &str, user: &str, token: &str) -> String {
    if token.is_empty() {
        return text.to_owned();
    }
    let raw = STANDARD.encode(token);
    let basic = basic_encoded(user, token);
    let mut secrets = vec![token, raw.as_str(), basic.as_str()];
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    let mut result = text.to_owned();
    for secret in secrets {
        if !secret.is_empty() && result.contains(secret) {
            result = result.replace(secret, "***");
        }
    }
    result
}

pub(crate) fn redact_error_with_user(
    error: WorkItemError,
    user: &str,
    token: &str,
) -> WorkItemError {
    if token.is_empty() {
        return error;
    }
    let raw = STANDARD.encode(token);
    let basic = basic_encoded(user, token);
    error.redacted(&[token, raw.as_str(), basic.as_str()])
}

fn parse_response(stdout: &str) -> Option<(u16, String, String)> {
    let (before_status, status) = stdout.rsplit_once('\n')?;
    let status = status.trim().parse::<u16>().ok()?;
    let (body, login_reason) = before_status.rsplit_once('\n')?;
    Some((status, body.to_owned(), login_reason.trim().to_owned()))
}

pub(crate) async fn send_request(
    request: Request<'_>,
    cancel: &CancellationToken,
) -> Result<HttpResponse, WorkItemError> {
    let Request {
        provider,
        url,
        basic,
        body,
    } = request;
    let label = provider.label();
    let encoded_basic = basic
        .as_ref()
        .map(|basic| basic_encoded(basic.user, basic.token));
    let redact = |text: &str| -> String {
        match basic.as_ref() {
            Some(basic) => redact_secret_with_user(text, basic.user, basic.token),
            None => text.to_owned(),
        }
    };

    let mut config = String::new();
    config.push_str("url = ");
    config.push_str(&config_value(url));
    config.push('\n');
    config.push_str("header = ");
    config.push_str(&config_value("Accept: application/json"));
    config.push('\n');
    if let Some(encoded) = &encoded_basic {
        config.push_str("header = ");
        config.push_str(&config_value(&format!("Authorization: Basic {encoded}")));
        config.push('\n');
    }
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
            "\n%header{x-seraph-loginreason}\n%{http_code}",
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
        WorkItemError::Network(redact(&format!(
            "No se pudo ejecutar curl para conectar con {label}: {error}"
        )))
    })?;

    match output.ending {
        Ending::Cancelled => Err(WorkItemError::Cancelled),
        Ending::TimedOut => Err(WorkItemError::Network(format!(
            "{label} tardó demasiado en responder."
        ))),
        Ending::Stopped => Err(WorkItemError::Network(format!(
            "La consulta a {label} se detuvo de forma inesperada."
        ))),
        Ending::Exited(code) => {
            if output.truncated {
                return Err(WorkItemError::Other(format!(
                    "La respuesta de {label} era demasiado grande."
                )));
            }
            let stdout = String::from_utf8_lossy(&output.stdout);
            let parsed = parse_response(&stdout).filter(|(status, _, _)| *status != 0);
            match parsed {
                Some((status, body, login_reason)) if code == Some(0) => Ok(HttpResponse {
                    status,
                    body,
                    login_reason,
                }),
                _ => {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    let detail = redact(stderr.trim());
                    let message = if detail.is_empty() {
                        format!(
                            "No se pudo conectar con {label} (curl terminó con código {}).",
                            code.map_or_else(
                                || "desconocido".to_owned(),
                                |value| value.to_string()
                            )
                        )
                    } else {
                        format!("No se pudo conectar con {label}: {detail}")
                    };
                    Err(WorkItemError::Network(message))
                }
            }
        }
    }
}

pub(crate) fn parse_json(
    body: &str,
    provider: Provider,
    unauthorized_message: &str,
) -> Result<Value, WorkItemError> {
    serde_json::from_str(body).map_err(|_| {
        if body.trim_start().starts_with('<') {
            WorkItemError::Unauthorized(unauthorized_message.to_owned())
        } else {
            WorkItemError::Other(format!(
                "{} devolvió una respuesta que no es JSON válido.",
                provider.label()
            ))
        }
    })
}

pub(crate) fn is_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub(crate) fn encode_segment(value: &str) -> String {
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

pub(crate) fn percent_decode(raw: &str) -> Option<String> {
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
    String::from_utf8(output).ok()
}

/// Valida una dirección base local de pruebas: solo `http://127.0.0.1:<puerto>`.
pub(crate) fn loopback_base(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    let loopback = url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.port().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none();
    loopback.then(|| url.as_str().trim_end_matches('/').to_owned())
}
