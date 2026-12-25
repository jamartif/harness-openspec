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
                "printf '%s\\n' \"${{TMPDIR-}}\" > {tmpdir}\n",
                "printf '%s\\n' \"${{CODEX_HOME-}}\" > {codex_home}\n",
                "if [ -d \"${{CODEX_HOME-}}\" ]; then\n",
                "  /bin/ls -A \"${{CODEX_HOME-}}\" > {codex_list}\n",
                "  if [ -L \"${{CODEX_HOME-}}/auth.json\" ]; then\n",
                "    /usr/bin/readlink \"${{CODEX_HOME-}}/auth.json\" > {codex_auth}\n",
                "  else\n",
                "    : > {codex_auth}\n",
                "  fi\n",
                "else\n",
                "  : > {codex_list}\n",
                "  : > {codex_auth}\n",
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
            args = shell_quote(&self.out.join("args.txt")),
            env = shell_quote(&self.out.join("env.txt")),
            stdin = shell_quote(&self.out.join("stdin.txt")),
            config_home = shell_quote(&self.out.join("config_home.txt")),
            config_list = shell_quote(&self.out.join("config_list.txt")),
            tmpdir = shell_quote(&self.out.join("tmpdir.txt")),
            codex_home = shell_quote(&self.out.join("codex_home.txt")),
            codex_list = shell_quote(&self.out.join("codex_list.txt")),
            codex_auth = shell_quote(&self.out.join("codex_auth.txt")),
            copilot_home = shell_quote(&self.out.join("copilot_home.txt")),
            copilot_list = shell_quote(&self.out.join("copilot_list.txt")),
            stdout = shell_quote(&self.out.join("stdout.txt")),
            stderr = shell_quote(&self.out.join("stderr.txt")),
            sleep = sleep,
            code = code,
        );
        let path = self.bin.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn install_script(&self, name: &str, script: &str) {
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
                effort: None,
            },
            access,
            cwd: self.work.clone(),
            prompt: prompt.to_owned(),
            schema,
            timeout,
            proc_dir: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn request_with_effort(
        &self,
        cli: ExecCli,
        model: &str,
        effort: Option<&str>,
        access: Access,
        prompt: &str,
        schema: Option<serde_json::Value>,
        timeout: Duration,
    ) -> AgentRequest {
        let mut request = self.request(cli, model, access, prompt, schema, timeout);
        request.choice.effort = effort.map(str::to_owned);
        request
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

    fn line_file(&self, name: &str) -> String {
        fs::read_to_string(self.out.join(name))
            .unwrap_or_else(|err| panic!("no se pudo leer {name}: {err}"))
            .trim_end_matches('\n')
            .to_owned()
    }

    fn tmpdir(&self) -> String {
        self.line_file("tmpdir.txt")
    }

    fn codex_home(&self) -> String {
        self.line_file("codex_home.txt")
    }

    fn codex_list(&self) -> Vec<String> {
        fs::read_to_string(self.out.join("codex_list.txt"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn codex_auth(&self) -> String {
        self.line_file("codex_auth.txt")
    }

    fn copilot_home(&self) -> String {
        self.line_file("copilot_home.txt")
    }

    fn copilot_list(&self) -> Vec<String> {
        fs::read_to_string(self.out.join("copilot_list.txt"))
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

const CODEX_OK: &str = concat!(
    "{\"type\":\"thread.started\",\"thread_id\":\"t\"}\n",
    "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"hola\"}}\n",
    "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":10,\"output_tokens\":4}}\n",
);

fn expected_codex_args(access: Access, model: &str, effort: Option<&str>, d: &str) -> Vec<String> {
    let mode = match access {
        Access::ReadOnly => "read",
        Access::EditFiles => "write",
    };
    let d_json = serde_json::to_string(d).unwrap();
    let fs = format!(
        r#"permissions.harness.filesystem={{":minimal"="read",":slash_tmp"="deny",":tmpdir"="write",{d_json}="read",":project_roots"={{"."="{mode}","**/.env"="deny","**/.env.*"="deny"}}}}"#
    );
    let mut args: Vec<String> = vec![
        "exec",
        "--json",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "--skip-git-repo-check",
        "--strict-config",
        "-m",
        model,
        "-c",
        "default_permissions=\"harness\"",
        "-c",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    args.push(fs);
    args.extend(
        [
            "-c",
            "permissions.harness.network.enabled=false",
            "-c",
            "approval_policy=\"never\"",
            "-c",
            "project_doc_max_bytes=0",
            "-c",
            "skills.include_instructions=false",
            "-c",
            "web_search=\"disabled\"",
        ]
        .into_iter()
        .map(str::to_owned),
    );
    if let Some(effort) = effort {
        args.extend([
            "-c".to_owned(),
            format!(r#"model_reasoning_effort="{effort}""#),
        ]);
    }
    args.extend(
        [
            "--disable",
            "apps",
            "--disable",
            "plugins",
            "--disable",
            "hooks",
            "--disable",
            "multi_agent",
            "--disable",
            "browser_use",
            "--disable",
            "computer_use",
            "--disable",
            "image_generation",
            "--disable",
            "goals",
            "-",
        ]
        .into_iter()
        .map(str::to_owned),
    );
    args
}

fn expected_copilot_args(
    access: Access,
    model: &str,
    effort: Option<&str>,
    usage_file: &str,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--model",
        model,
        "--output-format",
        "json",
        "--stream",
        "off",
        "--no-color",
        "--log-level",
        "none",
        "--no-auto-update",
        "--no-custom-instructions",
        "--disable-builtin-mcps",
        "--no-ask-user",
        "--disallow-temp-dir",
        "--usage-output-file",
        usage_file,
        "--available-tools",
        "view",
        "grep",
        "rg",
        "glob",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    if matches!(access, Access::EditFiles) {
        args.extend(["edit", "create", "apply_patch"].map(str::to_owned));
        args.extend(["--allow-tool", "write"].map(str::to_owned));
    }
    args.extend(["--deny-tool", "shell"].map(str::to_owned));
    if matches!(access, Access::ReadOnly) {
        args.push("write".to_owned());
    }
    args.extend(["read(.env)", "read(.env.*)", "write(.env)", "write(.env.*)"].map(str::to_owned));
    if let Some(effort) = effort {
        args.extend(["--reasoning-effort", effort].map(str::to_owned));
    }
    args
}

#[tokio::test]
async fn codex_argumentos_entorno_auth_permisos_y_limpieza() {
    let fake = Fake::new();
    let previous_tmpdir = std::env::var_os("TMPDIR");

    fake.install("codex", 0, CODEX_OK, "", false);
    let runner = fake.runner();
    let cancel = CancellationToken::new();
    let reply = runner
        .run(
            fake.request(
                ExecCli::Codex,
                "gpt-5.6",
                Access::ReadOnly,
                "hola prompt",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(reply.text, "hola");
    assert_eq!(reply.json, None);
    assert_eq!(
        reply.usage,
        harness_agents::Usage {
            cost_usd: None,
            input_tokens: Some(10),
            output_tokens: Some(4),
            model: None,
        }
    );
    let canonical = fs::canonicalize(fake.bin.join("codex")).unwrap();
    assert_eq!(
        fake.args(),
        expected_codex_args(
            Access::ReadOnly,
            "gpt-5.6",
            None,
            &canonical.to_string_lossy()
        )
    );
    assert_eq!(fake.stdin(), "hola prompt");
    assert!(!fake.args().iter().any(|arg| arg.contains("hola prompt")));
    let env = fake.env();
    assert_eq!(
        env.get("PATH"),
        Some(&fake.bin.to_string_lossy().into_owned())
    );
    let tmpdir = fake.tmpdir();
    let codex_home = fake.codex_home();
    assert!(!tmpdir.is_empty());
    assert!(!codex_home.is_empty());
    if let Some(previous) = previous_tmpdir.as_deref() {
        assert_ne!(Path::new(&tmpdir), Path::new(previous));
    }
    assert_ne!(Path::new(&tmpdir), Path::new(&codex_home));
    assert!(!Path::new(&tmpdir).starts_with(Path::new(&codex_home)));
    assert!(!Path::new(&codex_home).starts_with(Path::new(&tmpdir)));
    let codex_list = fake.codex_list();
    assert!(
        codex_list.is_empty() || codex_list == ["auth.json"],
        "CODEX_HOME temporal contiene algo inesperado: {codex_list:?}"
    );
    if codex_list == ["auth.json"] {
        assert!(Path::new(&fake.codex_auth()).is_absolute());
    }
    assert!(!Path::new(&tmpdir).exists());
    assert!(!Path::new(&codex_home).exists());

    fake.set_response(CODEX_OK, "");
    let reply = runner
        .run(
            fake.request(
                ExecCli::Codex,
                "gpt-5.6",
                Access::EditFiles,
                "otra",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(reply.text, "hola");
    let canonical = fs::canonicalize(fake.bin.join("codex")).unwrap();
    assert_eq!(
        fake.args(),
        expected_codex_args(
            Access::EditFiles,
            "gpt-5.6",
            None,
            &canonical.to_string_lossy()
        )
    );
    assert!(!Path::new(&fake.tmpdir()).exists());
    assert!(!Path::new(&fake.codex_home()).exists());

    fake.install("codex", 1, "", "fallo de codex", false);
    let error = runner
        .run(
            fake.request(
                ExecCli::Codex,
                "gpt-5.6",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap_err();
    assert_eq!(error, AgentError::Failed("fallo de codex".to_owned()));
    assert!(!Path::new(&fake.tmpdir()).exists());
    assert!(!Path::new(&fake.codex_home()).exists());

    fake.install("codex", 0, CODEX_OK, "", true);
    let start = Instant::now();
    let error = runner
        .run(
            fake.request(
                ExecCli::Codex,
                "gpt-5.6",
                Access::ReadOnly,
                "hola",
                None,
                Duration::from_millis(200),
            ),
            &cancel,
        )
        .await
        .unwrap_err();
    assert_eq!(error, AgentError::Timeout);
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(!Path::new(&fake.tmpdir()).exists());
    assert!(!Path::new(&fake.codex_home()).exists());
}

fn install_copilot_fake(fake: &Fake, sleep: &str, code: i32) {
    let file = |name: &str| shell_quote(&fake.out.join(name));
    let script = format!(
        concat!(
            "#!/bin/sh\n",
            "usage=''\n",
            "prev=''\n",
            ": > {args}\n",
            "for a in \"$@\"; do\n",
            "  printf '%s\\n' \"$a\" >> {args}\n",
            "  if [ \"$prev\" = '--usage-output-file' ]; then usage=\"$a\"; fi\n",
            "  prev=\"$a\"\n",
            "done\n",
            "printf '%s\\n' \"$usage\" > {usage_path}\n",
            "/usr/bin/env > {env}\n",
            "/bin/cat > {stdin}\n",
            "printf '%s\\n' \"${{COPILOT_HOME-}}\" > {copilot_home}\n",
            "if [ -d \"${{COPILOT_HOME-}}\" ]; then\n",
            "  /bin/ls -A \"${{COPILOT_HOME-}}\" > {copilot_list}\n",
            "else\n",
            "  : > {copilot_list}\n",
            "fi\n",
            "if [ -n \"$usage\" ] && [ -f {usage_response} ]; then\n",
            "  /bin/cat {usage_response} > \"$usage\"\n",
            "fi\n",
            "/bin/cat {stdout}\n",
            "/bin/cat {stderr} >&2\n",
            "{sleep}\n",
            "exit {code}\n",
        ),
        args = file("args.txt"),
        usage_path = file("usage_path.txt"),
        env = file("env.txt"),
        stdin = file("stdin.txt"),
        copilot_home = file("copilot_home.txt"),
        copilot_list = file("copilot_list.txt"),
        usage_response = file("usage_response.json"),
        stdout = file("stdout.txt"),
        stderr = file("stderr.txt"),
        sleep = sleep,
        code = code,
    );
    fake.install_script("copilot", &script);
}

#[tokio::test]
async fn copilot_argumentos_entorno_permisos_uso_y_limpieza() {
    let fake = Fake::new();
    fs::write(
        fake.out.join("usage_response.json"),
        r#"{"modelMetrics":{"gpt-6-luna":{"usage":{"inputTokens":10,"outputTokens":5}},"otro":{"usage":{"inputTokens":2,"outputTokens":1}}}}"#,
    )
    .unwrap();
    fake.set_response(
        concat!(
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"hola\",\"model\":\"gpt-6-luna\"}}\n",
            "{\"type\":\"result\",\"exitCode\":0}\n",
        ),
        "",
    );
    install_copilot_fake(&fake, "", 0);
    let runner = fake.runner();
    let cancel = CancellationToken::new();
    let reply = runner
        .run(
            fake.request(
                ExecCli::Copilot,
                "auto",
                Access::ReadOnly,
                "petición",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(reply.text, "hola");
    assert_eq!(reply.json, None);
    assert_eq!(
        reply.usage,
        harness_agents::Usage {
            cost_usd: None,
            input_tokens: Some(12),
            output_tokens: Some(6),
            model: Some("gpt-6-luna".to_owned()),
        }
    );
    let usage_path = fake.line_file("usage_path.txt");
    assert_eq!(
        fake.args(),
        expected_copilot_args(Access::ReadOnly, "auto", None, &usage_path)
    );
    assert_eq!(fake.stdin(), "petición");
    assert!(!fake.args().iter().any(|arg| arg.contains("petición")));
    let env = fake.env();
    assert_eq!(
        env.get("PATH"),
        Some(&fake.bin.to_string_lossy().into_owned())
    );
    let copilot_home = fake.copilot_home();
    assert!(!copilot_home.is_empty());
    // Solo puede estar la cuenta del usuario, si este equipo tiene una.
    assert!(fake.copilot_list().iter().all(|name| name == "config.json"));
    assert!(!Path::new(&copilot_home).exists());
    let usage_dir = Path::new(&usage_path).parent().unwrap();
    assert_ne!(usage_dir, Path::new(&copilot_home));
    assert!(!usage_dir.exists());

    fs::remove_file(fake.out.join("usage_response.json")).unwrap();
    fake.set_response(
        concat!(
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"otra\",\"model\":\"gpt-6-luna\"}}\n",
            "{\"type\":\"result\",\"exitCode\":0}\n",
        ),
        "",
    );
    let reply = runner
        .run(
            fake.request(
                ExecCli::Copilot,
                "gpt-6-luna",
                Access::EditFiles,
                "editar",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(reply.text, "otra");
    assert_eq!(reply.usage.model, None);
    assert_eq!(reply.usage.input_tokens, None);
    assert_eq!(reply.usage.output_tokens, None);
    let usage_path = fake.line_file("usage_path.txt");
    assert_eq!(
        fake.args(),
        expected_copilot_args(Access::EditFiles, "gpt-6-luna", None, &usage_path)
    );
    assert!(!Path::new(&fake.copilot_home()).exists());
    assert!(!Path::new(&usage_path).parent().unwrap().exists());

    fake.set_response(
        concat!(
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"hola\",\"model\":\"auto\"}}\n",
            "{\"type\":\"result\",\"exitCode\":0}\n",
        ),
        "",
    );
    install_copilot_fake(&fake, "/bin/sleep 30", 0);
    let start = Instant::now();
    let error = runner
        .run(
            fake.request(
                ExecCli::Copilot,
                "auto",
                Access::ReadOnly,
                "hola",
                None,
                Duration::from_millis(200),
            ),
            &cancel,
        )
        .await
        .unwrap_err();
    assert_eq!(error, AgentError::Timeout);
    assert!(start.elapsed() < Duration::from_secs(3));
    let usage_path = fake.line_file("usage_path.txt");
    assert!(!Path::new(&fake.copilot_home()).exists());
    assert!(!Path::new(&usage_path).parent().unwrap().exists());
}

#[tokio::test]
async fn copilot_errores_y_respuestas_invalidas() {
    let fake = Fake::new();
    let runner = fake.runner();
    let cancel = CancellationToken::new();
    fake.install(
        "copilot",
        1,
        r#"{"type":"session.error","data":{"message":"Model auto not available"}}"#,
        "",
        false,
    );
    let error = runner
        .run(
            fake.request(
                ExecCli::Copilot,
                "auto",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap_err();
    assert_eq!(
        error,
        AgentError::ModelUnavailable("Model auto not available".to_owned())
    );
    let copilot_home = fake.copilot_home();
    assert!(!Path::new(&copilot_home).exists());

    fake.install(
        "copilot",
        0,
        r#"{"type":"assistant.message","data":{"content":"hola","model":"auto"}}"#,
        "",
        false,
    );
    let error = runner
        .run(
            fake.request(
                ExecCli::Copilot,
                "auto",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AgentError::InvalidReply(_)));

    fake.install("copilot", 2, "", "fallo visible", false);
    let error = runner
        .run(
            fake.request(
                ExecCli::Copilot,
                "auto",
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap_err();
    assert_eq!(error, AgentError::Failed("fallo visible".to_owned()));

    fake.install(
        "copilot",
        0,
        "{\"type\":\"assistant.message\",\"data\":{\"content\":\"no json\",\"model\":\"auto\"}}\n{\"type\":\"result\",\"exitCode\":0}\n",
        "",
        false,
    );
    let error = runner
        .run(
            fake.request(
                ExecCli::Copilot,
                "auto",
                Access::ReadOnly,
                "hola",
                Some(json!({"type": "object"})),
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AgentError::InvalidReply(_)));
    assert!(!Path::new(&fake.copilot_home()).exists());
}

#[tokio::test]
async fn codex_y_copilot_respetan_cancelacion_y_limpieza() {
    for (cli, name, ok) in [
        (ExecCli::Codex, "codex", CODEX_OK),
        (
            ExecCli::Copilot,
            "copilot",
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"hola\",\"model\":\"auto\"}}\n{\"type\":\"result\",\"exitCode\":0}\n",
        ),
    ] {
        let fake = Fake::new();
        if cli == ExecCli::Copilot {
            fake.set_response(ok, "");
            install_copilot_fake(&fake, "/bin/sleep 30", 0);
        } else {
            fake.install(name, 0, ok, "", true);
        }
        let token = CancellationToken::new();
        let child = token.clone();
        let marker = fake.out.join(if cli == ExecCli::Copilot {
            "copilot_home.txt"
        } else {
            "codex_home.txt"
        });
        let handle = tokio::spawn(async move {
            let deadline = Instant::now() + Duration::from_secs(2);
            while !marker.exists() {
                assert!(Instant::now() < deadline, "no llegó el marcador");
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
            child.cancel();
        });
        let start = Instant::now();
        let error = fake
            .runner()
            .run(
                fake.request(cli, "modelo", Access::ReadOnly, "hola", None, Duration::from_secs(10)),
                &token,
            )
            .await
            .unwrap_err();
        handle.await.unwrap();
        assert_eq!(error, AgentError::Cancelled, "{cli}");
        assert!(start.elapsed() < Duration::from_secs(3));
        if cli == ExecCli::Codex {
            assert!(!Path::new(&fake.tmpdir()).exists());
            assert!(!Path::new(&fake.codex_home()).exists());
        } else {
            assert!(!Path::new(&fake.copilot_home()).exists());
            let usage_path = fake.line_file("usage_path.txt");
            if !usage_path.is_empty() {
                assert!(!Path::new(&usage_path).parent().unwrap().exists());
            }
        }
    }
}

#[tokio::test]
async fn las_cuatro_cli_añaden_su_argumento_de_esfuerzo() {
    let cancel = CancellationToken::new();

    let fake = Fake::new();
    fake.install("claude", 0, CLAUDE_OK_SIN_JSON, "", false);
    fake.runner()
        .run(
            fake.request_with_effort(
                ExecCli::Claude,
                "claude-opus-5-6",
                Some("high"),
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    let args = fake.args();
    assert_eq!(args[args.len() - 2..], ["--effort", "high"]);

    let fake = Fake::new();
    fake.install("codex", 0, CODEX_OK, "", false);
    fake.runner()
        .run(
            fake.request_with_effort(
                ExecCli::Codex,
                "gpt-5.6",
                Some("high"),
                Access::EditFiles,
                "hola",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    let canonical = fs::canonicalize(fake.bin.join("codex")).unwrap();
    assert_eq!(
        fake.args(),
        expected_codex_args(
            Access::EditFiles,
            "gpt-5.6",
            Some("high"),
            &canonical.to_string_lossy()
        )
    );

    let fake = Fake::new();
    fake.install("opencode", 0, OPENCODE_OK, "", false);
    fake.runner()
        .run(
            fake.request_with_effort(
                ExecCli::OpenCode,
                "opencode-go/deepseek-v4.1-flash",
                Some("high"),
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(
        fake.args(),
        [
            "run",
            "--standalone",
            "--format",
            "json",
            "-m",
            "opencode-go/deepseek-v4.1-flash#high",
        ]
    );

    let fake = Fake::new();
    fake.set_response(
        concat!(
            "{\"type\":\"assistant.message\",\"data\":{\"content\":\"hola\",\"model\":\"auto\"}}\n",
            "{\"type\":\"result\",\"exitCode\":0}\n",
        ),
        "",
    );
    install_copilot_fake(&fake, "", 0);
    fake.runner()
        .run(
            fake.request_with_effort(
                ExecCli::Copilot,
                "auto",
                Some("high"),
                Access::ReadOnly,
                "hola",
                None,
                TIMEOUT,
            ),
            &cancel,
        )
        .await
        .unwrap();
    let usage_path = fake.line_file("usage_path.txt");
    assert_eq!(
        fake.args(),
        expected_copilot_args(Access::ReadOnly, "auto", Some("high"), &usage_path)
    );
}

#[tokio::test]
async fn esfuerzo_invalido_falla_sin_lanzar_la_cli() {
    for (cli, name) in [
        (ExecCli::Claude, "claude"),
        (ExecCli::Codex, "codex"),
        (ExecCli::OpenCode, "opencode"),
        (ExecCli::Copilot, "copilot"),
    ] {
        for effort in ["", "ALTO", "--malo", "con espacio"] {
            let fake = Fake::new();
            fake.install(name, 0, "{}", "", false);
            let error = fake
                .runner()
                .run(
                    fake.request_with_effort(
                        cli,
                        "modelo",
                        Some(effort),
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
                AgentError::Failed("el esfuerzo elegido no es válido".to_owned()),
                "{cli} {effort:?}"
            );
            assert!(!fake.out.join("args.txt").exists(), "{cli} {effort:?}");
            assert!(!fake.out.join("stdin.txt").exists(), "{cli} {effort:?}");
        }
    }
}
