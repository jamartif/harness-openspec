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
        let opencode_guard = if name == "opencode" {
            format!(
                concat!(
                    "if [ \"$1\" = 'serve' ]; then\n",
                    "  for a in \"$@\"; do printf '%s\\n' \"$a\"; done > {serve_args}\n",
                    "  /usr/bin/env > {serve_env}\n",
                    "  exit 0\n",
                    "fi\n",
                    "if [ \"$1\" = 'api' ]; then\n",
                    "  for a in \"$@\"; do printf '%s\\n' \"$a\"; done > {api_args}\n",
                    "  /usr/bin/env > {api_env}\n",
                    "  exit 1\n",
                    "fi\n",
                ),
                serve_args = shell_quote(&self.out.join("opencode.serve.args.txt")),
                serve_env = shell_quote(&self.out.join("opencode.serve.env.txt")),
                api_args = shell_quote(&self.out.join("opencode.api.args.txt")),
                api_env = shell_quote(&self.out.join("opencode.api.env.txt")),
            )
        } else {
            String::new()
        };
        let script = format!(
            concat!(
                "#!/bin/sh\n",
                "{opencode_guard}",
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
                "printf '%s\\n' \"${{CODEX_HOME-}}\" > {codex_home}\n",
                "if [ -d \"${{CODEX_HOME-}}\" ]; then\n",
                "  /bin/ls -A \"${{CODEX_HOME-}}\" > {codex_list}\n",
                "else\n",
                "  : > {codex_list}\n",
                "fi\n",
                "printf '%s\\n' \"${{COPILOT_HOME-}}\" > {copilot_home}\n",
                "if [ -d \"${{COPILOT_HOME-}}\" ]; then\n",
                "  /bin/ls -A \"${{COPILOT_HOME-}}\" > {copilot_list}\n",
                "else\n",
                "  : > {copilot_list}\n",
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
            codex_home = file("codex_home.txt"),
            codex_list = file("codex_list.txt"),
            copilot_home = file("copilot_home.txt"),
            copilot_list = file("copilot_list.txt"),
            stdout = file("stdout.txt"),
            stderr = file("stderr.txt"),
            sleep = sleep,
            code = code,
            opencode_guard = opencode_guard,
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

    fn codex_home(&self, name: &str) -> String {
        fs::read_to_string(self.out.join(format!("{name}.codex_home.txt")))
            .unwrap()
            .trim_end_matches('\n')
            .to_owned()
    }

    fn codex_list(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.out.join(format!("{name}.codex_list.txt")))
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
        efforts: None,
        default_effort: None,
    }
}

fn model_with_efforts(
    id: &str,
    name: &str,
    efforts: Option<&[&str]>,
    default_effort: Option<&str>,
) -> ModelOption {
    ModelOption {
        id: id.to_owned(),
        name: name.to_owned(),
        efforts: efforts.map(|levels| levels.iter().map(|level| (*level).to_owned()).collect()),
        default_effort: default_effort.map(str::to_owned),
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

    assert_eq!(result.len(), 4);
    assert_eq!(
        result[0],
        CliModels {
            cli: ExecCli::Claude,
            models: vec![model_with_efforts(
                "claude-haiku-5-5",
                "Haiku 5.5",
                Some(&[]),
                None
            )],
            problem: None,
        }
    );
    for entry in &result[1..=2] {
        assert_eq!(entry.problem, Some(ModelsProblem::NotInstalled));
    }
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
            cli: ExecCli::Codex,
            models: Vec::new(),
            problem: Some(ModelsProblem::NotInstalled),
        }
    );
    assert_eq!(
        result[2],
        CliModels {
            cli: ExecCli::Copilot,
            models: Vec::new(),
            problem: Some(ModelsProblem::NotInstalled),
        }
    );
    assert_eq!(
        result[3],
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
            model_with_efforts("claude-sonnet-5-6", "Sonnet", Some(&[]), None),
            model_with_efforts("claude-opus-5-6", "claude-opus-5-6", Some(&[]), None),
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
        result[3].models,
        [
            model(
                "opencode-go/deepseek-v4.1-flash",
                "opencode-go/deepseek-v4.1-flash"
            ),
            model("proveedor/valido", "proveedor/valido"),
        ]
    );
    assert_eq!(result[3].problem, None);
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
                cli: ExecCli::Codex,
                models: Vec::new(),
                problem: Some(ModelsProblem::NotInstalled),
            },
            CliModels {
                cli: ExecCli::Copilot,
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
    assert!(!fake.ran("codex"));
    assert!(!fake.ran("copilot"));
    assert!(!fake.ran("opencode"));
}

#[tokio::test]
async fn tiempo_agotado_es_timeout() {
    let fake = Fake::new();
    fake.install("claude", 0, "", "", true);
    fake.install("opencode", 0, "", "", true);
    let start = Instant::now();
    let result = list_models(&fake.dirs(), Duration::from_millis(200)).await;
    for index in [0, 3] {
        assert_eq!(result[index].problem, Some(ModelsProblem::Timeout));
        assert!(result[index].models.is_empty());
    }
    for index in [1, 2] {
        assert_eq!(result[index].problem, Some(ModelsProblem::NotInstalled));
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
    for index in [0, 3] {
        assert_eq!(result[index].problem, Some(ModelsProblem::Failed));
        assert!(result[index].models.is_empty());
    }
    for index in [1, 2] {
        assert_eq!(result[index].problem, Some(ModelsProblem::NotInstalled));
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
    for index in [0, 3] {
        assert_eq!(result[index].problem, Some(ModelsProblem::Failed));
        assert!(result[index].models.is_empty());
    }
    for index in [1, 2] {
        assert_eq!(result[index].problem, Some(ModelsProblem::NotInstalled));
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
        result[3],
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
    assert_eq!(result[3].problem, None);
    assert_eq!(
        result[0].models,
        [model_with_efforts(
            "claude-haiku-5-5",
            "Haiku",
            Some(&[]),
            None
        )]
    );
    assert_eq!(
        result[3].models,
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
    assert_eq!(
        result[0].models,
        [model_with_efforts(
            "claude-primera",
            "Primera",
            Some(&[]),
            None
        )]
    );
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
                "models": [{
                    "id": "claude-haiku-5-5",
                    "name": "Haiku 5.5",
                    "efforts": [],
                    "defaultEffort": null
                }],
                "problem": null
            },
            {
                "cli": "codex",
                "models": [],
                "problem": "notInstalled"
            },
            {
                "cli": "copilot",
                "models": [],
                "problem": "notInstalled"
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
    assert_eq!(
        result[0].models,
        [model_with_efforts(
            "claude-haiku-5-5",
            "Haiku 5.5",
            Some(&[]),
            None
        )]
    );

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

#[tokio::test]
async fn codex_argumentos_entorno_auth_y_directorio_vacio() {
    let fake = Fake::new();
    let salida = json!({
        "models": [
            {"slug": "gpt-6", "display_name": "GPT 6", "visibility": "list"},
            {"slug": "oculto", "display_name": "Oculto", "visibility": "hidden"},
            {"slug": "solo-slug", "visibility": "list"}
        ]
    })
    .to_string();
    fake.install("codex", 0, &salida, "", false);
    let user_codex = fake.temp.path().join("user-codex");
    fs::create_dir_all(&user_codex).unwrap();
    fs::write(user_codex.join("auth.json"), "SECRETO_AUTH\n").unwrap();
    let previous = std::env::var_os("CODEX_HOME");
    std::env::set_var("CODEX_HOME", &user_codex);
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    match previous {
        Some(value) => std::env::set_var("CODEX_HOME", value),
        None => std::env::remove_var("CODEX_HOME"),
    }

    assert_eq!(
        result[1],
        CliModels {
            cli: ExecCli::Codex,
            models: vec![model("gpt-6", "GPT 6"), model("solo-slug", "solo-slug")],
            problem: None,
        }
    );
    assert_eq!(fake.args("codex"), ["debug", "models"]);
    assert_eq!(fake.stdin("codex"), "");
    assert!(fake.cwd_list("codex").is_empty());
    let env = fake.env("codex");
    assert_eq!(
        env.get("PATH"),
        Some(&fake.bin.to_string_lossy().into_owned())
    );
    let codex_home = fake.codex_home("codex");
    assert!(!codex_home.is_empty());
    assert!(Path::new(&codex_home) != user_codex.as_path());
    assert_eq!(fake.codex_list("codex"), ["auth.json"]);
    assert!(!Path::new(&codex_home).exists());
    assert!(!serde_json::to_string(&result)
        .unwrap()
        .contains("SECRETO_AUTH"));
    assert!(!fake.stdin("codex").contains("SECRETO_AUTH"));
}

#[tokio::test]
async fn copilot_argumentos_entrada_json_rpc_y_termina_sin_depender_de_la_entrada() {
    let fake = Fake::new();
    let out = fake.out.clone();
    let file = |name: &str| shell_quote(&out.join(name));
    let script = format!(
        concat!(
            "#!/bin/sh\n",
            "for a in \"$@\"; do\n",
            "  printf '%s\\n' \"$a\"\n",
            "done > {args}\n",
            "/usr/bin/env > {env}\n",
            "/bin/pwd > {cwd}\n",
            "IFS= read -r l1\n",
            "IFS= read -r l2\n",
            "printf '%s\\n' \"$l1\" > {line1}\n",
            "printf '%s\\n' \"$l2\" > {line2}\n",
            "printf '%s\\n' '{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{{}}}}'\n",
            "printf '%s\\n' '{{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{{\"models\":{{\"availableModels\":[{{\"modelId\":\"auto\",\"name\":\"Auto\"}},{{\"modelId\":\"gpt-6\",\"name\":\"GPT 6\"}},{{\"modelId\":\"auto\",\"name\":\"Otro\"}}]}}}}}}'\n",
            "/bin/sleep 30\n",
        ),
        args = file("copilot.args.txt"),
        env = file("copilot.env.txt"),
        cwd = file("copilot.cwd.txt"),
        line1 = file("copilot.line1.txt"),
        line2 = file("copilot.line2.txt"),
    );
    fake.install_script("copilot", &script);

    let start = Instant::now();
    let result = list_models(&fake.dirs(), Duration::from_secs(5)).await;
    assert!(start.elapsed() < Duration::from_secs(2));

    assert_eq!(
        result[2],
        CliModels {
            cli: ExecCli::Copilot,
            models: vec![model("auto", "Auto"), model("gpt-6", "GPT 6")],
            problem: None,
        }
    );
    assert_eq!(
        fake.args("copilot"),
        [
            "--acp",
            "--no-auto-update",
            "--disable-builtin-mcps",
            "--no-custom-instructions",
        ]
    );
    let env = fake.env("copilot");
    assert_eq!(
        env.get("PATH"),
        Some(&fake.bin.to_string_lossy().into_owned())
    );
    let copilot_home = env.get("COPILOT_HOME").unwrap();
    assert!(!copilot_home.is_empty());
    assert!(!Path::new(copilot_home).exists());

    let cwd = fs::read_to_string(out.join("copilot.cwd.txt")).unwrap();
    let cwd = PathBuf::from(cwd.trim_end_matches('\n'));
    assert!(!cwd.exists());

    let line1: serde_json::Value = serde_json::from_str(
        fs::read_to_string(out.join("copilot.line1.txt"))
            .unwrap()
            .trim(),
    )
    .unwrap();
    let line2: serde_json::Value = serde_json::from_str(
        fs::read_to_string(out.join("copilot.line2.txt"))
            .unwrap()
            .trim(),
    )
    .unwrap();
    assert_eq!(line1["jsonrpc"], json!("2.0"));
    assert_eq!(line1["id"], json!(1));
    assert_eq!(line1["method"], json!("initialize"));
    assert_eq!(line1["params"]["protocolVersion"], json!(1));
    assert_eq!(line1["params"]["clientCapabilities"], json!({}));
    assert_eq!(line2["jsonrpc"], json!("2.0"));
    assert_eq!(line2["id"], json!(2));
    assert_eq!(line2["method"], json!("session/new"));
    assert_eq!(line2["params"]["mcpServers"], json!([]));
    let param_cwd = PathBuf::from(line2["params"]["cwd"].as_str().unwrap());
    assert_eq!(param_cwd.file_name(), cwd.file_name());
    assert_eq!(
        fs::canonicalize(param_cwd.parent().unwrap()).unwrap(),
        fs::canonicalize(cwd.parent().unwrap()).unwrap()
    );
}

#[tokio::test]
async fn copilot_modelos_usa_config_options_y_termina_solo() {
    let fake = Fake::new();
    let out = fake.out.clone();
    let file = |name: &str| shell_quote(&out.join(name));
    let script = format!(
        concat!(
            "#!/bin/sh\n",
            "for a in \"$@\"; do\n",
            "  printf '%s\\n' \"$a\"\n",
            "done > {args}\n",
            "IFS= read -r l1\n",
            "IFS= read -r l2\n",
            "printf '%s\\n' '{{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{{\"configOptions\":[{{\"id\":\"model\",\"options\":[{{\"value\":\"auto\",\"name\":\"Auto\"}},{{\"value\":\"auto\",\"name\":\"Repetido\"}}]}}]}}}}'\n",
            "exit 0\n",
        ),
        args = file("copilot.args.txt"),
    );
    fake.install_script("copilot", &script);

    let result = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(
        result[2],
        CliModels {
            cli: ExecCli::Copilot,
            models: vec![model("auto", "Auto")],
            problem: None,
        }
    );
}

#[tokio::test]
async fn copilot_respuesta_de_error_o_sin_respuesta_es_failed() {
    let fake = Fake::new();
    let script = concat!(
        "#!/bin/sh\n",
        "IFS= read -r l1\n",
        "IFS= read -r l2\n",
        "printf '%s\\n' '{\"jsonrpc\":\"2.0\",\"id\":2,\"error\":{\"message\":\"no hay sesión\"}}'\n",
        "exit 0\n",
    );
    fake.install_script("copilot", script);
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(result[2].problem, Some(ModelsProblem::Failed));
    assert!(result[2].models.is_empty());

    let script = concat!(
        "#!/bin/sh\n",
        "IFS= read -r l1\n",
        "IFS= read -r l2\n",
        "printf '%s\\n' '{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{{}}}}'\n",
        "exit 0\n",
    );
    fake.install_script("copilot", script);
    let result = list_models(&fake.dirs(), TIMEOUT).await;
    assert_eq!(result[2].problem, Some(ModelsProblem::Failed));
}

fn install_opencode_fake(fake: &Fake) {
    let out = &fake.out;
    let file = |name: &str| shell_quote(&out.join(name));
    let script = format!(
        concat!(
            "#!/bin/sh\n",
            "out={out}\n",
            "record() {{\n",
            "  for a in \"$@\"; do printf '%s\\n' \"$a\"; done\n",
            "}}\n",
            "case \"$1\" in\n",
            "models)\n",
            "  record \"$@\" > {models_args}\n",
            "  /usr/bin/env > {models_env}\n",
            "  /bin/pwd > {models_cwd}\n",
            "  if [ -f \"$out/models.sleep\" ]; then /bin/sleep \"$(/bin/cat \"$out/models.sleep\")\"; fi\n",
            "  if [ -f \"$out/models.out\" ]; then /bin/cat \"$out/models.out\"; fi\n",
            "  code=0; if [ -f \"$out/models.code\" ]; then code=$(/bin/cat \"$out/models.code\"); fi\n",
            "  exit \"$code\"\n",
            "  ;;\n",
            "serve)\n",
            "  record \"$@\" > {serve_args}\n",
            "  /usr/bin/env > {serve_env}\n",
            "  /bin/pwd > {serve_cwd}\n",
            "  printf '%s\\n' \"$$\" > {serve_pid}\n",
            "  if [ -f \"$out/serve.line\" ]; then /bin/cat \"$out/serve.line\"; fi\n",
            "  if [ -f \"$out/serve.sleep\" ]; then /bin/sleep \"$(/bin/cat \"$out/serve.sleep\")\"; fi\n",
            "  code=0; if [ -f \"$out/serve.code\" ]; then code=$(/bin/cat \"$out/serve.code\"); fi\n",
            "  exit \"$code\"\n",
            "  ;;\n",
            "api)\n",
            "  printf '%s\\n' '--' >> {api_args}\n",
            "  record \"$@\" >> {api_args}\n",
            "  /usr/bin/env >> {api_env}\n",
            "  /bin/pwd >> {api_cwd}\n",
            "  count=0; if [ -f \"$out/api.count\" ]; then count=$(/bin/cat \"$out/api.count\"); fi\n",
            "  printf '%s\\n' \"$((count + 1))\" > {api_count}\n",
            "  if [ -f \"$out/api.sleep\" ]; then /bin/sleep \"$(/bin/cat \"$out/api.sleep\")\"; fi\n",
            "  body=\"$out/api.body\"\n",
            "  if [ \"$count\" = '0' ] && [ -f \"$out/api.empty\" ]; then body=\"$out/api.empty\"; fi\n",
            "  if [ -f \"$body\" ]; then /bin/cat \"$body\"; fi\n",
            "  code=0; if [ -f \"$out/api.code\" ]; then code=$(/bin/cat \"$out/api.code\"); fi\n",
            "  exit \"$code\"\n",
            "  ;;\n",
            "esac\n",
            "exit 1\n",
        ),
        out = shell_quote(&fake.out),
        models_args = file("models.args.txt"),
        models_env = file("models.env.txt"),
        models_cwd = file("models.cwd.txt"),
        serve_args = file("serve.args.txt"),
        serve_env = file("serve.env.txt"),
        serve_cwd = file("serve.cwd.txt"),
        serve_pid = file("serve.pid"),
        api_args = file("api.args.txt"),
        api_env = file("api.env.txt"),
        api_cwd = file("api.cwd.txt"),
        api_count = file("api.count"),
    );
    fake.install_script("opencode", &script);
    fs::write(
        fake.out.join("models.out"),
        "proveedor/modelo-a\nproveedor/modelo-b\n",
    )
    .unwrap();
}

fn process_alive(pid: &str) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", pid])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn server_pid(fake: &Fake) -> String {
    fs::read_to_string(fake.out.join("serve.pid"))
        .unwrap()
        .trim()
        .to_owned()
}

fn env_lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn env_value(lines: &[String], key: &str) -> Option<String> {
    lines.iter().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name == key).then(|| value.to_owned())
    })
}

#[tokio::test]
async fn opencode_servidor_temporal_lee_niveles_con_data_vacia_al_principio_y_se_cierra() {
    let fake = Fake::new();
    install_opencode_fake(&fake);
    fs::write(
        fake.out.join("serve.line"),
        "server listening on http://127.0.0.1:43210\n",
    )
    .unwrap();
    fs::write(fake.out.join("serve.sleep"), "30").unwrap();
    fs::write(fake.out.join("api.empty"), "{\"data\":[]}\n").unwrap();
    let respuesta = json!({
        "data": [
            {
                "providerID": "proveedor",
                "id": "modelo-a",
                "variants": [
                    {"id": "low"},
                    {"id": "MAYUS"},
                    {"id": "low"},
                    {"id": "xhigh"},
                    {"id": "-malo"}
                ],
                "experimental": {"defaultVariant": "xhigh"}
            },
            {
                "providerID": "proveedor",
                "id": "modelo-b",
                "variants": [{"id": "thinking"}],
                "experimental": {"defaultVariant": "no-existe"}
            }
        ],
        "headers": {"authorization": "SECRETO_QUE_NO_SE_LEE"}
    })
    .to_string();
    fs::write(fake.out.join("api.body"), respuesta).unwrap();

    let result = list_models(&fake.dirs(), Duration::from_secs(3)).await;

    assert_eq!(
        result[3],
        CliModels {
            cli: ExecCli::OpenCode,
            models: vec![
                model_with_efforts(
                    "proveedor/modelo-a",
                    "proveedor/modelo-a",
                    Some(&["low", "xhigh"]),
                    Some("xhigh")
                ),
                model_with_efforts(
                    "proveedor/modelo-b",
                    "proveedor/modelo-b",
                    Some(&["thinking"]),
                    None
                ),
            ],
            problem: None,
        }
    );
    assert_eq!(
        fs::read_to_string(fake.out.join("api.count"))
            .unwrap()
            .trim(),
        "2"
    );
    let api_args = fs::read_to_string(fake.out.join("api.args.txt")).unwrap();
    assert!(api_args.contains("--server\nhttp://127.0.0.1:43210\n"));
    assert!(api_args.contains("GET\n/api/model"));
    assert!(!api_args.contains("http://localhost"));
    let serve_args = fs::read_to_string(fake.out.join("serve.args.txt")).unwrap();
    assert_eq!(
        serve_args.lines().collect::<Vec<_>>(),
        ["serve", "--hostname", "127.0.0.1", "--port", "0"]
    );
    let serve_env = env_lines(&fake.out.join("serve.env.txt"));
    let api_env = env_lines(&fake.out.join("api.env.txt"));
    let password = env_value(&serve_env, "OPENCODE_PASSWORD").expect("contraseña del servidor");
    assert_eq!(password.len(), 64);
    assert!(password.chars().all(|ch| ch.is_ascii_hexdigit()));
    assert_eq!(
        env_value(&api_env, "OPENCODE_PASSWORD"),
        Some(password.clone())
    );
    assert!(!serve_args.contains(&password));
    assert!(!api_args.contains(&password));
    assert_eq!(
        env_value(&serve_env, "OPENCODE_CONFIG_CONTENT"),
        env_value(&api_env, "OPENCODE_CONFIG_CONTENT")
    );
    let models_cwd = fs::read_to_string(fake.out.join("models.cwd.txt")).unwrap();
    assert_eq!(
        fs::read_to_string(fake.out.join("serve.cwd.txt")).unwrap(),
        models_cwd
    );
    assert_eq!(
        env_value(&serve_env, "XDG_CONFIG_HOME"),
        env_value(
            &env_lines(&fake.out.join("models.env.txt")),
            "XDG_CONFIG_HOME"
        )
    );
    assert!(!model_text(&result).contains("SECRETO_QUE_NO_SE_LEE"));
    let pid = server_pid(&fake);
    assert!(!process_alive(&pid), "el servidor {pid} sigue vivo");
}

fn model_text(result: &[CliModels]) -> String {
    serde_json::to_string(&result[3]).unwrap()
}

#[tokio::test]
async fn opencode_servidor_sin_direccion_agota_su_plazo_y_se_cierra() {
    let fake = Fake::new();
    install_opencode_fake(&fake);
    fs::write(fake.out.join("serve.sleep"), "30").unwrap();
    let start = Instant::now();
    let result = list_models(&fake.dirs(), Duration::from_millis(1000)).await;
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(result[3].problem, None);
    assert_eq!(
        result[3].models,
        [
            model("proveedor/modelo-a", "proveedor/modelo-a"),
            model("proveedor/modelo-b", "proveedor/modelo-b"),
        ]
    );
    assert!(!fake.out.join("api.count").exists());
    let pid = server_pid(&fake);
    assert!(!process_alive(&pid), "el servidor {pid} sigue vivo");
}

#[tokio::test]
async fn opencode_direccion_que_no_es_127_0_0_1_se_rechaza() {
    let fake = Fake::new();
    install_opencode_fake(&fake);
    fs::write(
        fake.out.join("serve.line"),
        "server listening on http://localhost:43210\n",
    )
    .unwrap();
    fs::write(fake.out.join("serve.sleep"), "30").unwrap();
    let start = Instant::now();
    let result = list_models(&fake.dirs(), Duration::from_millis(1000)).await;
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(result[3].problem, None);
    assert_eq!(
        result[3].models,
        [
            model("proveedor/modelo-a", "proveedor/modelo-a"),
            model("proveedor/modelo-b", "proveedor/modelo-b"),
        ]
    );
    assert!(!fake.out.join("api.count").exists());
    let pid = server_pid(&fake);
    assert!(!process_alive(&pid), "el servidor {pid} sigue vivo");
}

#[tokio::test]
async fn opencode_api_que_falla_siempre_deja_modelos_sin_niveles_y_cierra_el_servidor() {
    let fake = Fake::new();
    install_opencode_fake(&fake);
    fs::write(
        fake.out.join("serve.line"),
        "server listening on http://127.0.0.1:43210\n",
    )
    .unwrap();
    fs::write(fake.out.join("serve.sleep"), "30").unwrap();
    fs::write(fake.out.join("api.code"), "1").unwrap();
    fs::write(
        fake.out.join("api.body"),
        "{\"data\":[{\"providerID\":\"p\",\"id\":\"m\"}]}",
    )
    .unwrap();
    let start = Instant::now();
    let result = list_models(&fake.dirs(), Duration::from_millis(1000)).await;
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(result[3].problem, None);
    assert_eq!(
        result[3].models,
        [
            model("proveedor/modelo-a", "proveedor/modelo-a"),
            model("proveedor/modelo-b", "proveedor/modelo-b"),
        ]
    );
    assert!(fake.out.join("api.count").exists());
    let api_count = fs::read_to_string(fake.out.join("api.count"))
        .unwrap()
        .trim()
        .parse::<u32>()
        .unwrap();
    assert!(api_count >= 2, "llamadas a api: {api_count}");
    let api_args = fs::read_to_string(fake.out.join("api.args.txt")).unwrap();
    let serve_env = env_lines(&fake.out.join("serve.env.txt"));
    let password = env_value(&serve_env, "OPENCODE_PASSWORD").unwrap();
    assert!(!api_args.contains(&password));
    let pid = server_pid(&fake);
    assert!(!process_alive(&pid), "el servidor {pid} sigue vivo");
}

#[tokio::test]
async fn opencode_lista_que_falla_cancela_el_servidor_sin_esperar_los_niveles() {
    let fake = Fake::new();
    install_opencode_fake(&fake);
    fs::write(
        fake.out.join("serve.line"),
        "server listening on http://127.0.0.1:43210\n",
    )
    .unwrap();
    fs::write(fake.out.join("serve.sleep"), "30").unwrap();
    fs::write(fake.out.join("models.sleep"), "0.1").unwrap();
    fs::write(fake.out.join("models.code"), "1").unwrap();
    fs::write(fake.out.join("api.sleep"), "30").unwrap();
    let start = Instant::now();
    let result = list_models(&fake.dirs(), Duration::from_secs(5)).await;
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(result[3].problem, Some(ModelsProblem::Failed));
    assert!(result[3].models.is_empty());
    if fake.out.join("serve.pid").exists() {
        let pid = server_pid(&fake);
        assert!(!process_alive(&pid), "el servidor {pid} sigue vivo");
    }
}

/// Fake cuyo servidor responde primero `first` y después `next`.
fn install_partial_catalog(first: &str, next: &str) -> Fake {
    let fake = Fake::new();
    install_opencode_fake(&fake);
    fs::write(
        fake.out.join("serve.line"),
        "server listening on http://127.0.0.1:43210\n",
    )
    .unwrap();
    fs::write(fake.out.join("serve.sleep"), "30").unwrap();
    fs::write(fake.out.join("api.empty"), first).unwrap();
    fs::write(fake.out.join("api.body"), next).unwrap();
    fake
}

const SOLO_A: &str =
    r#"{"data":[{"providerID":"proveedor","id":"modelo-a","variants":[{"id":"low"}]}]}"#;

fn opencode_efforts(result: &[CliModels]) -> Vec<Option<Vec<String>>> {
    result[3]
        .models
        .iter()
        .map(|model| model.efforts.clone())
        .collect()
}

#[tokio::test]
async fn opencode_espera_a_que_el_catalogo_cubra_toda_la_lista() {
    let completo = r#"{"data":[{"providerID":"proveedor","id":"modelo-a","variants":[{"id":"low"}]},{"providerID":"proveedor","id":"modelo-b","variants":[]}]}"#;
    let fake = install_partial_catalog(SOLO_A, completo);

    let result = list_models(&fake.dirs(), Duration::from_secs(5)).await;

    assert_eq!(
        opencode_efforts(&result),
        [Some(vec!["low".to_owned()]), Some(Vec::new())]
    );
    assert!(!process_alive(&server_pid(&fake)));
}

#[tokio::test]
async fn opencode_modelo_que_no_aparece_en_el_catalogo_queda_sin_saber() {
    let fake = install_partial_catalog(SOLO_A, SOLO_A);
    let started = std::time::Instant::now();

    let result = list_models(&fake.dirs(), Duration::from_secs(8)).await;

    assert_eq!(
        opencode_efforts(&result),
        [Some(vec!["low".to_owned()]), None]
    );
    assert!(started.elapsed() < Duration::from_secs(6));
    assert!(!process_alive(&server_pid(&fake)));
}
