#![allow(dead_code)]

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use harness_agents::{
    Access, AgentError, AgentReply, AgentRequest, AgentRunner, SearchDirs, Usage,
};
use harness_core::{ProjectConfig, Store};
use harness_work_items::MemorySecretStore;
use harness_workspace::{ChangeStatus, ChangedFile};
use serde_json::{json, Value};
use tempfile::tempdir;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::runs::RunManager;
use crate::work_items::SecretStores;

// ---------------------------------------------------------------------------
// Git y repositorios temporales
// ---------------------------------------------------------------------------

pub fn git_bin() -> PathBuf {
    let mut dirs = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    for fixed in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs.push(PathBuf::from(fixed));
    }
    for dir in dirs {
        let candidate = dir.join("git");
        if let Ok(meta) = fs::metadata(&candidate) {
            if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
                return candidate;
            }
        }
    }
    panic!("no se encontró git");
}

pub fn test_path() -> std::ffi::OsString {
    let mut dirs = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    for fixed in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs.push(PathBuf::from(fixed));
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| std::ffi::OsString::from("/usr/bin:/bin"))
}

pub fn git_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(git_bin());
    command.arg("-C").arg(dir).args(args);
    command.env_clear();
    command.env("PATH", test_path());
    command.env("HOME", "/nonexistent");
    command.env("LANG", "C");
    command.env("TMPDIR", std::env::temp_dir());
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_NOSYSTEM", "1");
    command.env("GIT_TERMINAL_PROMPT", "0");
    command
}

pub fn run_git(dir: &Path, args: &[&str]) -> Output {
    git_command(dir, args).output().expect("ejecutar git")
}

pub fn git_ok(dir: &Path, args: &[&str]) -> String {
    let output = run_git(dir, args);
    assert!(
        output.status.success(),
        "git {:?} falló: {}\n{}",
        args,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn init_repo(path: &Path, branch: &str) {
    fs::create_dir_all(path).unwrap();
    git_ok(path, &["init", "-q", "-b", branch]);
    git_ok(path, &["config", "user.name", "Prueba"]);
    git_ok(path, &["config", "user.email", "prueba@example.com"]);
    git_ok(path, &["config", "commit.gpgsign", "false"]);
}

pub fn write_file(base: &Path, rel: &str, content: &str) {
    let path = base.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

pub fn commit_all(dir: &Path, message: &str) {
    git_ok(dir, &["add", "-A"]);
    git_ok(
        dir,
        &["-c", "commit.gpgsign=false", "commit", "-q", "-m", message],
    );
}

pub fn snapshot_repo(repo: &Path) -> String {
    format!(
        "HEAD={}\nBRANCH={}\nREFS={}\nSTATUS={}\nAPP={}\nCONFIG={}\n",
        git_ok(repo, &["rev-parse", "HEAD"]),
        git_ok(repo, &["rev-parse", "--abbrev-ref", "HEAD"]),
        git_ok(repo, &["for-each-ref", "--format=%(refname) %(objectname)"]),
        git_ok(repo, &["status", "--porcelain", "--untracked-files=all"]),
        fs::read_to_string(repo.join("src/app.js")).unwrap(),
        fs::read_to_string(repo.join("openspec/config.yaml")).unwrap(),
    )
}

// ---------------------------------------------------------------------------
// Runner falso
// ---------------------------------------------------------------------------

pub type Action = Arc<dyn Fn(&AgentRequest) + Send + Sync>;

pub enum FakeStep {
    Reply(Result<AgentReply, AgentError>),
    Act {
        action: Action,
        reply: Result<AgentReply, AgentError>,
    },
    WaitCancel {
        started: Arc<Notify>,
    },
    WaitReply {
        started: Arc<Notify>,
        release: Arc<Notify>,
        reply: Result<AgentReply, AgentError>,
    },
    WaitCancelGate {
        started: Arc<Notify>,
        cancel_seen: Arc<Notify>,
        release: Arc<Notify>,
        finished: Arc<Notify>,
    },
    Panic {
        started: Arc<Notify>,
    },
    Park {
        started: Arc<Notify>,
    },
}

#[derive(Debug, Clone)]
pub struct RecordedRequest {
    pub function: String,
    pub prompt: String,
    pub cwd: PathBuf,
}

#[derive(Default)]
pub struct FakeRunner {
    queues: Mutex<HashMap<String, VecDeque<FakeStep>>>,
    requests: Mutex<Vec<RecordedRequest>>,
}

/// Capacidad de una llamada de comprobación de especificaciones.
fn drift_capability(req: &AgentRequest) -> Option<&str> {
    req.schema.as_ref()?.pointer("/properties/differences")?;
    let rest = req.prompt.split_once("openspec/specs/")?.1;
    Some(rest.split_once("/spec.md")?.0)
}

pub fn function_name(req: &AgentRequest) -> String {
    let folder = req
        .cwd
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if folder.ends_with("-comprehension") {
        "comprehension".to_owned()
    } else if folder.ends_with("-design") {
        "design".to_owned()
    } else if req
        .schema
        .as_ref()
        .and_then(|schema| schema.pointer("/properties/goal"))
        .is_some()
    {
        "scope".to_owned()
    } else if folder.ends_with("-diff") {
        "diff".to_owned()
    } else if let Some(capability) = drift_capability(req) {
        format!("drift:{capability}")
    } else if req
        .schema
        .as_ref()
        .and_then(|schema| schema.pointer("/properties/changeId"))
        .is_some()
    {
        "drafter".to_owned()
    } else if req
        .schema
        .as_ref()
        .and_then(|schema| schema.pointer("/properties/queries"))
        .is_some()
    {
        "search".to_owned()
    } else if req.schema.is_some() {
        "reviewer".to_owned()
    } else if req.access == Access::EditFiles {
        "implementer".to_owned()
    } else {
        "other".to_owned()
    }
}

impl FakeRunner {
    pub fn push(&self, function: &str, step: FakeStep) {
        self.queues
            .lock()
            .unwrap()
            .entry(function.to_owned())
            .or_default()
            .push_back(step);
    }

    pub fn reply_json(&self, function: &str, value: Value) {
        self.push(function, FakeStep::Reply(Ok(agent_reply_json(value))));
    }

    pub fn reply_error(&self, function: &str, error: AgentError) {
        self.push(function, FakeStep::Reply(Err(error)));
    }

    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().unwrap().clone()
    }
}

pub fn agent_reply_json(value: Value) -> AgentReply {
    AgentReply {
        text: value.to_string(),
        json: Some(value),
        usage: Usage {
            cost_usd: Some(0.01),
            input_tokens: Some(100),
            output_tokens: Some(20),
            model: None,
        },
        duration_ms: 25,
    }
}

impl AgentRunner for FakeRunner {
    fn run<'a>(
        &'a self,
        req: AgentRequest,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<AgentReply, AgentError>> {
        Box::pin(async move {
            let function = function_name(&req);
            let step = {
                let mut queues = self.queues.lock().unwrap();
                let queue = queues
                    .get_mut(&function)
                    .unwrap_or_else(|| panic!("no hay respuestas falsas para {function}"));
                queue
                    .pop_front()
                    .unwrap_or_else(|| panic!("cola falsa vacía para {function}"))
            };
            self.requests.lock().unwrap().push(RecordedRequest {
                function,
                prompt: req.prompt.clone(),
                cwd: req.cwd.clone(),
            });
            match step {
                FakeStep::Reply(result) => result,
                FakeStep::Act { action, reply } => {
                    action(&req);
                    reply
                }
                FakeStep::WaitCancel { started } => {
                    started.notify_one();
                    tokio::select! {
                        _ = cancel.cancelled() => Err(AgentError::Cancelled),
                        _ = std::future::pending::<()>() => unreachable!(),
                    }
                }
                FakeStep::WaitReply {
                    started,
                    release,
                    reply,
                } => {
                    started.notify_one();
                    release.notified().await;
                    reply
                }
                FakeStep::WaitCancelGate {
                    started,
                    cancel_seen,
                    release,
                    finished,
                } => {
                    started.notify_one();
                    tokio::select! {
                        _ = cancel.cancelled() => {}
                        _ = std::future::pending::<()>() => unreachable!(),
                    }
                    cancel_seen.notify_one();
                    release.notified().await;
                    finished.notify_one();
                    Err(AgentError::Cancelled)
                }
                FakeStep::Panic { started } => {
                    started.notify_one();
                    panic!("fallo falso del agente");
                }
                FakeStep::Park { started } => {
                    started.notify_one();
                    std::future::pending::<Result<AgentReply, AgentError>>().await
                }
            }
        })
    }
}

// ---------------------------------------------------------------------------
// OpenSpec falso y entorno de prueba
// ---------------------------------------------------------------------------

const FAKE_OPENSPEC: &str = r#"#!/bin/sh
dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
case "$1" in
  --version)
    if [ -f "$dir/version.txt" ]; then cat "$dir/version.txt"; else printf '2.4.2\n'; fi
    exit 0
    ;;
  init)
    if [ -f "$dir/init.fail" ]; then
      printf 'init falló\n' >&2
      exit 1
    fi
    mkdir -p openspec/changes/archive openspec/specs
    printf 'schema: spec-driven\n' > openspec/config.yaml
    exit 0
    ;;
  validate)
    id="$2"
    if [ -f "$dir/validate.fail.once" ]; then
      rm -f "$dir/validate.fail.once"
      msg=$(cat "$dir/validate.message" 2>/dev/null || true)
      [ -n "$msg" ] || msg="fallo de validación"
      printf '{"items":[{"id":"%s","valid":false,"issues":[{"level":"ERROR","path":"spec.md","message":"%s"}]}]}' "$id" "$msg"
      exit 1
    fi
    if [ -f "$dir/validate.fail" ]; then
      msg=$(cat "$dir/validate.fail" 2>/dev/null || true)
      [ -n "$msg" ] || msg="fallo de validación"
      printf '{"items":[{"id":"%s","valid":false,"issues":[{"level":"ERROR","path":"spec.md","message":"%s"}]}]}' "$id" "$msg"
      exit 1
    fi
    if [ ! -d "openspec/changes/$id" ]; then
      printf '{"items":[{"id":"%s","valid":false,"issues":[{"level":"ERROR","path":"","message":"no existe el cambio"}]}]}' "$id"
      exit 1
    fi
    printf '{"items":[{"id":"%s","valid":true,"issues":[]}]}' "$id"
    exit 0
    ;;
  archive)
    printf '%s\n' "$*" >> "$dir/archive.log"
    if [ -f "$dir/archive.fail" ]; then
      cat "$dir/archive.fail" >&2
      exit 1
    fi
    if [ -f "$dir/archive.noop" ]; then
      exit 0
    fi
    mkdir -p "openspec/changes/archive" || exit 1
    mv "openspec/changes/$2" "openspec/changes/archive/2026-01-01-$2" || exit 1
    exit 0
    ;;
esac
exit 0
"#;

pub struct TestEnv {
    pub _tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub home: PathBuf,
    pub bin: PathBuf,
    pub repo: PathBuf,
    pub store: Store,
    pub dirs: SearchDirs,
    pub runner: Arc<FakeRunner>,
    pub secrets: Arc<MemorySecretStore>,
    pub jira_secrets: Arc<MemorySecretStore>,
    pub manager: RunManager,
}

impl TestEnv {
    pub fn new() -> Self {
        Self::with_extra(&[])
    }

    pub fn with_extra(extra: &[(&str, &str)]) -> Self {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("datos");
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let script = bin.join("openspec");
        fs::write(&script, FAKE_OPENSPEC).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

        let repo = tmp.path().join("repo");
        init_repo(&repo, "main");
        write_file(&repo, "openspec/config.yaml", "schema: spec-driven\n");
        write_file(&repo, "src/app.js", "export const total = 10;\n");
        write_file(&repo, "tests/app.test.js", "// prueba\n");
        for (path, content) in extra {
            write_file(&repo, path, content);
        }
        commit_all(&repo, "inicial");

        let dirs = SearchDirs::new(vec![
            bin.clone(),
            PathBuf::from("/bin"),
            PathBuf::from("/usr/bin"),
        ]);
        let runner = Arc::new(FakeRunner::default());
        let secrets = Arc::new(MemorySecretStore::default());
        let jira_secrets = Arc::new(MemorySecretStore::default());
        let manager = RunManager::with_home(
            &root,
            runner.clone(),
            dirs.clone(),
            &home,
            SecretStores {
                azure_devops: secrets.clone(),
                jira: jira_secrets.clone(),
            },
        )
        .unwrap();
        let store = Store::new(&root);
        Self {
            _tmp: tmp,
            root,
            home,
            bin,
            repo,
            store,
            dirs,
            runner,
            secrets,
            jira_secrets,
            manager,
        }
    }

    pub fn stores(&self) -> SecretStores {
        SecretStores {
            azure_devops: self.secrets.clone(),
            jira: self.jira_secrets.clone(),
        }
    }

    pub fn tmp_path(&self) -> &Path {
        self._tmp.path()
    }

    pub fn project_config(&self) -> ProjectConfig {
        ProjectConfig {
            repo: self.repo.clone(),
            base_branch: "main".to_owned(),
            setup: Vec::new(),
            checks: Vec::new(),
            check_timeout_secs: 30,
            documents: Vec::new(),
            document_exclusions: Vec::new(),
            token_limit: None,
        }
    }

    pub fn new_repo(&self, name: &str) -> PathBuf {
        let repo = self.tmp_path().join(name);
        init_repo(&repo, "main");
        write_file(&repo, "openspec/config.yaml", "schema: spec-driven\n");
        write_file(&repo, "src/app.js", "export const total = 10;\n");
        commit_all(&repo, "inicial");
        repo
    }

    pub fn set_control(&self, name: &str, content: &str) {
        fs::write(self.bin.join(name), content).unwrap();
    }

    pub fn push_happy_reviews(&self) {
        self.runner
            .reply_json("comprehension", review_json("Se entiende.", vec![]));
        self.runner
            .reply_json("design", review_json("Se puede implementar.", vec![]));
    }
}

impl Default for TestEnv {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// JSON de borradores y revisiones
// ---------------------------------------------------------------------------

pub fn draft_json_with_proposal(id: &str, title: &str, proposal: &str, tasks: Vec<Value>) -> Value {
    json!({
        "changeId": id,
        "title": title,
        "proposal": proposal,
        "design": null,
        "skipSpecs": false,
        "specs": [{
            "capability": "mejora",
            "content": "## ADDED Requirements\n\n### Requirement: Mejora\n\nEl sistema SHALL aplicar una mejora.\n\n#### Scenario: Uso\n\n- **WHEN** se usa\n- **THEN** funciona\n"
        }],
        "tasks": tasks,
        "openQuestions": []
    })
}

pub fn draft_json(id: &str, title: &str, tasks: Vec<Value>) -> Value {
    draft_json_with_proposal(id, title, "## Why\n\nHace falta una mejora.\n", tasks)
}

pub fn task_json(title: &str, instructions: &str, files: &[&str]) -> Value {
    json!({
        "title": title,
        "instructions": instructions,
        "files": files,
    })
}

pub fn review_json(summary: &str, findings: Vec<Value>) -> Value {
    json!({
        "summary": summary,
        "findings": findings,
    })
}

pub fn changed_file(path: &str) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        status: ChangeStatus::Modified,
        old_path: None,
        only_additions: false,
        binary: false,
    }
}

pub fn spawn_sleeper() -> std::process::Child {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;

    let mut command = Command::new("/bin/sleep");
    command.arg("30");
    command.stdout(Stdio::null());
    command.stderr(Stdio::null());
    command.stdin(Stdio::null());
    command.process_group(0);
    command.spawn().unwrap()
}

pub fn register_proc(child: &std::process::Child, procs: &Path) -> PathBuf {
    let pid = child.id().to_string();
    let output = Command::new("ps")
        .env("LC_ALL", "C")
        .args(["-o", "lstart=", "-p", &pid])
        .output()
        .unwrap();
    let started = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    assert!(!started.is_empty());
    fs::create_dir_all(procs).unwrap();
    let path = procs.join(format!("{pid}.json"));
    fs::write(
        &path,
        serde_json::to_vec(&json!({"pgid": child.id() as i32, "startedAt": started})).unwrap(),
    )
    .unwrap();
    path
}

pub fn process_alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .arg("-0")
        .arg(pid.to_string())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}
