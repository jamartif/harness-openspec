use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use harness_agents::{
    Access, AgentError, AgentReply, AgentRequest, AgentRunner, ExecCli, ModelChoice, SearchDirs,
    Usage,
};
use harness_core::engine::Limits;
use harness_core::{
    Check, CoreError, Decision, DraftOutput, DraftSpec, DraftTask, Engine, NewRun, Phase,
    ProjectConfig, ReviewKind, Role, Run, Scope, Store,
};
use harness_workspace::Workspace;
use serde_json::{json, Value};
use tempfile::tempdir;
use tokio::sync::{Barrier, Notify};
use tokio_util::sync::CancellationToken;

// ---------------------------------------------------------------------------
// Git y repositorios temporales
// ---------------------------------------------------------------------------

fn git_bin() -> PathBuf {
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

fn test_path() -> std::ffi::OsString {
    let mut dirs = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    for fixed in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs.push(PathBuf::from(fixed));
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| std::ffi::OsString::from("/usr/bin:/bin"))
}

fn git_command(dir: &Path, args: &[&str]) -> Command {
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

fn run_git(dir: &Path, args: &[&str]) -> Output {
    git_command(dir, args).output().expect("ejecutar git")
}

fn git_ok(dir: &Path, args: &[&str]) -> String {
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

fn init_repo(path: &Path, branch: &str) {
    fs::create_dir_all(path).unwrap();
    git_ok(path, &["init", "-q", "-b", branch]);
    git_ok(path, &["config", "user.name", "Prueba"]);
    git_ok(path, &["config", "user.email", "prueba@example.com"]);
    git_ok(path, &["config", "commit.gpgsign", "false"]);
}

fn write_file(base: &Path, rel: &str, content: &str) {
    let path = base.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn commit_all(dir: &Path, message: &str) {
    git_ok(dir, &["add", "-A"]);
    git_ok(
        dir,
        &["-c", "commit.gpgsign=false", "commit", "-q", "-m", message],
    );
}

#[derive(Debug, PartialEq, Eq)]
struct RepoSnapshot {
    head: String,
    branch: String,
    refs: String,
    config: Vec<u8>,
    index: Vec<u8>,
    status: Vec<u8>,
    files: BTreeMap<String, Vec<u8>>,
}

fn collect_files(dir: &Path, rel: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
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

fn snapshot_repo(repo: &Path) -> RepoSnapshot {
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

type Action = Arc<dyn Fn(&AgentRequest) + Send + Sync>;

enum FakeStep {
    Reply(Result<AgentReply, AgentError>),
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
struct RecordedRequest {
    function: String,
    choice: ModelChoice,
    access: Access,
    cwd: PathBuf,
    prompt: String,
    schema: Option<Value>,
    timeout: Duration,
    has_proc_dir: bool,
}

#[derive(Default)]
struct FakeRunner {
    queues: Mutex<HashMap<String, VecDeque<FakeStep>>>,
    requests: Mutex<Vec<RecordedRequest>>,
}

fn function_name(req: &AgentRequest) -> String {
    let cwd = req.cwd.to_string_lossy();
    if cwd.contains("-comprehension") {
        "comprehension".to_owned()
    } else if cwd.contains("-design") {
        "design".to_owned()
    } else if req
        .schema
        .as_ref()
        .and_then(|schema| schema.pointer("/properties/changeId"))
        .is_some()
    {
        "drafter".to_owned()
    } else if req.schema.is_some() {
        "reviewer".to_owned()
    } else if req.access == Access::EditFiles {
        "implementer".to_owned()
    } else {
        "other".to_owned()
    }
}

impl FakeRunner {
    fn push(&self, function: &str, step: FakeStep) {
        self.queues
            .lock()
            .unwrap()
            .entry(function.to_owned())
            .or_default()
            .push_back(step);
    }

    fn reply_json(&self, function: &str, value: Value) {
        self.push(function, FakeStep::Reply(Ok(agent_reply_json(value))));
    }

    fn reply_error(&self, function: &str, error: AgentError) {
        self.push(function, FakeStep::Reply(Err(error)));
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().unwrap().clone()
    }

    fn requests_for(&self, function: &str) -> Vec<RecordedRequest> {
        self.requests()
            .into_iter()
            .filter(|request| request.function == function)
            .collect()
    }
}

fn agent_reply_json(value: Value) -> AgentReply {
    AgentReply {
        text: value.to_string(),
        json: Some(value),
        usage: Usage {
            cost_usd: Some(0.01),
            input_tokens: Some(100),
            output_tokens: Some(20),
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
                choice: req.choice.clone(),
                access: req.access,
                cwd: req.cwd.clone(),
                prompt: req.prompt.clone(),
                schema: req.schema.clone(),
                timeout: req.timeout,
                has_proc_dir: req.proc_dir.is_some(),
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
                FakeStep::Park { started } => {
                    started.notify_one();
                    std::future::pending::<Result<AgentReply, AgentError>>().await
                }
                FakeStep::Delay { duration, reply } => {
                    tokio::time::sleep(duration).await;
                    reply
                }
                FakeStep::Barrier { barrier, reply } => {
                    tokio::time::timeout(Duration::from_secs(5), barrier.wait())
                        .await
                        .map_err(|_| AgentError::Failed("barrera agotada".to_owned()))?;
                    reply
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
esac
exit 0
"#;

struct Fixture {
    _tmp: tempfile::TempDir,
    bin: PathBuf,
    repo: PathBuf,
    store: Store,
    runner: Arc<FakeRunner>,
    engine: Arc<Engine>,
}

impl Fixture {
    fn new(extra_files: &[(&str, &str)]) -> Self {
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

    fn with_config() -> Self {
        Self::new(&[("openspec/config.yaml", "schema: spec-driven\n")])
    }

    fn project(&self) -> ProjectConfig {
        ProjectConfig {
            repo: self.repo.clone(),
            base_branch: "main".to_owned(),
            setup: Vec::new(),
            checks: Vec::new(),
            check_timeout_secs: 30,
        }
    }

    fn start(&self, request: &str, project: ProjectConfig) -> Run {
        self.engine
            .start(NewRun {
                request: request.to_owned(),
                project,
                models: harness_core::Models::default(),
            })
            .unwrap()
    }

    fn set_control(&self, name: &str, content: &str) {
        fs::write(self.bin.join(name), content).unwrap();
    }

    fn push_happy_reviews(&self) {
        self.runner
            .reply_json("comprehension", review_json("Se entiende.", vec![]));
        self.runner
            .reply_json("design", review_json("Se puede implementar.", vec![]));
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

fn draft_json_with_proposal(id: &str, title: &str, proposal: &str, tasks: Vec<Value>) -> Value {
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

fn draft_json(id: &str, title: &str, tasks: Vec<Value>) -> Value {
    draft_json_with_proposal(id, title, "## Why\n\nHace falta una mejora.\n", tasks)
}

fn task_json(title: &str, instructions: &str, files: &[&str]) -> Value {
    json!({
        "title": title,
        "instructions": instructions,
        "files": files,
    })
}

fn skip_draft_json(id: &str, title: &str) -> Value {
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

fn review_json(summary: &str, findings: Vec<Value>) -> Value {
    json!({
        "summary": summary,
        "findings": findings,
    })
}

fn finding_json(blocking: bool, quote: &str) -> Value {
    json!({
        "blocking": blocking,
        "quote": quote,
        "problem": "Problema detectado",
        "suggestion": "Arreglo mínimo",
    })
}

async fn advance_ok(engine: &Engine, id: &str) -> Run {
    let cancel = CancellationToken::new();
    match engine.advance(id, &cancel, &|_| {}).await {
        Ok(run) => run,
        Err(err) => panic!("advance falló para {id}: {err} ({engine:?})"),
    }
}

fn list_files(root: &Path) -> Vec<String> {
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

async fn wait_for_path(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !path.exists() {
        if Instant::now() > deadline {
            panic!("no apareció {}", path.display());
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn events_text(store: &Store, id: &str) -> String {
    store
        .events(id)
        .unwrap()
        .into_iter()
        .map(|event| event.message)
        .collect::<Vec<_>>()
        .join("\n")
}

fn origin_head(repo: &Path) -> String {
    git_ok(repo, &["rev-parse", "HEAD"]).trim().to_owned()
}

fn commit_subjects(work: &Path, base: &str) -> Vec<String> {
    let range = format!("{base}..HEAD");
    git_ok(work, &["log", "--format=%s", &range])
        .lines()
        .map(str::to_owned)
        .collect()
}

// ---------------------------------------------------------------------------
// Pruebas
// ---------------------------------------------------------------------------

#[test]
fn engine_es_send_sync_y_advance_es_send() {
    fn assert_send_sync<T: Send + Sync>() {}
    fn assert_send<T: Send>(_: &T) {}
    assert_send_sync::<Engine>();

    let temp = tempdir().unwrap();
    let store = Store::new(temp.path());
    let runner = Arc::new(FakeRunner::default());
    let dirs = SearchDirs::new(vec![PathBuf::from("/bin")]);
    let engine = Engine::new(store, runner, dirs);
    let cancel = CancellationToken::new();
    let callback = |_: &Run| {};
    let id = "20261224-101112-a1b2";
    let future = engine.advance(id, &cancel, &callback);
    assert_send(&future);
    drop(future);
    assert_eq!(Limits::default().drafter, Duration::from_secs(30 * 60));
    assert_eq!(Limits::default().reviewer, Duration::from_secs(15 * 60));
    assert_eq!(Limits::default().implementer, Duration::from_secs(30 * 60));
}

#[tokio::test]
async fn recorrido_completo_origen_intacto_aislamiento_y_discard() {
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        (".env", "SECRETO=no-debe-verse\n"),
        (
            "src/app.js",
            "export const total = 10;\n// CODIGO-SECRETO-XYZ\n",
        ),
    ]);
    let before = snapshot_repo(&fixture.repo);
    let project = fixture.project();
    let run = fixture.start("Añade una mejora PETICION-SECRETA-XYZ", project);
    let id = run.id.clone();

    let draft = draft_json_with_proposal(
        "mejorar-carrito",
        "Mejorar carrito",
        "## Why\n\nPROPUESTA-SECRETA-XYZ y una mejora.\n",
        vec![task_json(
            "Aplicar mejora",
            "Haz la tarea.",
            &["src/app.js", ".env"],
        )],
    );
    let isolation = Arc::new(Mutex::new(Vec::<(bool, bool)>::new()));
    let isolation_clone = isolation.clone();
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(move |req| {
                let has_git = req.cwd.join(".git").exists();
                let has_env = req.cwd.join(".env").exists();
                isolation_clone.lock().unwrap().push((has_git, has_env));
            }),
            reply: Ok(agent_reply_json(draft)),
        },
    );
    fixture.push_happy_reviews();

    let cancel = CancellationToken::new();
    let done = fixture.engine.advance(&id, &cancel, &|_| {}).await.unwrap();
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(done.change.as_ref().unwrap().id, "mejorar-carrito");
    assert_eq!(done.base_commit.as_deref(), Some(before.head.as_str()));
    assert_ne!(done.head.as_deref(), Some(before.head.as_str()));
    assert!(done.help.is_none());
    assert_eq!(isolation.lock().unwrap().as_slice(), [(false, false)]);

    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(work.join(".git").exists());
    assert!(work.join(".env").exists());
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "export const total = 10;\n// CODIGO-SECRETO-XYZ\n"
    );
    assert!(!fixture
        .store
        .workspace_dir(&id)
        .unwrap()
        .join("shield.json")
        .exists());

    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    let comp_files = list_files(&reviews_root.join("1-comprehension"));
    assert!(
        comp_files.contains(&"proposal.md".to_owned()),
        "{comp_files:?}"
    );
    assert!(
        comp_files.contains(&"tasks.md".to_owned()),
        "{comp_files:?}"
    );
    assert!(comp_files.contains(&".openspec.yaml".to_owned()));
    assert!(comp_files.iter().any(|path| path == "specs/mejora/spec.md"));
    assert!(comp_files
        .iter()
        .all(|path| !path.starts_with("codigo/") && !path.contains("src/app.js")));
    assert!(comp_files.iter().all(|path| !path.contains(".env")));

    let design_files = list_files(&reviews_root.join("1-design"));
    assert!(design_files.contains(&"proposal.md".to_owned()));
    assert!(design_files.contains(&"codigo/src/app.js".to_owned()));
    assert!(design_files.iter().all(|path| !path.contains(".env")));
    assert_eq!(
        fs::read_to_string(reviews_root.join("1-design/codigo/src/app.js")).unwrap(),
        "export const total = 10;\n// CODIGO-SECRETO-XYZ\n"
    );

    let events = events_text(&fixture.store, &id);
    for expected in [
        "Fase Preparación: inicio",
        "Fase Preparación: fin",
        "Fase Redacción: inicio",
        "Fase Redacción: fin",
        "Fase Revisión de la propuesta: inicio",
        "Fase Revisión de la propuesta: fin",
        "Redactor: inicio",
        "Redactor: fin",
        "Revisor de comprensión: inicio",
        "Revisor de diseño: inicio",
        "claude",
        "claude-opus-5-6",
        "Archivo de entorno excluido de la revisión: .env",
    ] {
        assert!(
            events.contains(expected),
            "falta «{expected}» en:\n{events}"
        );
    }
    for forbidden in [
        "PETICION-SECRETA-XYZ",
        "PROPUESTA-SECRETA-XYZ",
        "CODIGO-SECRETO-XYZ",
        "no-debe-verse",
    ] {
        assert!(
            !events.contains(forbidden),
            "evento filtra {forbidden}:\n{events}"
        );
    }

    let requests = fixture.runner.requests();
    let drafter = requests
        .iter()
        .find(|request| request.function == "drafter")
        .unwrap();
    assert_eq!(drafter.access, Access::ReadOnly);
    assert_eq!(drafter.timeout, Duration::from_secs(30 * 60));
    assert!(drafter.has_proc_dir);
    assert!(drafter.schema.is_some());
    assert_eq!(
        drafter.cwd,
        fs::canonicalize(fixture.store.workspace_dir(&id).unwrap())
            .unwrap()
            .join("work")
    );
    let reviewer = requests
        .iter()
        .find(|request| request.function == "comprehension")
        .unwrap();
    assert_eq!(reviewer.access, Access::ReadOnly);
    assert_eq!(reviewer.timeout, Duration::from_secs(15 * 60));
    assert!(reviewer.has_proc_dir);
    assert!(reviewer.cwd.ends_with("1-comprehension"));

    assert_eq!(snapshot_repo(&fixture.repo), before);

    let discarded = fixture.engine.discard(&id).await.unwrap();
    assert_eq!(discarded.phase, Phase::Discarded);
    assert!(!fixture.store.workspace_dir(&id).unwrap().exists());
    assert!(!fixture.store.reviews_dir(&id).unwrap().exists());
    assert_eq!(snapshot_repo(&fixture.repo), before);
    assert!(matches!(
        fixture.engine.discard(&id).await,
        Err(CoreError::WrongPhase)
    ));
}

#[tokio::test]
async fn preparacion_avisa_suciedad_resetea_y_guarda_baseline() {
    let fixture = Fixture::with_config();
    write_file(&fixture.repo, "src/app.js", "cambio sin guardar\n");
    write_file(&fixture.repo, "untracked.txt", "no va en la copia\n");
    let before = snapshot_repo(&fixture.repo);

    let mut project = fixture.project();
    project.setup = vec![
        "echo preparado > generado-setup.txt".to_owned(),
        "test ! -e generado-check.txt && echo paso-uno".to_owned(),
    ];
    project.checks = vec![
        Check {
            name: "fallo".to_owned(),
            command: "printf 'fallo viejo'; exit 1".to_owned(),
        },
        Check {
            name: "bien".to_owned(),
            command: "test ! -e generado-setup.txt && echo 'ok' > generado-check.txt".to_owned(),
        },
    ];
    let run = fixture.start("Petición", project);
    let id = run.id.clone();

    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    let checked = Arc::new(Mutex::new(false));
    let checked_clone = checked.clone();
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(move |req| {
                assert_eq!(
                    fs::read_to_string(req.cwd.join("src/app.js")).unwrap(),
                    "export const total = 10;\n"
                );
                assert!(!req.cwd.join("generado-setup.txt").exists());
                assert!(!req.cwd.join("generado-check.txt").exists());
                *checked_clone.lock().unwrap() = true;
            }),
            reply: Ok(agent_reply_json(draft)),
        },
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert!(*checked.lock().unwrap());
    assert_eq!(done.baseline.len(), 2);
    assert!(done.baseline.iter().all(|result| !result.failed_before));
    let fallo = done
        .baseline
        .iter()
        .find(|result| result.name == "fallo")
        .unwrap();
    assert!(!fallo.passed);
    assert!(fallo.output_tail.contains("fallo viejo"));
    let bien = done
        .baseline
        .iter()
        .find(|result| result.name == "bien")
        .unwrap();
    assert!(bien.passed);

    let events = events_text(&fixture.store, &id);
    assert!(events.contains("cambios sin guardar"), "{events}");
    assert!(events.contains("generado-setup.txt"), "{events}");
    assert!(events.contains("generado-check.txt"), "{events}");
    assert!(
        events.contains("Comprobaciones que ya fallaban: fallo"),
        "{events}"
    );
    assert_eq!(snapshot_repo(&fixture.repo), before);
}

#[tokio::test]
async fn preparacion_falla_en_primer_comando_y_pide_ayuda() {
    let fixture = Fixture::with_config();
    let before = snapshot_repo(&fixture.repo);
    let mut project = fixture.project();
    project.setup = vec![
        "echo 'salida rota de preparación' >&2; exit 3".to_owned(),
        "touch segundo.txt".to_owned(),
    ];
    let run = fixture.start("Petición", project);
    let id = run.id.clone();

    let result = advance_ok(&fixture.engine, &id).await;
    assert_eq!(result.phase, Phase::NeedsHelp);
    let help = result.help.unwrap();
    assert_eq!(help.resume_phase, Phase::Preparing);
    assert!(help.reason.contains("preparación"), "{help:?}");
    assert!(
        help.detail.contains("salida rota de preparación"),
        "{help:?}"
    );
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(!work.join("segundo.txt").exists());
    assert_eq!(snapshot_repo(&fixture.repo), before);
    assert!(fixture.runner.requests().is_empty());
}

#[tokio::test]
async fn preparacion_rechaza_version_no_admitida_sin_crear_copia() {
    let fixture = Fixture::with_config();
    fixture.set_control("version.txt", "1.8.0\n");
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();

    let result = advance_ok(&fixture.engine, &id).await;
    assert_eq!(result.phase, Phase::NeedsHelp);
    let help = result.help.unwrap();
    assert_eq!(help.resume_phase, Phase::Preparing);
    assert!(help.reason.contains("OpenSpec"), "{help:?}");
    assert!(help.detail.contains("1.8.0"), "{help:?}");
    assert!(!fixture
        .store
        .workspace_dir(&id)
        .unwrap()
        .join("git")
        .exists());
    assert!(result.base_commit.is_none());
}

#[tokio::test]
async fn proyecto_sin_comprobaciones_avisa_y_continua() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert!(done.baseline.is_empty());
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("no se verificará nada") || events.contains("no define comprobaciones"),
        "{events}"
    );
}

#[tokio::test]
async fn preparacion_inicializa_openspec_y_base_commit_es_el_de_origen() {
    let fixture = Fixture::new(&[]);
    let before = snapshot_repo(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Inicializar",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(done.base_commit.as_deref(), Some(before.head.as_str()));
    let head = done.head.clone().unwrap();
    assert_ne!(head, before.head);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    let subjects = commit_subjects(&work, &before.head);
    assert_eq!(
        subjects,
        vec![
            "docs(openspec): Inicializar".to_owned(),
            "chore(openspec): inicializar OpenSpec".to_owned()
        ]
    );
    assert!(work.join("openspec/config.yaml").is_file());
    assert_eq!(snapshot_repo(&fixture.repo), before);
}

#[tokio::test]
async fn cancelar_en_preparacion_devuelve_cancelled_y_no_cambia_fase() {
    let fixture = Fixture::with_config();
    let before = snapshot_repo(&fixture.repo);
    let mut project = fixture.project();
    project.setup = vec!["touch cancel-start && sleep 10".to_owned()];
    let run = fixture.start("Petición", project);
    let id = run.id.clone();
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    let marker = fixture
        .store
        .workspace_dir(&id)
        .unwrap()
        .join("work/cancel-start");
    wait_for_path(&marker).await;
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::Preparing);
    assert_eq!(snapshot_repo(&fixture.repo), before);

    // El proceso de preparación se terminó y la copia no quedó con protección pendiente.
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    assert!(workspace.join("work/.git").exists());
    assert!(!workspace.join("shield.json").exists());
}

#[tokio::test]
async fn drafting_feliz_skip_specs_y_normalizacion() {
    let fixture = Fixture::with_config();
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let mut draft = skip_draft_json("mitad", "Corregir mitad");
    draft["tasks"][0]["files"] = json!(["../fuera.txt", "/abs/ruta", "./src//app.js"]);
    fixture.runner.reply_json("drafter", draft);
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    let change = done.change.unwrap();
    assert!(change.skip_specs);
    assert_eq!(change.id, "mitad");
    assert_eq!(change.tasks[0].files, vec!["src/app.js"]);
    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("ruta descartada «../fuera.txt»"),
        "{events}"
    );
    assert!(events.contains("ruta descartada «/abs/ruta»"), "{events}");
    let change_dir = fixture
        .store
        .workspace_dir(&id)
        .unwrap()
        .join("work/openspec/changes/mitad");
    assert_eq!(
        fs::read_to_string(change_dir.join(".openspec.yaml")).unwrap(),
        "schema: spec-driven\nskip_specs: true\n"
    );
    assert!(!change_dir.join("specs").exists());
    assert!(!change_dir.join("design.md").exists());
    assert_eq!(
        commit_subjects(&change_dir, &base),
        vec!["docs(openspec): Corregir mitad".to_owned()]
    );
}

#[tokio::test]
async fn drafting_reintenta_json_invalido_y_recorta_respuesta_anterior() {
    let fixture = Fixture::with_config();
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let huge = format!("INICIO-RESPUESTA{}FINAL-RESPUESTA", "x".repeat(25_000));
    fixture.runner.push(
        "drafter",
        FakeStep::Reply(Ok(AgentReply {
            text: huge,
            json: Some(json!({"no": "tiene esquema"})),
            usage: Usage {
                cost_usd: None,
                input_tokens: None,
                output_tokens: None,
            },
            duration_ms: 10,
        })),
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    let drafter_requests = fixture.runner.requests_for("drafter");
    assert_eq!(drafter_requests.len(), 2);
    let retry_prompt = &drafter_requests[1].prompt;
    assert!(
        retry_prompt.contains("TU RESPUESTA ANTERIOR NO ES VÁLIDA:"),
        "{retry_prompt}"
    );
    assert!(retry_prompt.contains("INICIO-RESPUESTA"), "{retry_prompt}");
    assert!(!retry_prompt.contains("FINAL-RESPUESTA"), "{retry_prompt}");
    assert!(retry_prompt.len() < 30_000);
    assert_eq!(
        done.calls
            .iter()
            .filter(|record| record.role == Role::Drafter)
            .count(),
        2
    );
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(commit_subjects(&work, &base).len(), 1);
}

#[tokio::test]
async fn drafting_reintenta_invalid_reply_y_dos_fallos_piden_ayuda() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture
        .runner
        .reply_error("drafter", AgentError::InvalidReply("sin JSON".to_owned()));
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    let requests = fixture.runner.requests_for("drafter");
    assert_eq!(requests.len(), 2);
    assert!(requests[1].prompt.contains("sin JSON"));
    let first = &done.calls[0];
    assert_eq!(first.role, Role::Drafter);
    assert!(!first.ok);
    assert_eq!(first.usage.cost_usd, None);
    assert_eq!(first.usage.input_tokens, None);
    assert_eq!(first.usage.output_tokens, None);

    let fixture2 = Fixture::with_config();
    let run2 = fixture2.start("Petición", fixture2.project());
    let id2 = run2.id.clone();
    fixture2
        .runner
        .reply_error("drafter", AgentError::InvalidReply("primera".to_owned()));
    fixture2
        .runner
        .reply_error("drafter", AgentError::InvalidReply("segunda".to_owned()));
    let result = advance_ok(&fixture2.engine, &id2).await;
    assert_eq!(result.phase, Phase::NeedsHelp);
    let help = result.help.unwrap();
    assert_eq!(help.resume_phase, Phase::Drafting);
    assert!(help.detail.contains("segunda"), "{help:?}");
    assert_eq!(result.calls.len(), 2);
    assert!(result.calls.iter().all(|record| !record.ok));
}

#[tokio::test]
async fn drafting_reintenta_por_check_draft() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "Cambio_Malo",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    let requests = fixture.runner.requests_for("drafter");
    assert_eq!(requests.len(), 2);
    assert!(
        requests[1].prompt.contains("changeId"),
        "{}",
        requests[1].prompt
    );
    assert!(requests[1].prompt.contains("Cambio_Malo"));
}

#[tokio::test]
async fn drafting_validate_falla_reinicia_copia_y_reintenta() {
    let fixture = Fixture::with_config();
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.set_control("validate.message", "falta escenario");
    fixture.set_control("validate.fail.once", "1");
    let draft = draft_json(
        "mejorar-carrito",
        "Mejorar carrito",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    fixture.runner.push(
        "drafter",
        FakeStep::Reply(Ok(agent_reply_json(draft.clone()))),
    );
    let second_checked = Arc::new(Mutex::new(false));
    let second_checked_clone = second_checked.clone();
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(move |req| {
                assert!(
                    !req.cwd.join("openspec/changes/mejorar-carrito").exists(),
                    "el borrador anterior debía estar reiniciado"
                );
                *second_checked_clone.lock().unwrap() = true;
            }),
            reply: Ok(agent_reply_json(draft)),
        },
    );
    fixture.push_happy_reviews();

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert!(*second_checked.lock().unwrap());
    assert_eq!(done.change.as_ref().unwrap().id, "mejorar-carrito");
    let requests = fixture.runner.requests_for("drafter");
    assert_eq!(requests.len(), 2);
    assert!(requests[1].prompt.contains("falta escenario"));
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(commit_subjects(&work, &base).len(), 1);

    let fixture2 = Fixture::with_config();
    let run2 = fixture2.start("Petición", fixture2.project());
    let id2 = run2.id.clone();
    fixture2.set_control("validate.fail", "siempre falla");
    fixture2.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture2.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    let result = advance_ok(&fixture2.engine, &id2).await;
    assert_eq!(result.phase, Phase::NeedsHelp);
    let help = result.help.unwrap();
    assert_eq!(help.resume_phase, Phase::Drafting);
    assert!(help.detail.contains("siempre falla"), "{help:?}");
    assert_eq!(result.calls.len(), 2);
}

#[tokio::test]
async fn drafting_resuelve_colision_de_id_existente() {
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        (
            "openspec/changes/mejorar-carrito/proposal.md",
            "## Why\n\nViejo.\n",
        ),
    ]);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "mejorar-carrito",
            "Mejorar carrito",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(done.change.as_ref().unwrap().id, "mejorar-carrito-2");
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(work
        .join("openspec/changes/mejorar-carrito/proposal.md")
        .is_file());
    assert!(work
        .join("openspec/changes/mejorar-carrito-2/proposal.md")
        .is_file());
}

#[tokio::test]
async fn drafting_descarta_cambios_del_agente_y_avisa() {
    let fixture = Fixture::with_config();
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(|req| {
                fs::write(req.cwd.join("extra.txt"), "no debería quedar\n").unwrap();
                fs::write(req.cwd.join("src/app.js"), "modificado por el agente\n").unwrap();
            }),
            reply: Ok(agent_reply_json(draft)),
        },
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    let events = events_text(&fixture.store, &id);
    assert!(events.contains("El redactor modificó la copia"), "{events}");
    assert!(events.contains("extra.txt"), "{events}");
    assert!(events.contains("src/app.js"), "{events}");
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(!work.join("extra.txt").exists());
    assert_eq!(
        fs::read_to_string(work.join("src/app.js")).unwrap(),
        "export const total = 10;\n"
    );
    assert_eq!(
        commit_subjects(&work, &base),
        vec!["docs(openspec): Cambio".to_owned()]
    );
}

#[tokio::test]
async fn drafting_cancelacion_conserva_llamadas_y_no_es_needs_help() {
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        (".env", "SECRETO=1\n"),
    ]);
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture
        .runner
        .reply_error("drafter", AgentError::InvalidReply("fallo".to_owned()));
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "drafter",
        FakeStep::WaitCancel {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    started.notified().await;
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::Drafting);
    assert!(saved.help.is_none());
    assert_eq!(saved.calls.len(), 2);
    assert!(!saved.calls[0].ok);
    assert!(!saved.calls[1].ok);
    assert_eq!(saved.calls[1].usage.cost_usd, None);
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    assert!(workspace.join("work/.git").exists());
    assert!(workspace.join("work/.env").exists());
    assert!(!workspace.join("shield.json").exists());

    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let resumed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(resumed.phase, Phase::AwaitingSpec);
    assert_eq!(resumed.change.as_ref().unwrap().id, "cambio");
    let work = workspace.join("work");
    assert_eq!(commit_subjects(&work, &base).len(), 1);
}

#[tokio::test]
async fn modelo_no_disponible_pide_ayuda_y_retry_usa_el_nuevo() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_error(
        "drafter",
        AgentError::ModelUnavailable("modelo caro no existe".to_owned()),
    );
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.clone().unwrap();
    assert_eq!(help.resume_phase, Phase::Drafting);
    assert!(help.reason.contains("modelo"), "{help:?}");
    assert!(help.detail.contains("modelo caro no existe"), "{help:?}");
    assert_eq!(failed.calls.len(), 1);
    assert!(!failed.calls[0].ok);
    assert_eq!(failed.calls[0].usage.cost_usd, None);
    assert_eq!(failed.calls[0].usage.input_tokens, None);
    assert_eq!(failed.calls[0].usage.output_tokens, None);
    assert_eq!(
        fixture.runner.requests_for("drafter")[0].choice.cli,
        ExecCli::Claude
    );
    assert_eq!(
        fixture.runner.requests_for("drafter")[0].choice.model,
        "claude-opus-5-6"
    );

    let new_models = harness_core::Models {
        drafter: ModelChoice {
            cli: ExecCli::OpenCode,
            model: "otro-modelo".to_owned(),
        },
        reviewer: harness_core::Models::default().reviewer,
        implementer: harness_core::Models::default().implementer,
    };
    let before_retry_requests = fixture.runner.requests().len();
    let retried = fixture
        .engine
        .retry(&id, Some(new_models.clone()))
        .await
        .unwrap();
    assert_eq!(retried.phase, Phase::Drafting);
    assert!(retried.help.is_none());
    assert_eq!(retried.models, new_models);
    assert_eq!(fixture.runner.requests().len(), before_retry_requests);
    assert_eq!(fixture.store.load(&id).unwrap(), retried);

    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    let drafter_requests = fixture.runner.requests_for("drafter");
    assert_eq!(drafter_requests.len(), 2);
    assert_eq!(drafter_requests[1].choice.cli, ExecCli::OpenCode);
    assert_eq!(drafter_requests[1].choice.model, "otro-modelo");
}

#[tokio::test]
async fn retry_solo_desde_needs_help_y_respeta_modelos_si_no_se_dan() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    assert!(matches!(
        fixture.engine.retry(&id, None).await,
        Err(CoreError::WrongPhase)
    ));
    fixture
        .runner
        .reply_error("drafter", AgentError::Failed("fallo".to_owned()));
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let models = failed.models.clone();
    let retried = fixture.engine.retry(&id, None).await.unwrap();
    assert_eq!(retried.phase, Phase::Drafting);
    assert!(retried.help.is_none());
    assert_eq!(retried.models, models);
}

#[tokio::test]
async fn revisores_en_paralelo_y_carpetas_por_funcion() {
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        (".env", "SECRETO=no-va\n"),
        ("src/app.js", "export const total = 10;\n// único\n"),
    ]);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let draft = draft_json(
        "cambio",
        "Cambio",
        vec![task_json(
            "Uno",
            "Haz la tarea.",
            &[".env", "../fuera-secreto.txt", "src/app.js", "missing.txt"],
        )],
    );
    fixture.runner.reply_json("drafter", draft);

    let barrier = Arc::new(Barrier::new(2));
    fixture.runner.push(
        "comprehension",
        FakeStep::Barrier {
            barrier: barrier.clone(),
            reply: Ok(agent_reply_json(review_json("Se entiende.", vec![]))),
        },
    );
    fixture.runner.push(
        "design",
        FakeStep::Barrier {
            barrier,
            reply: Ok(agent_reply_json(review_json(
                "Se puede implementar.",
                vec![],
            ))),
        },
    );

    let cancel = CancellationToken::new();
    let done = tokio::time::timeout(
        Duration::from_secs(10),
        fixture.engine.advance(&id, &cancel, &|_| {}),
    )
    .await
    .expect("los revisores no se ejecutaron en paralelo")
    .unwrap();
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(
        done.change.as_ref().unwrap().tasks[0].files,
        vec![".env", "src/app.js", "missing.txt"]
    );

    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    let comp_files = list_files(&reviews_root.join("1-comprehension"));
    assert!(comp_files.contains(&"proposal.md".to_owned()));
    assert!(comp_files.contains(&"specs/mejora/spec.md".to_owned()));
    assert!(comp_files.iter().all(|path| !path.starts_with("codigo/")));
    assert!(comp_files
        .iter()
        .all(|path| !path.contains(".env") && !path.contains("src/app.js")));

    let design_files = list_files(&reviews_root.join("1-design"));
    assert!(design_files.contains(&"codigo/src/app.js".to_owned()));
    assert_eq!(
        fs::read_to_string(reviews_root.join("1-design/codigo/src/app.js")).unwrap(),
        "export const total = 10;\n// único\n"
    );
    assert!(design_files.iter().all(|path| !path.contains(".env")));
    assert!(design_files
        .iter()
        .all(|path| !path.contains("fuera-secreto") && !path.contains("missing.txt")));

    let events = events_text(&fixture.store, &id);
    assert!(
        events.contains("Archivo de entorno excluido de la revisión: .env"),
        "{events}"
    );
    assert!(events.contains("missing.txt"), "{events}");
}

#[tokio::test]
async fn revisores_reintentan_invalid_reply_una_vez_por_revisor() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.runner.reply_error(
        "comprehension",
        AgentError::InvalidReply("respuesta rara".to_owned()),
    );
    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(fixture.runner.requests_for("comprehension").len(), 2);
    assert_eq!(fixture.runner.requests_for("design").len(), 1);
    assert_eq!(
        done.calls
            .iter()
            .filter(|record| record.role == Role::Reviewer)
            .count(),
        3
    );
    let first_failed = done
        .calls
        .iter()
        .filter(|record| record.role == Role::Reviewer)
        .any(|record| !record.ok && record.usage.cost_usd.is_none());
    assert!(first_failed);

    let fixture2 = Fixture::with_config();
    let run2 = fixture2.start("Petición", fixture2.project());
    let id2 = run2.id.clone();
    fixture2.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture2
        .runner
        .reply_error("comprehension", AgentError::InvalidReply("mala".to_owned()));
    fixture2
        .runner
        .reply_error("comprehension", AgentError::InvalidReply("mala".to_owned()));
    fixture2
        .runner
        .reply_error("design", AgentError::InvalidReply("mala".to_owned()));
    fixture2
        .runner
        .reply_error("design", AgentError::InvalidReply("mala".to_owned()));
    let failed = advance_ok(&fixture2.engine, &id2).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.unwrap();
    assert_eq!(help.resume_phase, Phase::ReviewingSpec);
    assert_eq!(fixture2.runner.requests_for("comprehension").len(), 2);
    assert_eq!(fixture2.runner.requests_for("design").len(), 2);
    assert_eq!(
        failed
            .calls
            .iter()
            .filter(|record| record.role == Role::Reviewer)
            .count(),
        4
    );
}

#[tokio::test]
async fn revisores_que_fallan_esperan_al_otro_y_conservan_registros() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture
        .runner
        .reply_error("comprehension", AgentError::Failed("comp boom".to_owned()));
    fixture.runner.push(
        "design",
        FakeStep::Delay {
            duration: Duration::from_millis(80),
            reply: Ok(agent_reply_json(review_json("Correcto.", vec![]))),
        },
    );
    let started = Instant::now();
    let failed = advance_ok(&fixture.engine, &id).await;
    assert!(started.elapsed() >= Duration::from_millis(70));
    assert_eq!(failed.phase, Phase::NeedsHelp);
    let help = failed.help.unwrap();
    assert_eq!(help.resume_phase, Phase::ReviewingSpec);
    assert!(help.detail.contains("comp boom"), "{help:?}");
    assert_eq!(
        failed
            .calls
            .iter()
            .filter(|record| record.role == Role::Reviewer)
            .count(),
        2
    );

    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
    let retried = fixture.engine.retry(&id, None).await.unwrap();
    assert_eq!(retried.phase, Phase::ReviewingSpec);
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(done.spec_reviews.len(), 2);
    assert!(done.spec_reviews.iter().all(|review| review.round == 1));
}

#[tokio::test]
async fn revision_bloqueante_redacta_una_vez_y_guarda_la_segunda_ronda() {
    let fixture = Fixture::with_config();
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json_with_proposal(
            "mejorar-carrito",
            "Primera",
            "## Why\n\nPrimera propuesta.\n",
            vec![task_json("Uno", "Haz la tarea.", &["src/app.js"])],
        ),
    );
    fixture.runner.reply_json(
        "comprehension",
        review_json(
            "No queda claro.",
            vec![finding_json(true, "El sistema SHALL aplicar una mejora.")],
        ),
    );
    fixture
        .runner
        .reply_json("design", review_json("Bien.", vec![]));

    let second_draft = draft_json_with_proposal(
        "otro-id-ignorado",
        "Segunda",
        "## Why\n\nSegunda propuesta.\n",
        vec![task_json("Uno", "Haz la tarea.", &["src/app.js"])],
    );
    let second_checked = Arc::new(Mutex::new(false));
    let second_checked_clone = second_checked.clone();
    let stale_path = fixture
        .store
        .reviews_dir(&id)
        .unwrap()
        .join("2-comprehension/viejo.txt");
    let stale_parent = stale_path.parent().unwrap().to_path_buf();
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(move |req| {
                assert!(req.prompt.contains("PROPUESTA ANTERIOR:"), "{}", req.prompt);
                assert!(req.prompt.contains("El sistema SHALL aplicar una mejora."));
                fs::create_dir_all(&stale_parent).unwrap();
                fs::write(stale_parent.join("viejo.txt"), "stale").unwrap();
                *second_checked_clone.lock().unwrap() = true;
            }),
            reply: Ok(agent_reply_json(second_draft)),
        },
    );
    fixture.runner.reply_json(
        "comprehension",
        review_json(
            "Sigue sin quedar claro.",
            vec![finding_json(true, "cita que no existe en ningún archivo")],
        ),
    );
    fixture.runner.reply_json(
        "design",
        review_json(
            "Falta una tarea.",
            vec![finding_json(true, "Haz la tarea.")],
        ),
    );

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert!(done.redrafted);
    assert!(*second_checked.lock().unwrap());
    assert_eq!(done.change.as_ref().unwrap().id, "mejorar-carrito");
    assert_eq!(done.change.as_ref().unwrap().title, "Segunda");
    assert_eq!(fixture.runner.requests_for("drafter").len(), 2);
    assert_eq!(done.spec_reviews.len(), 4);
    let round1_comp = done
        .spec_reviews
        .iter()
        .find(|review| review.round == 1 && review.kind == ReviewKind::Comprehension)
        .unwrap();
    assert!(round1_comp.findings[0].blocking);
    let round2_comp = done
        .spec_reviews
        .iter()
        .find(|review| review.round == 2 && review.kind == ReviewKind::Comprehension)
        .unwrap();
    assert!(!round2_comp.findings[0].blocking);
    let round2_design = done
        .spec_reviews
        .iter()
        .find(|review| review.round == 2 && review.kind == ReviewKind::Design)
        .unwrap();
    assert!(round2_design.findings[0].blocking);
    assert!(!stale_path.exists());

    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert!(work
        .join("openspec/changes/mejorar-carrito/proposal.md")
        .is_file());
    assert!(!work.join("openspec/changes/otro-id-ignorado").exists());
    let subjects = commit_subjects(&work, &base);
    assert_eq!(
        subjects,
        vec![
            "docs(openspec): Segunda".to_owned(),
            "docs(openspec): Primera".to_owned()
        ]
    );
}

#[tokio::test]
async fn revision_lee_de_git_y_no_del_disco() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let draft = draft_json_with_proposal(
        "cambio",
        "Cambio",
        "## Why\n\nContenido original en git.\n",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    fixture.runner.reply_json("drafter", draft);
    fixture
        .runner
        .reply_error("comprehension", AgentError::InvalidReply("mala".to_owned()));
    fixture
        .runner
        .reply_error("comprehension", AgentError::InvalidReply("mala".to_owned()));
    fixture
        .runner
        .reply_error("design", AgentError::InvalidReply("mala".to_owned()));
    fixture
        .runner
        .reply_error("design", AgentError::InvalidReply("mala".to_owned()));
    let failed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(failed.phase, Phase::NeedsHelp);
    assert_eq!(failed.help.unwrap().resume_phase, Phase::ReviewingSpec);

    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    write_file(
        &work,
        "openspec/changes/cambio/proposal.md",
        "MODIFICADO-EN-DISCO\n",
    );
    write_file(
        &work,
        "openspec/changes/cambio/colado.txt",
        "no está en git\n",
    );

    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
    let retried = fixture.engine.retry(&id, None).await.unwrap();
    assert_eq!(retried.phase, Phase::ReviewingSpec);
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);

    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    assert_eq!(
        fs::read_to_string(reviews_root.join("1-comprehension/proposal.md")).unwrap(),
        "## Why\n\nContenido original en git.\n"
    );
    assert!(!reviews_root.join("1-comprehension/colado.txt").exists());
    assert_eq!(
        fs::read_to_string(work.join("openspec/changes/cambio/proposal.md")).unwrap(),
        "## Why\n\nContenido original en git.\n"
    );
    assert!(!work.join("openspec/changes/cambio/colado.txt").exists());
}

#[tokio::test]
async fn aprobacion_huella_antigua_correcta_y_decide_no_ejecuta() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(waiting.phase, Phase::AwaitingSpec);

    let tree = fixture.engine.approval_tree(&id).await.unwrap();
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(tree, git_ok(&work, &["rev-parse", "HEAD^{tree}"]).trim());

    let requests_before = fixture.runner.requests().len();
    let stale = fixture
        .engine
        .decide(
            &id,
            Decision::Approve {
                tree: "0".repeat(40),
            },
        )
        .await;
    assert!(matches!(stale, Err(CoreError::StaleApproval)));
    assert_eq!(fixture.store.load(&id).unwrap().phase, Phase::AwaitingSpec);
    assert_eq!(fixture.runner.requests().len(), requests_before);

    let ws = Workspace::open(fixture.store.workspace_dir(&id).unwrap());
    fs::write(ws.work().join("extra.txt"), "reevaluar\n").unwrap();
    ws.commit("extra para cambiar huella").await.unwrap();
    let new_tree = fixture.engine.approval_tree(&id).await.unwrap();
    assert_ne!(new_tree, tree);
    assert!(matches!(
        fixture
            .engine
            .decide(&id, Decision::Approve { tree: tree.clone() })
            .await,
        Err(CoreError::StaleApproval)
    ));

    let approved = fixture
        .engine
        .decide(
            &id,
            Decision::Approve {
                tree: new_tree.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        approved.phase,
        Phase::Implementing {
            task: 0,
            attempt: 1
        }
    );
    assert!(approved.help.is_none());
    assert_eq!(fixture.runner.requests().len(), requests_before);
    assert_eq!(fixture.store.load(&id).unwrap(), approved);

    let advanced = advance_ok(&fixture.engine, &id).await;
    assert_eq!(advanced, approved);
    assert_eq!(fixture.runner.requests().len(), requests_before);
    assert!(matches!(
        fixture
            .engine
            .decide(&id, Decision::Approve { tree: new_tree })
            .await,
        Err(CoreError::WrongPhase)
    ));

    let mut awaiting_result = fixture.store.load(&id).unwrap();
    awaiting_result.phase = Phase::AwaitingResult;
    fixture.store.save(&awaiting_result).unwrap();
    assert!(matches!(
        fixture
            .engine
            .decide(
                &id,
                Decision::Approve {
                    tree: fixture.engine.approval_tree(&id).await.unwrap()
                }
            )
            .await,
        Err(CoreError::WrongPhase)
    ));
}

#[tokio::test]
async fn decide_pedir_cambios_redacta_con_comentario_y_limpia_spec_feedback() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let waiting = advance_ok(&fixture.engine, &id).await;
    assert_eq!(waiting.phase, Phase::AwaitingSpec);
    let tree = fixture.engine.approval_tree(&id).await.unwrap();

    let requests_before = fixture.runner.requests().len();
    let decided = fixture
        .engine
        .decide(
            &id,
            Decision::RequestChanges {
                tree,
                comment: "Cambia el umbral a 50".to_owned(),
                scope: Scope::Code,
            },
        )
        .await
        .unwrap();
    assert_eq!(decided.phase, Phase::Drafting);
    assert!(!decided.redrafted);
    let feedback = decided.spec_feedback.clone().unwrap();
    assert_eq!(feedback.comment, "Cambia el umbral a 50");
    assert!(!feedback.after_code);
    assert_eq!(fixture.runner.requests().len(), requests_before);
    assert_eq!(fixture.store.load(&id).unwrap(), decided);

    let draft = draft_json(
        "cambio",
        "Cambio revisado",
        vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
    );
    fixture.runner.push(
        "drafter",
        FakeStep::Act {
            action: Arc::new(|req| {
                assert!(req.prompt.contains("EL USUARIO PIDE ESTOS CAMBIOS"));
                assert!(req.prompt.contains("Cambia el umbral a 50"));
                assert!(!req
                    .prompt
                    .contains("El código de las tareas anteriores ya está hecho"));
            }),
            reply: Ok(agent_reply_json(draft)),
        },
    );
    let feedback_seen = Arc::new(Mutex::new(None));
    let feedback_seen_clone = feedback_seen.clone();
    let store = fixture.store.clone();
    let run_id = id.clone();
    fixture.runner.push(
        "comprehension",
        FakeStep::Act {
            action: Arc::new(move |_req| {
                let saved = store.load(&run_id).unwrap();
                assert_eq!(saved.phase, Phase::ReviewingSpec);
                *feedback_seen_clone.lock().unwrap() = Some(saved.spec_feedback);
            }),
            reply: Ok(agent_reply_json(review_json("Se entiende.", vec![]))),
        },
    );
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));

    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert!(done.spec_feedback.is_none());
    assert_eq!(*feedback_seen.lock().unwrap(), Some(None));
    assert_eq!(done.spec_reviews.len(), 4);
    assert_eq!(done.change.as_ref().unwrap().title, "Cambio revisado");
}

#[tokio::test]
async fn bloqueo_ocupado_para_advance_decide_retry_y_discard() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let original = fixture.store.load(&id).unwrap();
    let guard = fixture.store.lock(&id).unwrap();
    let cancel = CancellationToken::new();
    assert!(matches!(
        fixture.engine.advance(&id, &cancel, &|_| {}).await,
        Err(CoreError::Busy)
    ));
    assert!(matches!(
        fixture
            .engine
            .decide(
                &id,
                Decision::Approve {
                    tree: "x".to_owned()
                }
            )
            .await,
        Err(CoreError::Busy)
    ));
    assert!(matches!(
        fixture.engine.retry(&id, None).await,
        Err(CoreError::Busy)
    ));
    assert!(matches!(
        fixture.engine.discard(&id).await,
        Err(CoreError::Busy)
    ));
    assert_eq!(fixture.store.load(&id).unwrap(), original);
    assert!(fixture.store.workspace_dir(&id).unwrap().exists());
    drop(guard);

    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
}

#[tokio::test]
async fn cierre_a_mitad_del_redactor_y_reanudacion_sin_duplicados() {
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        (".env", "SECRETO=1\n"),
    ]);
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let started = Arc::new(Notify::new());
    fixture.runner.push(
        "drafter",
        FakeStep::Park {
            started: started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    started.notified().await;
    handle.abort();
    let _ = handle.await;

    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::Drafting);
    assert!(saved.change.is_none());
    assert_eq!(saved.head, saved.base_commit);
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    assert!(workspace.join("shield.json").exists());
    assert!(!workspace.join("work/.git").exists());
    assert!(!workspace.join("work/.env").exists());

    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(done.change.as_ref().unwrap().id, "cambio");
    let work = workspace.join("work");
    assert!(work.join(".git").exists());
    assert!(work.join(".env").exists());
    assert!(!workspace.join("shield.json").exists());
    assert_eq!(commit_subjects(&work, &base).len(), 1);
    let change_dirs: Vec<String> = fs::read_dir(work.join("openspec/changes"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(change_dirs, vec!["cambio".to_owned()]);
}

#[tokio::test]
async fn cierre_a_mitad_de_revision_y_reanudacion() {
    let fixture = Fixture::new(&[
        ("openspec/config.yaml", "schema: spec-driven\n"),
        (".env", "SECRETO=1\n"),
    ]);
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    let comp_started = Arc::new(Notify::new());
    let design_started = Arc::new(Notify::new());
    fixture.runner.push(
        "comprehension",
        FakeStep::Park {
            started: comp_started.clone(),
        },
    );
    fixture.runner.push(
        "design",
        FakeStep::Park {
            started: design_started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    comp_started.notified().await;
    design_started.notified().await;
    handle.abort();
    let _ = handle.await;

    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::ReviewingSpec);
    assert!(saved.spec_reviews.is_empty());
    assert!(saved.change.is_some());
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(commit_subjects(&work, &base).len(), 1);

    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(done.change.as_ref().unwrap().id, "cambio");
    assert_eq!(done.spec_reviews.len(), 2);
    assert_eq!(commit_subjects(&work, &base).len(), 1);
    let reviews_root = fixture.store.reviews_dir(&id).unwrap();
    assert!(list_files(&reviews_root.join("1-comprehension")).contains(&"proposal.md".to_owned()));
}

#[tokio::test]
async fn commit_hecho_sin_run_guardado_se_repite_sin_duplicados() {
    let fixture = Fixture::with_config();
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let completed = advance_ok(&fixture.engine, &id).await;
    assert_eq!(completed.phase, Phase::AwaitingSpec);
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(commit_subjects(&work, &base).len(), 1);

    let mut stale = completed.clone();
    stale.phase = Phase::Drafting;
    stale.head = stale.base_commit.clone();
    stale.change = None;
    stale.spec_reviews.clear();
    stale.redrafted = false;
    stale.spec_feedback = None;
    stale.calls.clear();
    stale.help = None;
    fixture.store.save(&stale).unwrap();

    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(done.change.as_ref().unwrap().id, "cambio");
    assert_eq!(commit_subjects(&work, &base).len(), 1);
    let change_dirs: Vec<String> = fs::read_dir(work.join("openspec/changes"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(change_dirs, vec!["cambio".to_owned()]);
    assert_eq!(
        done.calls
            .iter()
            .filter(|record| record.role == Role::Drafter)
            .count(),
        1
    );
}

#[tokio::test]
async fn revision_cancelada_conserva_fase_y_registros() {
    let fixture = Fixture::with_config();
    let base = origin_head(&fixture.repo);
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    let comp_started = Arc::new(Notify::new());
    let design_started = Arc::new(Notify::new());
    fixture.runner.push(
        "comprehension",
        FakeStep::WaitCancel {
            started: comp_started.clone(),
        },
    );
    fixture.runner.push(
        "design",
        FakeStep::WaitCancel {
            started: design_started.clone(),
        },
    );
    let cancel = CancellationToken::new();
    let engine = fixture.engine.clone();
    let handle = tokio::spawn({
        let id = id.clone();
        let cancel = cancel.clone();
        async move { engine.advance(&id, &cancel, &|_| {}).await }
    });
    comp_started.notified().await;
    design_started.notified().await;
    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    let saved = fixture.store.load(&id).unwrap();
    assert_eq!(saved.phase, Phase::ReviewingSpec);
    assert!(saved.spec_reviews.is_empty());
    assert_eq!(
        saved
            .calls
            .iter()
            .filter(|record| record.role == Role::Reviewer)
            .count(),
        2
    );
    assert!(saved
        .calls
        .iter()
        .filter(|record| record.role == Role::Reviewer)
        .all(|record| !record.ok));

    fixture
        .runner
        .reply_json("comprehension", review_json("Se entiende.", vec![]));
    fixture
        .runner
        .reply_json("design", review_json("Se puede implementar.", vec![]));
    let done = advance_ok(&fixture.engine, &id).await;
    assert_eq!(done.phase, Phase::AwaitingSpec);
    assert_eq!(done.spec_reviews.len(), 2);
    assert!(done.spec_reviews.iter().all(|review| review.round == 1));
    let work = fixture.store.workspace_dir(&id).unwrap().join("work");
    assert_eq!(commit_subjects(&work, &base).len(), 1);
}

#[tokio::test]
async fn discard_avisa_de_fallos_de_borrado_y_respeta_fases() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    let workspace = fixture.store.workspace_dir(&id).unwrap();
    fs::write(workspace.join("archivo.txt"), "x").unwrap();
    fs::set_permissions(&workspace, fs::Permissions::from_mode(0o500)).unwrap();
    let discarded = fixture.engine.discard(&id).await.unwrap();
    assert_eq!(discarded.phase, Phase::Discarded);
    assert_eq!(fixture.store.load(&id).unwrap().phase, Phase::Discarded);
    assert!(!fixture.store.reviews_dir(&id).unwrap().exists());
    let events = events_text(&fixture.store, &id);
    assert!(events.contains("No se pudo borrar workspace"), "{events}");
    fs::set_permissions(&workspace, fs::Permissions::from_mode(0o700)).unwrap();

    let mut delivered = fixture.store.load(&id).unwrap();
    delivered.phase = Phase::Delivered;
    fixture.store.save(&delivered).unwrap();
    assert!(matches!(
        fixture.engine.discard(&id).await,
        Err(CoreError::WrongPhase)
    ));
}

#[tokio::test]
async fn avanzar_y_descartar_terminan_procesos_registrados() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();

    let spawn_sleeper = || -> std::process::Child {
        let mut command = Command::new("sleep");
        command.arg("30");
        command.stdout(Stdio::null());
        command.stderr(Stdio::null());
        command.stdin(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        command.spawn().unwrap()
    };
    let record_proc = |child: &std::process::Child, procs: &Path| -> PathBuf {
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
    };

    let mut child1 = spawn_sleeper();
    let proc_path1 = record_proc(&child1, &fixture.store.procs_dir(&id).unwrap());
    let mut advancing = fixture.store.load(&id).unwrap();
    advancing.phase = Phase::Delivered;
    fixture.store.save(&advancing).unwrap();
    let wait = advance_ok(&fixture.engine, &id).await;
    assert_eq!(wait.phase, Phase::Delivered);
    child1.wait().unwrap();
    assert!(!proc_path1.exists());

    let run2 = fixture.start("Petición 2", fixture.project());
    let id2 = run2.id.clone();
    let mut child2 = spawn_sleeper();
    let proc_path2 = record_proc(&child2, &fixture.store.procs_dir(&id2).unwrap());
    let discarded = fixture.engine.discard(&id2).await.unwrap();
    assert_eq!(discarded.phase, Phase::Discarded);
    child2.wait().unwrap();
    assert!(!proc_path2.exists());
}

#[tokio::test]
async fn on_change_solo_recibe_estados_guardados() {
    let fixture = Fixture::with_config();
    let run = fixture.start("Petición", fixture.project());
    let id = run.id.clone();
    fixture.runner.reply_json(
        "drafter",
        draft_json(
            "cambio",
            "Cambio",
            vec![task_json("Uno", "Hazlo.", &["src/app.js"])],
        ),
    );
    fixture.push_happy_reviews();
    let cancel = CancellationToken::new();
    let store = fixture.store.clone();
    let seen = Arc::new(Mutex::new(Vec::<Phase>::new()));
    let seen_clone = seen.clone();
    let callback = move |run: &Run| {
        let saved = store.load(&run.id).unwrap();
        assert_eq!(&saved, run);
        seen_clone.lock().unwrap().push(run.phase.clone());
    };
    let done = fixture
        .engine
        .advance(&id, &cancel, &callback)
        .await
        .unwrap();
    assert_eq!(done.phase, Phase::AwaitingSpec);
    let phases = seen.lock().unwrap().clone();
    assert_eq!(
        phases,
        vec![Phase::Drafting, Phase::ReviewingSpec, Phase::AwaitingSpec]
    );
}

#[tokio::test]
#[ignore = "usa el openspec real instalado en el sistema"]
async fn recorrido_con_openspec_real_y_agente_falso() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(
        &repo,
        "src/app.js",
        "export function total(precio, descuento) { return precio - descuento; }\n",
    );
    commit_all(&repo, "inicial");
    let base = origin_head(&repo);

    let store = Store::new(tmp.path().join("datos"));
    let dirs = SearchDirs::from_system();
    assert!(
        harness_agents::locate("openspec", &dirs).is_some(),
        "no se encontró el openspec real"
    );
    let runner = Arc::new(FakeRunner::default());
    let engine = Engine::new(store.clone(), runner.clone(), dirs);
    let project = ProjectConfig {
        repo: repo.clone(),
        base_branch: "main".to_owned(),
        setup: Vec::new(),
        checks: Vec::new(),
        check_timeout_secs: 30,
    };
    let run = engine
        .start(NewRun {
            request: "Limita el descuento al importe del carrito".to_owned(),
            project,
            models: harness_core::Models::default(),
        })
        .unwrap();
    let id = run.id.clone();

    let draft = DraftOutput {
        change_id: "limitar-descuento".to_owned(),
        title: "Limitar el descuento".to_owned(),
        proposal: concat!(
            "## Why\n\n",
            "El descuento actual puede dejar el total en negativo.\n\n",
            "## What Changes\n\n",
            "- Limitar el descuento al importe del carrito.\n\n",
            "## Capabilities\n\n",
            "### New Capabilities\n\n",
            "- `descuento`: límite del descuento aplicado al total.\n\n",
            "### Modified Capabilities\n\n",
            "Ninguna.\n\n",
            "## Impact\n\n",
            "- `src/app.js`.\n"
        )
        .to_owned(),
        design: None,
        skip_specs: false,
        specs: vec![DraftSpec {
            capability: "descuento".to_owned(),
            content: concat!(
                "## ADDED Requirements\n\n",
                "### Requirement: Límite del descuento\n\n",
                "El sistema SHALL limitar el descuento al importe del carrito.\n\n",
                "#### Scenario: Descuento excesivo\n\n",
                "- **WHEN** el descuento supera el importe del carrito\n",
                "- **THEN** el total queda en cero\n"
            )
            .to_owned(),
        }],
        tasks: vec![DraftTask {
            title: "Limitar el descuento".to_owned(),
            instructions: "Modifica src/app.js para no devolver un total negativo.".to_owned(),
            files: vec!["src/app.js".to_owned()],
        }],
        open_questions: Vec::new(),
    };
    runner.reply_json("drafter", serde_json::to_value(draft).unwrap());
    runner.reply_json(
        "comprehension",
        review_json("Se entiende el cambio.", vec![]),
    );
    runner.reply_json("design", review_json("Se puede implementar.", vec![]));

    let cancel = CancellationToken::new();
    let done = engine.advance(&id, &cancel, &|_| {}).await.unwrap();
    assert_eq!(done.phase, Phase::AwaitingSpec, "help: {:?}", done.help);
    assert_eq!(done.change.as_ref().unwrap().id, "limitar-descuento");
    let work = store.workspace_dir(&id).unwrap().join("work");
    assert!(work
        .join("openspec/changes/limitar-descuento/specs/descuento/spec.md")
        .is_file());
    assert!(work.join("openspec/config.yaml").is_file());
    let subjects = commit_subjects(&work, &base);
    assert_eq!(subjects.len(), 2, "{subjects:?}");
    assert_eq!(subjects[0], "docs(openspec): Limitar el descuento");
    assert_eq!(subjects[1], "chore(openspec): inicializar OpenSpec");
}
