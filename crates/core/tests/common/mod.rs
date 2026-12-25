#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use harness_agents::{
    Access, AgentCallError, AgentError, AgentReply, AgentRequest, AgentRunner, ModelChoice,
    SearchDirs, Usage,
};
use harness_core::{Depth, Engine, NewRun, ProjectConfig, Run, RunKind, Store};
use serde_json::{json, Value};
use tempfile::tempdir;
use tokio::sync::{Barrier, Notify};
use tokio_util::sync::CancellationToken;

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

#[derive(Debug, PartialEq, Eq)]
pub struct RepoSnapshot {
    pub head: String,
    pub branch: String,
    pub refs: String,
    pub config: Vec<u8>,
    pub index: Vec<u8>,
    pub status: Vec<u8>,
    pub files: BTreeMap<String, Vec<u8>>,
}

pub fn collect_files(dir: &Path, rel: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let rel_path = if rel.as_os_str().is_empty() {
            PathBuf::from(&name)
        } else {
            rel.join(&name)
        };
        if rel.as_os_str().is_empty() && name == ".git" {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path()).unwrap();
        if meta.file_type().is_symlink() {
            let target = fs::read_link(entry.path()).unwrap();
            let mut value = Vec::from(b"LINK:".as_slice());
            value.extend_from_slice(target.as_os_str().as_encoded_bytes());
            out.insert(rel_path.to_string_lossy().into_owned(), value);
        } else if meta.file_type().is_dir() {
            collect_files(&entry.path(), &rel_path, out);
        } else {
            out.insert(
                rel_path.to_string_lossy().into_owned(),
                fs::read(entry.path()).unwrap(),
            );
        }
    }
}

pub fn snapshot_repo(repo: &Path) -> RepoSnapshot {
    let head = git_ok(repo, &["rev-parse", "HEAD"]).trim().to_string();
    let branch = git_ok(repo, &["symbolic-ref", "--short", "HEAD"])
        .trim()
        .to_string();
    let refs = git_ok(repo, &["for-each-ref", "--format=%(refname) %(objectname)"]);
    let status = run_git(
        repo,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--untracked-files=all",
        ],
    )
    .stdout;
    let config = fs::read(repo.join(".git/config")).unwrap();
    let index = fs::read(repo.join(".git/index")).unwrap();
    let mut files = BTreeMap::new();
    collect_files(repo, Path::new(""), &mut files);
    RepoSnapshot {
        head,
        branch,
        refs,
        config,
        index,
        status,
        files,
    }
}

// ---------------------------------------------------------------------------
// Runner falso
// ---------------------------------------------------------------------------

pub type Action = Arc<dyn Fn(&AgentRequest) + Send + Sync>;

pub enum FakeStep {
    Reply(Result<AgentReply, AgentError>),
    Error {
        error: AgentError,
        usage: Usage,
        duration_ms: Option<u64>,
    },
    Act {
        action: Action,
        reply: Result<AgentReply, AgentError>,
    },
    WaitCancel {
        started: Arc<Notify>,
    },
    Park {
        started: Arc<Notify>,
    },
    Delay {
        duration: Duration,
        reply: Result<AgentReply, AgentError>,
    },
    Barrier {
        barrier: Arc<Barrier>,
        reply: Result<AgentReply, AgentError>,
    },
}

#[derive(Debug, Clone)]
pub struct RecordedRequest {
    pub function: String,
    pub choice: ModelChoice,
    pub access: Access,
    pub cwd: PathBuf,
    pub prompt: String,
    pub schema: Option<Value>,
    pub timeout: Duration,
    pub has_proc_dir: bool,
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
    if let Some(index) = folder.find("-diff-agente-") {
        format!("agent-diff-{}", &folder[index + "-diff-agente-".len()..])
    } else if let Some(index) = folder.find("-agente-") {
        format!("agent-spec-{}", &folder[index + "-agente-".len()..])
    } else if folder.ends_with("-comprehension") {
        "comprehension".to_owned()
    } else if folder.ends_with("-design") {
        "design".to_owned()
    } else if folder.ends_with("-simplicity") {
        "simplicity".to_owned()
    } else if folder.ends_with("-readiness") {
        "readiness".to_owned()
    } else if folder.ends_with("-reproduccion") {
        "reproduction".to_owned()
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
    } else if req
        .schema
        .as_ref()
        .and_then(|schema| schema.pointer("/properties/goal"))
        .is_some()
    {
        "scope".to_owned()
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

    pub fn reply_error_with_usage(&self, function: &str, error: AgentError, usage: Usage) {
        self.push(
            function,
            FakeStep::Error {
                error,
                usage,
                duration_ms: Some(25),
            },
        );
    }

    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().unwrap().clone()
    }

    pub fn requests_for(&self, function: &str) -> Vec<RecordedRequest> {
        self.requests()
            .into_iter()
            .filter(|request| request.function == function)
            .collect()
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

fn bare_call_error(error: AgentError) -> AgentCallError {
    AgentCallError {
        error,
        usage: Usage::unknown(),
        duration_ms: None,
    }
}

impl AgentRunner for FakeRunner {
    fn run<'a>(
        &'a self,
        req: AgentRequest,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<AgentReply, AgentError>> {
        Box::pin(async move {
            self.run_with_usage(req, cancel)
                .await
                .map_err(|err| err.error)
        })
    }

    fn run_with_usage<'a>(
        &'a self,
        req: AgentRequest,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<AgentReply, AgentCallError>> {
        Box::pin(async move {
            let mut function = function_name(&req);
            let step = {
                let mut queues = self.queues.lock().unwrap();
                if function.starts_with("agent-")
                    && !queues.get(&function).is_some_and(|queue| !queue.is_empty())
                    && queues
                        .get("reviewer")
                        .is_some_and(|queue| !queue.is_empty())
                {
                    function = "reviewer".to_owned();
                }
                let queue = queues
                    .get_mut(&function)
                    .unwrap_or_else(|| panic!("no hay respuestas falsas para {function}"));
                queue
                    .pop_front()
                    .unwrap_or_else(|| panic!("cola falsa vacía para {function}"))
            };
            self.requests.lock().unwrap().push(RecordedRequest {
                function,
                choice: req.choice.clone(),
                access: req.access,
                cwd: req.cwd.clone(),
                prompt: req.prompt.clone(),
                schema: req.schema.clone(),
                timeout: req.timeout,
                has_proc_dir: req.proc_dir.is_some(),
            });
            match step {
                FakeStep::Reply(result) => result.map_err(bare_call_error),
                FakeStep::Error {
                    error,
                    usage,
                    duration_ms,
                } => Err(AgentCallError {
                    error,
                    usage,
                    duration_ms,
                }),
                FakeStep::Act { action, reply } => {
                    action(&req);
                    reply.map_err(bare_call_error)
                }
                FakeStep::WaitCancel { started } => {
                    started.notify_one();
                    tokio::select! {
                        _ = cancel.cancelled() => Err(bare_call_error(AgentError::Cancelled)),
                        _ = std::future::pending::<()>() => unreachable!(),
                    }
                }
                FakeStep::Park { started } => {
                    started.notify_one();
                    std::future::pending::<Result<AgentReply, AgentCallError>>().await
                }
                FakeStep::Delay { duration, reply } => {
                    tokio::time::sleep(duration).await;
                    reply.map_err(bare_call_error)
                }
                FakeStep::Barrier { barrier, reply } => {
                    tokio::time::timeout(Duration::from_secs(5), barrier.wait())
                        .await
                        .map_err(|_| {
                            bare_call_error(AgentError::Failed("barrera agotada".to_owned()))
                        })?;
                    reply.map_err(bare_call_error)
                }
            }
        })
    }
}

// ---------------------------------------------------------------------------
// Openspec falso y fixture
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
    if [ -f "$dir/archive.cut" ]; then
      rm -f "$dir/archive.cut"
      mv ../../events.jsonl ../../events.guardado || exit 1
      mkdir ../../events.jsonl || exit 1
    fi
    exit 0
    ;;
esac
exit 0
"#;

pub struct Fixture {
    pub _tmp: tempfile::TempDir,
    pub bin: PathBuf,
    pub repo: PathBuf,
    pub store: Store,
    pub runner: Arc<FakeRunner>,
    pub engine: Arc<Engine>,
}

impl Fixture {
    pub fn new(extra_files: &[(&str, &str)]) -> Self {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("datos");
        let bin = tmp.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let script = bin.join("openspec");
        fs::write(&script, FAKE_OPENSPEC).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

        let repo = tmp.path().join("repo");
        init_repo(&repo, "main");
        write_file(&repo, "src/app.js", "export const total = 10;\n");
        write_file(&repo, "tests/app.test.js", "// prueba\n");
        for (path, content) in extra_files {
            write_file(&repo, path, content);
        }
        commit_all(&repo, "inicial");

        let store = Store::new(&root);
        let dirs = SearchDirs::new(vec![
            bin.clone(),
            PathBuf::from("/bin"),
            PathBuf::from("/usr/bin"),
        ]);
        let runner = Arc::new(FakeRunner::default());
        let engine = Arc::new(Engine::new(store.clone(), runner.clone(), dirs.clone()));
        Self {
            _tmp: tmp,
            bin,
            repo,
            store,
            runner,
            engine,
        }
    }

    pub fn with_config() -> Self {
        Self::new(&[("openspec/config.yaml", "schema: spec-driven\n")])
    }

    pub fn tmp_path(&self) -> &Path {
        self._tmp.path()
    }

    pub fn project(&self) -> ProjectConfig {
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

    pub fn start(&self, request: &str, project: ProjectConfig) -> Run {
        self.start_with_kind(request, project, RunKind::Change)
    }

    pub fn start_bug(&self, request: &str, project: ProjectConfig) -> Run {
        self.start_with_kind(request, project, RunKind::Bug)
    }

    pub fn start_with_kind(&self, request: &str, project: ProjectConfig, kind: RunKind) -> Run {
        self.engine
            .start(NewRun {
                request: request.to_owned(),
                project,
                models: harness_core::Models::default(),
                kind,
                depth: Depth::Quick,
                skills: Vec::new(),
                agents: Vec::new(),
                corrects: None,
            })
            .unwrap()
    }

    pub fn set_control(&self, name: &str, content: &str) {
        fs::write(self.bin.join(name), content).unwrap();
    }

    pub fn archive_calls(&self) -> usize {
        fs::read_to_string(self.bin.join("archive.log"))
            .map(|text| text.lines().count())
            .unwrap_or(0)
    }

    pub fn push_happy_reviews(&self) {
        self.runner
            .reply_json("comprehension", review_json("Se entiende.", vec![]));
        self.runner
            .reply_json("design", review_json("Se puede implementar.", vec![]));
    }

    pub fn push_happy_diff(&self) {
        self.runner
            .reply_json("diff", review_json("Se puede entregar.", vec![]));
    }
}

impl Default for Fixture {
    fn default() -> Self {
        Self::with_config()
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

pub fn skip_draft_json(id: &str, title: &str) -> Value {
    json!({
        "changeId": id,
        "title": title,
        "proposal": "## Why\n\nCorrige un comportamiento.\n",
        "design": null,
        "skipSpecs": true,
        "specs": [],
        "tasks": [task_json("Corregir", "Corrige el fallo.", &["src/app.js"])],
        "openQuestions": []
    })
}

pub fn review_json(summary: &str, findings: Vec<Value>) -> Value {
    json!({
        "summary": summary,
        "findings": findings,
    })
}

pub fn finding_json(blocking: bool, quote: &str) -> Value {
    json!({
        "blocking": blocking,
        "quote": quote,
        "problem": "Problema detectado",
        "suggestion": "Arreglo mínimo",
    })
}

pub async fn advance_ok(engine: &Engine, id: &str) -> Run {
    let cancel = CancellationToken::new();
    match engine.advance(id, &cancel, &|_| {}).await {
        Ok(run) => run,
        Err(err) => panic!("advance falló para {id}: {err} ({engine:?})"),
    }
}

pub fn list_files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, base: &Path, out: &mut Vec<String>) {
        let mut entries: Vec<_> = match fs::read_dir(base) {
            Ok(entries) => entries.collect::<Result<Vec<_>, _>>().unwrap(),
            Err(_) => return,
        };
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap();
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

pub async fn wait_for_path(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !path.exists() {
        if Instant::now() > deadline {
            panic!("no apareció {}", path.display());
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

pub fn events_text(store: &Store, id: &str) -> String {
    store
        .events(id)
        .unwrap()
        .into_iter()
        .map(|event| event.message)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn origin_head(repo: &Path) -> String {
    git_ok(repo, &["rev-parse", "HEAD"]).trim().to_owned()
}

pub fn commit_subjects(work: &Path, base: &str) -> Vec<String> {
    let range = format!("{base}..HEAD");
    git_ok(work, &["log", "--format=%s", &range])
        .lines()
        .map(str::to_owned)
        .collect()
}
