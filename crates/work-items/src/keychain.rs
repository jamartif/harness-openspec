//! Almacén de las credenciales de los proveedores en el llavero de macOS.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use harness_runner::filtered_env;

use crate::model::WorkItemError;

pub const DEFAULT_AZURE_SERVICE: &str = "es.javiermartinez.harness-openspec.azure-devops";
pub const DEFAULT_JIRA_SERVICE: &str = "es.javiermartinez.harness-openspec.jira";

const SECURITY: &str = "/usr/bin/security";
const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// macOS puede pedir permiso al usuario: hay que darle tiempo, pero no esperar siempre.
const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(60);

/// Guarda y recupera secretos por cuenta.
pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>, WorkItemError>;
    fn set(&self, account: &str, secret: &str) -> Result<(), WorkItemError>;
    fn delete(&self, account: &str) -> Result<(), WorkItemError>;
}

/// Credencial guardada en el llavero de macOS mediante `/usr/bin/security`.
#[derive(Debug, Clone)]
pub struct KeychainSecretStore {
    service: String,
    keychain_path: Option<PathBuf>,
}

impl Default for KeychainSecretStore {
    fn default() -> Self {
        Self::new(DEFAULT_AZURE_SERVICE)
    }
}

impl KeychainSecretStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            keychain_path: None,
        }
    }

    /// Variante para tests sobre un `.keychain-db` temporal.
    pub fn with_keychain(service: impl Into<String>, keychain_path: impl Into<PathBuf>) -> Self {
        Self {
            service: service.into(),
            keychain_path: Some(keychain_path.into()),
        }
    }

    fn validate(&self, account: &str) -> Result<(), WorkItemError> {
        if !valid_component(&self.service) {
            return Err(WorkItemError::Keychain(
                "El servicio del llavero contiene caracteres no admitidos.".to_owned(),
            ));
        }
        if !valid_component(account) {
            return Err(WorkItemError::Keychain(
                "La cuenta del llavero contiene caracteres no admitidos.".to_owned(),
            ));
        }
        if let Some(path) = &self.keychain_path {
            if path.as_os_str().is_empty()
                || path
                    .to_string_lossy()
                    .chars()
                    .any(|character| character == '\n' || character == '\r' || character == '\0')
            {
                return Err(WorkItemError::Keychain(
                    "La ruta del llavero no es válida.".to_owned(),
                ));
            }
        }
        Ok(())
    }

    fn command(&self) -> Command {
        let mut command = Command::new(SECURITY);
        command
            .env_clear()
            .envs(filtered_env(OsStr::new(SYSTEM_PATH)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }
}

/// Ejecuta `security` con límite de tiempo. Su salida cabe de sobra en la tubería.
fn run_limited(
    mut command: Command,
    input: Option<&[u8]>,
    timeout: Duration,
) -> Result<Output, String> {
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        if let Err(error) = stdin.write_all(input) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.to_string());
        }
    }
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().map_err(|error| error.to_string()),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("el llavero no respondió a tiempo".to_owned());
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.to_string());
            }
        }
    }
}

impl SecretStore for KeychainSecretStore {
    fn get(&self, account: &str) -> Result<Option<String>, WorkItemError> {
        self.validate(account)?;
        let mut command = self.command();
        command
            .arg("find-generic-password")
            .arg("-w")
            .arg("-s")
            .arg(&self.service)
            .arg("-a")
            .arg(account);
        if let Some(path) = &self.keychain_path {
            command.arg(path);
        }
        let output = run_limited(command, None, KEYCHAIN_TIMEOUT).map_err(|error| {
            WorkItemError::Keychain(format!("No se pudo leer el llavero de macOS: {error}"))
        })?;
        if output.status.code() == Some(44) {
            return Ok(None);
        }
        if !output.status.success() {
            return Err(WorkItemError::Keychain(format!(
                "No se pudo leer el token del llavero de macOS: {}",
                command_error(&output.stderr, output.status.code())
            )));
        }
        let mut secret = String::from_utf8(output.stdout).map_err(|_| {
            WorkItemError::Keychain(
                "El token guardado en el llavero no es texto UTF-8 válido.".to_owned(),
            )
        })?;
        while secret.ends_with('\n') || secret.ends_with('\r') {
            secret.pop();
        }
        Ok(Some(secret))
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), WorkItemError> {
        self.validate(account)?;
        let hex = hex_encode(secret.as_bytes());
        let mut line = format!(
            "add-generic-password -U -s {} -a {} -X {}",
            self.service, account, hex
        );
        if let Some(path) = &self.keychain_path {
            let path = path.to_string_lossy();
            line.push_str(" \"");
            for character in path.chars() {
                match character {
                    '\\' => line.push_str("\\\\"),
                    '"' => line.push_str("\\\""),
                    other => line.push(other),
                }
            }
            line.push('"');
        }
        line.push('\n');

        let failed = |detail: &str| {
            WorkItemError::Keychain(format!(
                "No se pudo guardar el token en el llavero de macOS: {detail}"
            ))
            .redacted(&[secret, &hex])
        };
        let mut command = self.command();
        command.arg("-i");
        let output = run_limited(command, Some(line.as_bytes()), KEYCHAIN_TIMEOUT)
            .map_err(|error| failed(&error))?;
        if !output.status.success() {
            return Err(failed(&command_error(&output.stderr, output.status.code())));
        }
        // `security -i` puede terminar bien aunque falle la orden que ha leído.
        if self.get(account)?.as_deref() != Some(secret) {
            let detail = String::from_utf8_lossy(&output.stderr);
            let detail = detail.trim();
            return Err(failed(if detail.is_empty() {
                "no quedó guardado"
            } else {
                detail
            }));
        }
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), WorkItemError> {
        self.validate(account)?;
        let mut command = self.command();
        command
            .arg("delete-generic-password")
            .arg("-s")
            .arg(&self.service)
            .arg("-a")
            .arg(account);
        if let Some(path) = &self.keychain_path {
            command.arg(path);
        }
        let output = run_limited(command, None, KEYCHAIN_TIMEOUT).map_err(|error| {
            WorkItemError::Keychain(format!(
                "No se pudo borrar el token del llavero de macOS: {error}"
            ))
        })?;
        if output.status.code() == Some(44) || output.status.success() {
            return Ok(());
        }
        Err(WorkItemError::Keychain(format!(
            "No se pudo borrar el token del llavero de macOS: {}",
            command_error(&output.stderr, output.status.code())
        )))
    }
}

/// Almacén en memoria para pruebas sin tocar el llavero del usuario.
#[derive(Debug, Default)]
pub struct MemorySecretStore {
    entries: Mutex<BTreeMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn get(&self, account: &str) -> Result<Option<String>, WorkItemError> {
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(entries.get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), WorkItemError> {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        entries.insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), WorkItemError> {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        entries.remove(account);
        Ok(())
    }
}

fn valid_component(value: &str) -> bool {
    !value.is_empty()
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn command_error(bytes: &[u8], code: Option<i32>) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim();
    if !text.is_empty() {
        return text.to_owned();
    }
    match code {
        Some(code) => format!("código de salida {code}"),
        None => "el proceso terminó sin código de salida".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn define_un_servicio_de_llavero_para_cada_proveedor() {
        assert_eq!(
            DEFAULT_AZURE_SERVICE,
            "es.javiermartinez.harness-openspec.azure-devops"
        );
        assert_eq!(
            DEFAULT_JIRA_SERVICE,
            "es.javiermartinez.harness-openspec.jira"
        );
    }

    #[test]
    fn memoria_guarda_actualiza_y_borra() {
        let store = MemorySecretStore::default();
        assert_eq!(store.get("proyecto").unwrap(), None);
        store.set("proyecto", "token-1").unwrap();
        assert_eq!(store.get("proyecto").unwrap().as_deref(), Some("token-1"));
        store.set("proyecto", "token-2").unwrap();
        assert_eq!(store.get("proyecto").unwrap().as_deref(), Some("token-2"));
        store.delete("proyecto").unwrap();
        assert_eq!(store.get("proyecto").unwrap(), None);
        store.delete("otro").unwrap();
    }

    #[test]
    fn valida_el_nombre_de_servicio_y_cuenta() {
        let store = KeychainSecretStore::new("servicio con espacios");
        assert!(matches!(
            store.get("cuenta"),
            Err(WorkItemError::Keychain(_))
        ));
        let store = KeychainSecretStore::new("valido-1");
        for account in ["", "con espacio", "a/b", "a;b", "a\nb"] {
            assert!(matches!(
                store.get(account),
                Err(WorkItemError::Keychain(_))
            ));
        }
    }

    #[test]
    fn no_espera_para_siempre() {
        let mut command = Command::new("/bin/sleep");
        command.arg("30");
        let started = Instant::now();
        assert!(run_limited(command, None, Duration::from_millis(100)).is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn avisa_si_no_quedo_guardado() {
        let directory = tempfile::tempdir().unwrap();
        let store = KeychainSecretStore::with_keychain(
            "es.javiermartinez.harness-openspec.test",
            directory.path().join("no-existe.keychain-db"),
        );
        let error = store
            .set("proyecto", "secreto-123")
            .unwrap_err()
            .to_string();
        assert!(!error.contains("secreto-123"), "{error}");
        assert!(!error.contains(&hex_encode(b"secreto-123")), "{error}");
    }

    fn run_security(args: &[&str]) {
        let status = Command::new(SECURITY)
            .args(args)
            .env_clear()
            .envs(filtered_env(OsStr::new(SYSTEM_PATH)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("ejecutar security");
        assert!(status.success(), "security {args:?} falló: {status}");
    }

    #[test]
    fn llavero_temporal_guarda_actualiza_lee_y_borra() {
        let directory = tempfile::tempdir().unwrap();
        let keychain = directory.path().join("test.keychain-db");
        let keychain_arg = keychain.to_str().unwrap();
        run_security(&["create-keychain", "-p", "testpass", keychain_arg]);
        run_security(&["unlock-keychain", "-p", "testpass", keychain_arg]);

        let store = KeychainSecretStore::with_keychain(
            "es.javiermartinez.harness-openspec.test",
            &keychain,
        );
        assert_eq!(store.get("proyecto").unwrap(), None);
        store.delete("proyecto").unwrap();

        let secret = "tok en\"'\\ $;|:!@#%^&*()[]{}<>?/~`";
        store.set("proyecto", secret).unwrap();
        assert_eq!(store.get("proyecto").unwrap().as_deref(), Some(secret));

        let updated = "token-actualizado-123";
        store.set("proyecto", updated).unwrap();
        assert_eq!(store.get("proyecto").unwrap().as_deref(), Some(updated));

        store.delete("proyecto").unwrap();
        assert_eq!(store.get("proyecto").unwrap(), None);
        store.delete("proyecto").unwrap();
    }
}
