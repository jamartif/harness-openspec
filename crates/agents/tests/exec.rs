use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use harness_agents::{
    Access, AgentError, AgentRequest, AgentRunner, CliAgentRunner, ExecCli, ModelChoice, SearchDirs,
};
use serde_json::json;
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

const CLAUDE_OK: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"texto","structured_output":{"a":1},"total_cost_usd":0.005,"api_error_status":null,"modelUsage":{"claude-haiku-5-5":{"inputTokens":1553,"outputTokens":4026,"cacheReadInputTokens":30846,"cacheCreationInputTokens":12878,"costUSD":0.005}}}"#;
const CLAUDE_OK_SIN_JSON: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"texto","total_cost_usd":0.005,"api_error_status":null,"modelUsage":{"claude-haiku-5-5":{"inputTokens":1553,"outputTokens":4026,"cacheReadInputTokens":30846,"cacheCreationInputTokens":12878,"costUSD":0.005}}}"#;
const CLAUDE_MODELO_INEXISTENTE: &str = r#"{"type":"result","subtype":"success","is_error":true,"api_error_status":404,"result":"There's an issue with the selected model (no-existe). It may not exist or you may not have access to it.","total_cost_usd":0,"modelUsage":{}}"#;
const OPENCODE_OK: &str = "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"hola\"}}\n{\"type\":\"step_finish\",\"part\":{\"type\":\"step-finish\",\"reason\":\"stop\",\"cost\":0,\"tokens\":{\"input\":256,\"output\":198,\"reasoning\":365,\"cache\":{\"read\":4096,\"write\":0}}}}";
const OPENCODE_MODELO_INEXISTENTE: &str = r#"{"type":"error","error":{"type":"provider.no-route","message":"Model unavailable: opencode-go/no-existe"}}"#;

struct Fake {
    temp: tempfile::TempDir,
    bin: PathBuf,
    out: PathBuf,
    work: PathBuf,
}

impl Fake {
    fn new() -> Self {
        let temp = tempdir().unwrap();
        let root = temp.path();
        let bin = root.join("bin");
        let out = root.join("out");
        let work = root.join("work");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&out).unwrap();
        fs::create_dir_all(&work).unwrap();
        Self {
            temp,
            bin,
            out,
            work,
        }
    }

    fn install(&self, name: &str, code: i32, stdout: &str, stderr: &str, sleep_after: bool) {
        self.set_response(stdout, stderr);
        let sleep = if sleep_after { "/bin/sleep 30\n" } else { "" };
        let script = format!(
            concat!(
                "#!/bin/sh\n",
                "for a in \"$@\"; do\n",
                "  printf '%s\\n' \"$a\"\n",
                "done > {args}\n",
                "/usr/bin/env > {env}\n",
                "/bin/cat > {stdin}\n",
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
            args = shell_quote(&self.out.join("args.txt")),
            env = shell_quote(&self.out.join("env.txt")),
            stdin = shell_quote(&self.out.join("stdin.txt")),
            config_home = shell_quote(&self.out.join("config_home.txt")),
            config_list = shell_quote(&self.out.join("config_list.txt")),
            stdout = shell_quote(&self.out.join("stdout.txt")),
            stderr = shell_quote(&self.out.join("stderr.txt")),
            sleep = sleep,
            code = code,
        );
        let path = self.bin.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn set_response(&self, stdout: &str, stderr: &str) {
        fs::write(self.out.join("stdout.txt"), stdout).unwrap();
        fs::write(self.out.join("stderr.txt"), stderr).unwrap();
    }

    fn dirs(&self) -> SearchDirs {
        SearchDirs::new(vec![self.bin.clone()])
    }

    fn runner(&self) -> CliAgentRunner {
        CliAgentRunner::new(self.dirs())
    }

    fn request(
        &self,
        cli: ExecCli,
        model: &str,
        access: Access,
        prompt: &str,
        schema: Option<serde_json::Value>,
        timeout: Duration,
    ) -> AgentRequest {
        AgentRequest {
            choice: ModelChoice {
                cli,
                model: model.to_owned(),
            },
            access,
            cwd: self.work.clone(),
            prompt: prompt.to_owned(),
            schema,
            timeout,
            proc_dir: None,
        }
    }

    fn args(&self) -> Vec<String> {
        fs::read_to_string(self.out.join("args.txt"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn env(&self) -> HashMap<String, String> {
        fs::read_to_string(self.out.join("env.txt"))
            .unwrap()
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    }

    fn stdin(&self) -> String {
        fs::read_to_string(self.out.join("stdin.txt")).unwrap()
    }

    fn config_home(&self) -> String {
        fs::read_to_string(self.out.join("config_home.txt"))
            .unwrap()
            .trim_end_matches('\n')
            .to_owned()
    }

    fn config_list(&self) -> Vec<String> {
        fs::read_to_string(self.out.join("config_list.txt"))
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

const TIMEOUT: Duration = Duration::from_secs(5);

#[tokio::test]
async fn claude_argumentos_exactos_por_acceso_y_prompt_por_stdin() {
    let fake = Fake::new();
    fake.install("claude", 0, CLAUDE_OK_SIN_JSON, "", false);
    let runner = fake.runner();
    let cancel = CancellationToken::new();

    let reply = runner
        .run(
            fake.request(
                ExecCli::Claude,
                "claude-haiku-5-5",
                Access::ReadOnly,
                "hola prompt",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(reply.text, "texto");
    assert_eq!(reply.json, None);
    assert_eq!(reply.usage.cost_usd, Some(0.005));
    assert_eq!(reply.usage.input_tokens, Some(1553 + 30846 + 12878));
    assert_eq!(reply.usage.output_tokens, Some(4026));
    assert_eq!(
        fake.args(),
        [
            "-p",
            "--model",
            "claude-haiku-5-5",
            "--setting-sources",
            "",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--no-session-persistence",
            "--output-format",
            "json",
            "--tools",
            "Read,Glob,Grep",
            "--permission-mode",
            "default",
            "--settings",
            r#"{"permissions":{"deny":["Read(**/.env)","Read(**/.env.*)"]}}"#,
        ]
    );
    assert_eq!(fake.stdin(), "hola prompt");
    assert!(!fake.args().iter().any(|arg| arg.contains("hola prompt")));

    fake.set_response(CLAUDE_OK, "");
    let schema = json!({"type": "object", "properties": {"a": {"type": "number"}}});
    let reply = runner
        .run(
            fake.request(
                ExecCli::Claude,
                "claude-opus-5-6",
                Access::EditFiles,
                "otra petición",
                Some(schema.clone()),
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(reply.text, "texto");
    assert_eq!(reply.json, Some(json!({"a": 1})));
    assert_eq!(
        fake.args(),
        [
            "-p",
            "--model",
            "claude-opus-5-6",
            "--setting-sources",
            "",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--no-session-persistence",
            "--output-format",
            "json",
            "--tools",
            "Read,Glob,Grep,Edit,Write",
            "--permission-mode",
            "acceptEdits",
            "--settings",
            r#"{"permissions":{"deny":["Read(**/.env)","Read(**/.env.*)"]}}"#,
            "--json-schema",
            &schema.to_string(),
        ]
    );
    assert_eq!(fake.stdin(), "otra petición");
}

#[tokio::test]
async fn opencode_argumentos_entorno_y_prompt_con_esquema() {
    let fake = Fake::new();
    fake.install("opencode", 0, OPENCODE_OK, "", false);
    let runner = fake.runner();
    let cancel = CancellationToken::new();

    let reply = runner
        .run(
            fake.request(
                ExecCli::OpenCode,
                "opencode-go/deepseek-v4.1-flash",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(reply.text, "hola");
    assert_eq!(reply.json, None);
    assert_eq!(reply.usage.cost_usd, None);
    assert_eq!(reply.usage.input_tokens, Some(256 + 4096));
    assert_eq!(reply.usage.output_tokens, Some(198 + 365));
    assert_eq!(
        fake.args(),
        [
            "run",
            "--standalone",
            "--format",
            "json",
            "-m",
            "opencode-go/deepseek-v4.1-flash",
        ]
    );
    assert_eq!(fake.stdin(), "hola");
    let env = fake.env();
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
    let config_home = fake.config_home();
    assert!(!config_home.is_empty());
    assert!(fake.config_list().is_empty());
    assert!(!Path::new(&config_home).exists());

    let schema = json!({"type": "object", "properties": {"a": {"type": "number"}}});
    let stdout = format!(
        "{}\n{}\n",
        json!({
            "type": "text",
            "part": {
                "type": "text",
                "text": "Aquí está:\n```json\n{\"a\":1}\n```"
            }
        }),
        json!({
            "type": "step_finish",
            "part": {
                "type": "step-finish",
                "reason": "stop",
                "cost": 0,
                "tokens": {
                    "input": 256,
                    "output": 198,
                    "reasoning": 365,
                    "cache": {"read": 4096, "write": 0}
                }
            }
        })
    );
    fake.set_response(&stdout, "");
    let reply = runner
        .run(
            fake.request(
                ExecCli::OpenCode,
                "opencode-go/deepseek-v4.1-flash",
                Access::EditFiles,
                "petición con esquema",
                Some(schema.clone()),
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(reply.json, Some(json!({"a": 1})));
    assert!(reply.text.contains("```json"));
    let stdin = fake.stdin();
    assert!(stdin.starts_with("petición con esquema\n\n"));
    assert!(stdin.contains("objeto JSON"));
    assert!(stdin.contains(&schema.to_string()));
    assert!(!fake.args().iter().any(|arg| arg.contains("petición")));
    let env = fake.env();
    let config: serde_json::Value =
        serde_json::from_str(env.get("OPENCODE_CONFIG_CONTENT").unwrap()).unwrap();
    assert_eq!(config["permission"]["edit"], json!("allow"));
    assert_eq!(config["permission"]["write"], json!("allow"));
    assert_eq!(config["permission"]["*"], json!("deny"));
}

#[tokio::test]
async fn opencode_sustituye_xdg_config_home_del_entorno() {
    let fake = Fake::new();
    fake.install("opencode", 0, OPENCODE_OK, "", false);
    let sentinel = fake.temp.path().join("config-del-usuario");
    fs::create_dir_all(&sentinel).unwrap();
    let previous = std::env::var_os("XDG_CONFIG_HOME");
    std::env::set_var("XDG_CONFIG_HOME", &sentinel);
    let result = fake
        .runner()
        .run(
            fake.request(
                ExecCli::OpenCode,
                "opencode-go/deepseek-v4.1-flash",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await;
    match previous {
        Some(value) => std::env::set_var("XDG_CONFIG_HOME", value),
        None => std::env::remove_var("XDG_CONFIG_HOME"),
    }
    assert!(result.is_ok());
    let config_home = fake.config_home();
    assert_ne!(config_home, sentinel.to_string_lossy());
    assert!(fake.config_list().is_empty());
    assert!(!Path::new(&config_home).exists());
}

#[tokio::test]
async fn claude_modelo_inexistente_es_model_unavailable() {
    let fake = Fake::new();
    fake.install("claude", 1, CLAUDE_MODELO_INEXISTENTE, "", false);
    let error = fake
        .runner()
        .run(
            fake.request(
                ExecCli::Claude,
                "no-existe",
                Access::ReadOnly,
                "petición secreta",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        error,
        AgentError::ModelUnavailable(
            "There's an issue with the selected model (no-existe). It may not exist or you may not have access to it.".to_owned()
        )
    );
    assert!(!error.to_string().contains("petición secreta"));
}

#[tokio::test]
async fn claude_json_valido_con_codigo_1_se_acepta() {
    let fake = Fake::new();
    fake.install("claude", 1, CLAUDE_OK_SIN_JSON, "aviso", false);
    let reply = fake
        .runner()
        .run(
            fake.request(
                ExecCli::Claude,
                "claude-haiku-5-5",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(reply.text, "texto");
}

#[tokio::test]
async fn opencode_modelo_inexistente_es_model_unavailable() {
    let fake = Fake::new();
    fake.install("opencode", 1, OPENCODE_MODELO_INEXISTENTE, "", false);
    let error = fake
        .runner()
        .run(
            fake.request(
                ExecCli::OpenCode,
                "opencode-go/no-existe",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        error,
        AgentError::ModelUnavailable("Model unavailable: opencode-go/no-existe".to_owned())
    );

    let salida = format!(
        "{}\n{}",
        r#"{"type":"text","part":{"type":"text","text":"hola"}}"#, OPENCODE_MODELO_INEXISTENTE
    );
    fake.set_response(&salida, "");
    let error = fake
        .runner()
        .run(
            fake.request(
                ExecCli::OpenCode,
                "opencode-go/no-existe",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        error,
        AgentError::ModelUnavailable("Model unavailable: opencode-go/no-existe".to_owned())
    );
}

#[tokio::test]
async fn coste_cero_en_opencode_es_none_y_en_claude_se_conserva() {
    let fake = Fake::new();
    fake.install("opencode", 0, OPENCODE_OK, "", false);
    let reply = fake
        .runner()
        .run(
            fake.request(
                ExecCli::OpenCode,
                "opencode-go/deepseek-v4.1-flash",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(reply.usage.cost_usd, None);

    let claude_cero =
        r#"{"type":"result","is_error":false,"result":"texto","total_cost_usd":0,"modelUsage":{}}"#;
    fake.install("claude", 0, claude_cero, "", false);
    let reply = fake
        .runner()
        .run(
            fake.request(
                ExecCli::Claude,
                "claude-haiku-5-5",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(reply.usage.cost_usd, Some(0.0));
    assert_eq!(reply.usage.input_tokens, None);
    assert_eq!(reply.usage.output_tokens, None);
}

#[tokio::test]
async fn limite_de_tiempo_es_timeout_aunque_haya_salida() {
    for (cli, name, stdout) in [
        (ExecCli::Claude, "claude", CLAUDE_OK),
        (ExecCli::OpenCode, "opencode", OPENCODE_OK),
    ] {
        let fake = Fake::new();
        fake.install(name, 0, stdout, "", true);
        let start = Instant::now();
        let error = fake
            .runner()
            .run(
                fake.request(
                    cli,
                    "modelo",
                    Access::ReadOnly,
                    "hola",
                    None,
                    Duration::from_millis(200),
                ),
                &CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert_eq!(error, AgentError::Timeout);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}

#[tokio::test]
async fn cancelacion_es_cancelled_aunque_haya_salida() {
    let fake = Fake::new();
    fake.install("claude", 0, CLAUDE_OK, "", true);
    let token = CancellationToken::new();
    let child = token.clone();
    let handle = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        child.cancel();
    });
    let start = Instant::now();
    let error = fake
        .runner()
        .run(
            fake.request(
                ExecCli::Claude,
                "claude-haiku-5-5",
                Access::ReadOnly,
                "hola",
                None,
                Duration::from_secs(10),
            ),
            &token,
        )
        .await
        .unwrap_err();
    handle.await.unwrap();
    assert_eq!(error, AgentError::Cancelled);
    assert!(start.elapsed() < Duration::from_secs(5));

    let ya_cancelado = CancellationToken::new();
    ya_cancelado.cancel();
    let error = fake
        .runner()
        .run(
            fake.request(
                ExecCli::Claude,
                "claude-haiku-5-5",
                Access::ReadOnly,
                "hola",
                None,
                Duration::from_secs(10),
            ),
            &ya_cancelado,
        )
        .await
        .unwrap_err();
    assert_eq!(error, AgentError::Cancelled);
}

#[tokio::test]
async fn cli_ausente_es_not_installed() {
    let fake = Fake::new();
    let runner = fake.runner();
    for cli in [ExecCli::Claude, ExecCli::OpenCode] {
        let error = runner
            .run(
                fake.request(cli, "modelo", Access::ReadOnly, "hola", None, TIMEOUT),
                &CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert_eq!(error, AgentError::NotInstalled);
    }
}

#[tokio::test]
async fn modelo_que_empieza_por_guion_falla_sin_lanzar() {
    let nombre = "HARNESS_EXEC_TEST_SECRET";
    let anterior = std::env::var_os(nombre);
    std::env::set_var(nombre, "NO_DEBE_APARECER_XYZ");
    for (cli, name) in [(ExecCli::Claude, "claude"), (ExecCli::OpenCode, "opencode")] {
        let fake = Fake::new();
        fake.install(name, 0, CLAUDE_OK, "", false);
        let error = fake
            .runner()
            .run(
                fake.request(
                    cli,
                    "-peligro",
                    Access::ReadOnly,
                    "PROMPT_SECRETO_XYZ",
                    None,
                    TIMEOUT,
                ),
                &CancellationToken::new(),
            )
            .await
            .unwrap_err();
        let AgentError::Failed(message) = error else {
            panic!("se esperaba Failed, llegó {error:?}");
        };
        assert!(!message.contains("PROMPT_SECRETO_XYZ"));
        assert!(!message.contains("NO_DEBE_APARECER_XYZ"));
        assert!(!fake.out.join("args.txt").exists());
        assert!(!fake.out.join("stdin.txt").exists());
    }
    match anterior {
        Some(value) => std::env::set_var(nombre, value),
        None => std::env::remove_var(nombre),
    }
}

#[tokio::test]
async fn entorno_filtrado_y_path_con_todas_las_carpetas_de_busqueda() {
    let fake = Fake::new();
    fake.install("claude", 0, CLAUDE_OK, "", false);
    let extra = fake.temp.path().join("extra");
    fs::create_dir_all(&extra).unwrap();
    let dirs = SearchDirs::new(vec![extra.clone(), fake.bin.clone()]);
    let runner = CliAgentRunner::new(dirs);
    let nombre = "HARNESS_EXEC_TEST_SECRET";
    let anterior = std::env::var_os(nombre);
    std::env::set_var(nombre, "NO_DEBE_APARECER_XYZ");
    let result = runner
        .run(
            fake.request(
                ExecCli::Claude,
                "claude-haiku-5-5",
                Access::ReadOnly,
                "PROMPT_SECRETO_XYZ",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await;
    match anterior {
        Some(value) => std::env::set_var(nombre, value),
        None => std::env::remove_var(nombre),
    }
    assert!(result.is_ok());
    let env = fake.env();
    let expected_path = std::env::join_paths([&extra, &fake.bin]).unwrap();
    assert_eq!(
        env.get("PATH"),
        Some(&expected_path.to_string_lossy().into_owned())
    );
    assert!(!env.contains_key(nombre));
    let env_text = fs::read_to_string(fake.out.join("env.txt")).unwrap();
    assert!(!env_text.contains("NO_DEBE_APARECER_XYZ"));
    assert!(!fake.stdin().contains("NO_DEBE_APARECER_XYZ"));
}

#[tokio::test]
async fn codigo_distinto_de_cero_sin_json_falla_con_stderr() {
    let fake = Fake::new();
    fake.install("claude", 1, "", "fallo visible en stderr", false);
    let error = fake
        .runner()
        .run(
            fake.request(
                ExecCli::Claude,
                "claude-haiku-5-5",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        error,
        AgentError::Failed("fallo visible en stderr".to_owned())
    );

    fake.install("opencode", 1, OPENCODE_OK, "fallo de opencode", false);
    let error = fake
        .runner()
        .run(
            fake.request(
                ExecCli::OpenCode,
                "opencode-go/deepseek-v4.1-flash",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(error, AgentError::Failed("fallo de opencode".to_owned()));
}

#[tokio::test]
async fn esquema_sin_json_legible_es_invalid_reply() {
    let fake = Fake::new();
    fake.install(
        "claude",
        0,
        r#"{"type":"result","is_error":false,"result":"sin json"}"#,
        "",
        false,
    );
    let error = fake
        .runner()
        .run(
            fake.request(
                ExecCli::Claude,
                "claude-haiku-5-5",
                Access::ReadOnly,
                "PROMPT_SECRETO_XYZ",
                Some(json!({"type": "object"})),
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AgentError::InvalidReply(_)));
    assert!(!error.to_string().contains("PROMPT_SECRETO_XYZ"));

    fake.install(
        "opencode",
        0,
        r#"{"type":"text","part":{"type":"text","text":"sin json"}}"#,
        "",
        false,
    );
    let error = fake
        .runner()
        .run(
            fake.request(
                ExecCli::OpenCode,
                "opencode-go/deepseek-v4.1-flash",
                Access::ReadOnly,
                "PROMPT_SECRETO_XYZ",
                Some(json!({"type": "object"})),
                TIMEOUT,
            ),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AgentError::InvalidReply(_)));
    assert!(!error.to_string().contains("PROMPT_SECRETO_XYZ"));
}
