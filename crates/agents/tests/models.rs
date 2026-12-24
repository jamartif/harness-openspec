use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use harness_agents::{list_models, CliModels, ExecCli, ModelOption, ModelsProblem, SearchDirs};
use serde_json::json;
use tempfile::tempdir;

struct Fake {
    temp: tempfile::TempDir,
    bin: PathBuf,
    out: PathBuf,
}

impl Fake {
    fn new() -> Self {
        let temp = tempdir().unwrap();
        let root = temp.path();
        let bin = root.join("bin");
        let out = root.join("out");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&out).unwrap();
        Self { temp, bin, out }
    }

    fn install(&self, name: &str, code: i32, stdout: &str, stderr: &str, sleep_after: bool) {
        self.set_response(name, stdout, stderr);
        let sleep = if sleep_after { "/bin/sleep 30\n" } else { "" };
        let file = |suffix: &str| shell_quote(&self.out.join(format!("{name}.{suffix}")));
        let script = format!(
            concat!(
                "#!/bin/sh\n",
                "for a in \"$@\"; do\n",
                "  printf '%s\\n' \"$a\"\n",
                "done > {args}\n",
                "/usr/bin/env > {env}\n",
                "/bin/cat > {stdin}\n",
                "/bin/pwd > {cwd}\n",
                "/bin/ls -A > {cwd_list}\n",
                "printf '%s\\n' \"${{XDG_CONFIG_HOME-}}\" > {config_home}\n",
                "if [ -d \"${{XDG_CONFIG_HOME-}}\" ]; then\n",
                "  /bin/ls -A \"${{XDG_CONFIG_HOME-}}\" > {config_list}\n",
                "else\n",
                "  : > {config_list}\n",
                "fi\n",
                "/bin/cat {stdout}\n",
                "/bin/cat {stderr} >&2\n",
                "{sleep}",
                "exit {code}\n",
            ),
            args = file("args.txt"),
            env = file("env.txt"),
            stdin = file("stdin.txt"),
            cwd = file("cwd.txt"),
            cwd_list = file("cwd_list.txt"),
            config_home = file("config_home.txt"),
            config_list = file("config_list.txt"),
            stdout = file("stdout.txt"),
            stderr = file("stderr.txt"),
            sleep = sleep,
            code = code,
        );
        self.write_script(name, &script);
    }

    fn install_script(&self, name: &str, script: &str) {
        self.write_script(name, script);
    }

    fn write_script(&self, name: &str, script: &str) {
        let path = self.bin.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn set_response(&self, name: &str, stdout: &str, stderr: &str) {
        fs::write(self.out.join(format!("{name}.stdout.txt")), stdout).unwrap();
        fs::write(self.out.join(format!("{name}.stderr.txt")), stderr).unwrap();
    }

    fn dirs(&self) -> SearchDirs {
        SearchDirs::new(vec![self.bin.clone()])
    }

    fn ran(&self, name: &str) -> bool {
        self.out.join(format!("{name}.args.txt")).exists()
    }

    fn args(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.out.join(format!("{name}.args.txt")))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn env(&self, name: &str) -> HashMap<String, String> {
        fs::read_to_string(self.out.join(format!("{name}.env.txt")))
            .unwrap()
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    }

    fn stdin(&self, name: &str) -> String {
        fs::read_to_string(self.out.join(format!("{name}.stdin.txt"))).unwrap()
    }

    fn cwd(&self, name: &str) -> PathBuf {
        PathBuf::from(
            fs::read_to_string(self.out.join(format!("{name}.cwd.txt")))
                .unwrap()
                .trim_end_matches('\n'),
        )
    }

    fn cwd_list(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.out.join(format!("{name}.cwd_list.txt")))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn config_home(&self, name: &str) -> String {
        fs::read_to_string(self.out.join(format!("{name}.config_home.txt")))
            .unwrap()
            .trim_end_matches('\n')
            .to_owned()
    }

    fn config_list(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.out.join(format!("{name}.config_list.txt")))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn shell_quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn control_response(extra: serde_json::Value, models: serde_json::Value) -> String {
    let mut value = json!({
        "type": "control_response",
        "response": {"subtype": "success", "response": {"models": models}}
    });
    if let (Some(target), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            target.insert(key.clone(), item.clone());
        }
    }
    value.to_string()
}

const TIMEOUT: Duration = Duration::from_secs(5);

fn model(id: &str, name: &str) -> ModelOption {
    ModelOption {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

#[tokio::test]
async fn claude_argumentos_entrada_estandar_entorno_y_directorio_vacio() {
    let fake = Fake::new();
    let salida = control_response(
        json!({}),
        json!([{"value": "claude-haiku-5-5", "displayName": "Haiku 5.5"}]),
    );
    fake.install("claude", 0, &salida, "", false);

    let nombre = "HARNESS_MODELS_TEST_SECRET";
    let anterior = std::env::var_os(nombre);
    std::env::set_var(nombre, "NO_DEBE_APARECER_XYZ");
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    match anterior {
        Some(value) => std::env::set_var(nombre, value),
        None => std::env::remove_var(nombre),
    }

    assert_eq!(result.len(), 2);
    assert_eq!(
        result[0],
        CliModels {
            cli: ExecCli::Claude,
            models: vec![model("claude-haiku-5-5", "Haiku 5.5")],
            problem: None,
        }
    );
    assert_eq!(
        fake.args("claude"),
        [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--setting-sources",
            "",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--no-session-persistence",
        ]
    );
    assert_eq!(
        fake.stdin("claude"),
        "{\"type\":\"control_request\",\"request_id\":\"models\",\"request\":{\"subtype\":\"initialize\"}}\n"
    );
    assert!(fake.cwd_list("claude").is_empty());
    assert_ne!(fake.cwd("claude"), fake.temp.path());
    let env = fake.env("claude");
    assert_eq!(
        env.get("PATH"),
        Some(&fake.bin.to_string_lossy().into_owned())
    );
    assert!(!env.contains_key(nombre));
}

#[tokio::test]
async fn opencode_argumentos_entorno_sin_entrada_y_directorio_vacio() {
    let fake = Fake::new();
    let salida = "opencode-go/deepseek-v4.1-flash\nproveedor/modelo\n";
    fake.install("opencode", 0, salida, "", false);

    let result = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(
        result[0],
        CliModels {
            cli: ExecCli::Claude,
            models: Vec::new(),
            problem: Some(ModelsProblem::NotInstalled),
        }
    );
    assert_eq!(
        result[1],
        CliModels {
            cli: ExecCli::OpenCode,
            models: vec![
                model(
                    "opencode-go/deepseek-v4.1-flash",
                    "opencode-go/deepseek-v4.1-flash"
                ),
                model("proveedor/modelo", "proveedor/modelo"),
            ],
            problem: None,
        }
    );
    assert_eq!(fake.args("opencode"), ["models", "--standalone"]);
    assert_eq!(fake.stdin("opencode"), "");
    assert!(fake.cwd_list("opencode").is_empty());
    let env = fake.env("opencode");
    assert_eq!(
        env.get("PATH"),
        Some(&fake.bin.to_string_lossy().into_owned())
    );
    assert_eq!(
        env.get("OPENCODE_DISABLE_CLAUDE_CODE"),
        Some(&"1".to_owned())
    );
    assert_eq!(
        env.get("OPENCODE_CONFIG_CONTENT"),
        Some(
            &r#"{"permission":{"*":"deny","read":{"*":"allow","*.env":"deny","*.env.*":"deny"},"glob":"allow","grep":"allow","external_directory":"deny"}}"#
                .to_owned()
        )
    );
    let config_home = fake.config_home("opencode");
    assert!(!config_home.is_empty());
    assert!(fake.config_list("opencode").is_empty());
    assert!(!Path::new(&config_home).exists());
}

#[tokio::test]
async fn claude_con_fake_salta_lineas_previas_y_aplica_default_y_duplicados() {
    let fake = Fake::new();
    let respuesta = control_response(
        json!({}),
        json!([
            {"value": "default", "displayName": "Por defecto"},
            {"value": "sonnet", "resolvedModel": "claude-sonnet-5-6", "displayName": "Sonnet"},
            {"value": "default", "resolvedModel": "claude-opus-5-6", "displayName": "Opus alias"},
            {"value": "claude-sonnet-5-6", "displayName": "Duplicado"},
            {"value": "-peligro", "displayName": "Guion"},
            {"value": "", "displayName": "Vacío"},
            {"value": "default", "resolvedModel": "claude-sonnet-5-6", "displayName": "Repetido"}
        ]),
    );
    let salida = format!(
        "linea que no es json\n{}\n{respuesta}\n",
        r#"{"type":"system"}"#
    );
    fake.install("claude", 0, &salida, "", false);

    let result = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(
        result[0].models,
        [
            model("claude-sonnet-5-6", "Sonnet"),
            model("claude-opus-5-6", "claude-opus-5-6"),
        ]
    );
    assert_eq!(result[0].problem, None);
}

#[tokio::test]
async fn opencode_con_fake_ignora_lineas_no_validas_y_duplicadas() {
    let fake = Fake::new();
    let salida = concat!(
        "opencode-go/deepseek-v4.1-flash\n",
        "\n",
        "sin-barra\n",
        "con espacio/modelo\n",
        "-guion/modelo\n",
        "/inicio\n",
        "fin/\n",
        "opencode-go/deepseek-v4.1-flash\n",
        "proveedor/valido\n",
    );
    fake.install("opencode", 0, salida, "", false);

    let result = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(
        result[1].models,
        [
            model(
                "opencode-go/deepseek-v4.1-flash",
                "opencode-go/deepseek-v4.1-flash"
            ),
            model("proveedor/valido", "proveedor/valido"),
        ]
    );
    assert_eq!(result[1].problem, None);
}

#[tokio::test]
async fn cli_no_instalada_es_not_installed() {
    let fake = Fake::new();
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(
        result,
        [
            CliModels {
                cli: ExecCli::Claude,
                models: Vec::new(),
                problem: Some(ModelsProblem::NotInstalled),
            },
            CliModels {
                cli: ExecCli::OpenCode,
                models: Vec::new(),
                problem: Some(ModelsProblem::NotInstalled),
            },
        ]
    );
    assert!(!fake.ran("claude"));
    assert!(!fake.ran("opencode"));
}

#[tokio::test]
async fn tiempo_agotado_es_timeout() {
    let fake = Fake::new();
    fake.install("claude", 0, "", "", true);
    fake.install("opencode", 0, "", "", true);
    let start = Instant::now();
    let result = list_models(&fake.dirs(), Duration::from_millis(200)).await;
    for entry in &result {
        assert_eq!(entry.problem, Some(ModelsProblem::Timeout));
        assert!(entry.models.is_empty());
    }
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn codigo_de_error_es_failed_aunque_la_salida_sea_valida() {
    let fake = Fake::new();
    let claude = control_response(
        json!({}),
        json!([{"value": "claude-haiku-5-5", "displayName": "Haiku"}]),
    );
    fake.install("claude", 1, &claude, "", false);
    fake.install("opencode", 2, "proveedor/modelo\n", "", false);
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    for entry in &result {
        assert_eq!(entry.problem, Some(ModelsProblem::Failed));
        assert!(entry.models.is_empty());
    }
}

#[tokio::test]
async fn sin_modelos_es_failed() {
    let fake = Fake::new();
    let solo_default = control_response(
        json!({}),
        json!([{"value": "default", "displayName": "Por defecto"}]),
    );
    fake.install("claude", 0, &solo_default, "", false);
    fake.install("opencode", 0, "linea-no-valida\n", "", false);
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    for entry in &result {
        assert_eq!(entry.problem, Some(ModelsProblem::Failed));
        assert!(entry.models.is_empty());
    }
}

#[tokio::test]
async fn el_fallo_de_una_cli_no_impide_ver_los_modelos_de_la_otra() {
    let fake = Fake::new();
    fake.install("claude", 1, "", "fallo de claude", false);
    fake.install("opencode", 0, "proveedor/modelo\n", "", false);
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(
        result[0],
        CliModels {
            cli: ExecCli::Claude,
            models: Vec::new(),
            problem: Some(ModelsProblem::Failed),
        }
    );
    assert_eq!(
        result[1],
        CliModels {
            cli: ExecCli::OpenCode,
            models: vec![model("proveedor/modelo", "proveedor/modelo")],
            problem: None,
        }
    );
}

#[tokio::test]
async fn consulta_las_dos_cli_a_la_vez() {
    let fake = Fake::new();
    let marker = |name: &str| shell_quote(&fake.temp.path().join(name));
    let claude = format!(
        concat!(
            "#!/bin/sh\n",
            ": > {own}\n",
            "i=0\n",
            "while [ ! -e {other} ] && [ $i -lt 50 ]; do\n",
            "  /bin/sleep 0.1\n",
            "  i=$((i+1))\n",
            "done\n",
            "printf '%s\\n' '{json}'\n",
            "exit 0\n",
        ),
        own = marker("claude.ready"),
        other = marker("opencode.ready"),
        json = control_response(
            json!({}),
            json!([{"value": "claude-haiku-5-5", "displayName": "Haiku"}]),
        )
        .replace('\'', "'\\''"),
    );
    let opencode = format!(
        concat!(
            "#!/bin/sh\n",
            ": > {own}\n",
            "i=0\n",
            "while [ ! -e {other} ] && [ $i -lt 50 ]; do\n",
            "  /bin/sleep 0.1\n",
            "  i=$((i+1))\n",
            "done\n",
            "printf '%s\\n' 'proveedor/modelo'\n",
            "exit 0\n",
        ),
        own = marker("opencode.ready"),
        other = marker("claude.ready"),
    );
    fake.install_script("claude", &claude);
    fake.install_script("opencode", &opencode);
    let start = Instant::now();
    let result = list_models(&fake.dirs(), Duration::from_secs(2)).await;
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(result[0].problem, None);
    assert_eq!(result[1].problem, None);
    assert_eq!(result[0].models, [model("claude-haiku-5-5", "Haiku")]);
    assert_eq!(
        result[1].models,
        [model("proveedor/modelo", "proveedor/modelo")]
    );
}

#[tokio::test]
async fn usa_la_primera_version_instalada_como_al_hacer_el_trabajo() {
    let primero = Fake::new();
    let segundo = Fake::new();
    let salida_primera = control_response(
        json!({}),
        json!([{"value": "claude-primera", "displayName": "Primera"}]),
    );
    let salida_segunda = control_response(
        json!({}),
        json!([{"value": "claude-segunda", "displayName": "Segunda"}]),
    );
    primero.install("claude", 0, &salida_primera, "", false);
    segundo.install("claude", 0, &salida_segunda, "", false);

    let dirs = SearchDirs::new(vec![primero.bin.clone(), segundo.bin.clone()]);
    let result = list_models(&dirs, TIMEOUT).await;
    assert_eq!(result[0].models, [model("claude-primera", "Primera")]);
    assert!(primero.ran("claude"));
    assert!(!segundo.ran("claude"));
}

#[tokio::test]
async fn json_serializado_usa_camel_case_y_problem_null() {
    let fake = Fake::new();
    let salida = control_response(
        json!({}),
        json!([{"value": "claude-haiku-5-5", "displayName": "Haiku 5.5"}]),
    );
    fake.install("claude", 0, &salida, "", false);
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        json!([
            {
                "cli": "claude",
                "models": [{"id": "claude-haiku-5-5", "name": "Haiku 5.5"}],
                "problem": null
            },
            {
                "cli": "opencode",
                "models": [],
                "problem": "notInstalled"
            }
        ])
    );
    assert_eq!(
        serde_json::to_value(ModelsProblem::Timeout).unwrap(),
        json!("timeout")
    );
    assert_eq!(
        serde_json::to_value(ModelsProblem::Failed).unwrap(),
        json!("failed")
    );
}

#[tokio::test]
async fn datos_de_la_cuenta_no_aparecen_en_el_resultado_ni_en_errores() {
    let fake = Fake::new();
    let correo = "persona.privada@ejemplo.com";
    let salida = control_response(
        json!({"account": {"email": correo, "organization": "Cuenta Privada"}}),
        json!([{
            "value": "claude-haiku-5-5",
            "displayName": "Haiku 5.5",
            "accountEmail": correo
        }]),
    );
    fake.install("claude", 0, &salida, correo, false);
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    let serialized = serde_json::to_string(&result).unwrap();
    assert!(!serialized.contains(correo));
    assert!(!serialized.contains("Cuenta Privada"));
    assert_eq!(result[0].models, [model("claude-haiku-5-5", "Haiku 5.5")]);

    fake.install("claude", 1, &salida, correo, false);
    let failed = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(failed[0].problem, Some(ModelsProblem::Failed));
    let serialized = serde_json::to_string(&failed).unwrap();
    assert!(!serialized.contains(correo));
    assert!(!serialized.contains("Cuenta Privada"));
    assert!(!failed[0]
        .models
        .iter()
        .any(|item| item.name.contains(correo)));
}
