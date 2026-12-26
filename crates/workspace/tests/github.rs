use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use harness_workspace::{
    create_github_repo, create_pull, failed_check_logs, find_pull, github_repo, pull_comments,
    FailedCheck, GhCli, GhReason, GitHubRepo, NewPull, PullChecks, PullCommentKind, PullComments,
    PullRequest, PullReview, PullState,
};
use serde_json::json;
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn repo() -> GitHubRepo {
    GitHubRepo {
        owner: "O".to_owned(),
        name: "R".to_owned(),
    }
}

struct FakeGh {
    root: tempfile::TempDir,
    bin: PathBuf,
    logs: PathBuf,
}

impl FakeGh {
    fn new(behavior: &str) -> Self {
        let root = tempdir().unwrap();
        let bin = root.path().join("bin");
        let logs = root.path().join("logs");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&logs).unwrap();
        let script_path = bin.join("gh");
        let script = format!(
            r#"#!/bin/sh
dir={dir}
counter="$dir/counter"
lock="$dir/lock"
while ! /bin/mkdir "$lock" 2>/dev/null; do
  /bin/sleep 0.01
done
if [ -f "$counter" ]; then
  n=$(/bin/cat "$counter")
  n=$((n + 1))
else
  n=1
fi
printf '%s' "$n" > "$counter"
/bin/rmdir "$lock"
{{
  for arg in "$@"; do
    printf '%s\n' "$arg"
  done
}} > "$dir/args.$n"
/bin/cat > "$dir/stdin.$n"
/usr/bin/env > "$dir/env.$n"
pwd > "$dir/cwd.$n"
/bin/ls -A > "$dir/files.$n"
{behavior}
"#,
            dir = shell_quote(&logs.to_string_lossy()),
            behavior = behavior,
        );
        fs::write(&script_path, script).unwrap();
        fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755)).unwrap();
        Self { root, bin, logs }
    }

    fn replying(stdout: &str) -> Self {
        Self::new(&format!("/bin/cat <<'FIN_GH'\n{stdout}\nFIN_GH\nexit 0\n"))
    }

    fn failing(text: &str, code: i32) -> Self {
        Self::new(&format!(
            "printf '%s\\n' {} >&2\nexit {code}\n",
            shell_quote(text)
        ))
    }

    fn cli(&self) -> GhCli {
        let mut search_path = OsString::from(self.bin.as_os_str());
        search_path.push(":/usr/bin:/bin");
        GhCli {
            program: self.bin.join("gh"),
            search_path,
        }
    }

    fn procs(&self) -> PathBuf {
        let procs = self.root.path().join("procs");
        fs::create_dir_all(&procs).unwrap();
        procs
    }

    fn calls(&self) -> usize {
        fs::read_to_string(self.logs.join("counter"))
            .unwrap_or_default()
            .trim()
            .parse()
            .unwrap_or(0)
    }

    fn args(&self, call: usize) -> Vec<String> {
        fs::read_to_string(self.logs.join(format!("args.{call}")))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn stdin(&self, call: usize) -> String {
        fs::read_to_string(self.logs.join(format!("stdin.{call}"))).unwrap()
    }

    fn env_raw(&self, call: usize) -> String {
        fs::read_to_string(self.logs.join(format!("env.{call}"))).unwrap()
    }

    fn env(&self, call: usize) -> BTreeMap<String, String> {
        self.env_raw(call)
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    }

    fn cwd(&self, call: usize) -> PathBuf {
        PathBuf::from(
            fs::read_to_string(self.logs.join(format!("cwd.{call}")))
                .unwrap()
                .trim(),
        )
    }

    fn files(&self, call: usize) -> Vec<String> {
        fs::read_to_string(self.logs.join(format!("files.{call}")))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn assert_clean_workdir(&self, call: usize) {
        let cwd = self.cwd(call);
        assert!(
            !cwd.starts_with(std::env::current_dir().unwrap()),
            "la carpeta de trabajo no debe estar dentro del repositorio: {cwd:?}"
        );
        assert!(
            !cwd.starts_with(Path::new(env!("CARGO_MANIFEST_DIR"))),
            "la carpeta de trabajo no debe estar en el paquete: {cwd:?}"
        );
        assert!(
            !cwd.join(".git").exists(),
            "la carpeta de trabajo no debe ser el repositorio: {cwd:?}"
        );
        assert!(
            self.files(call).is_empty(),
            "la carpeta de trabajo debe estar vacía: {:?}",
            self.files(call)
        );
    }
}

fn assert_empty_dir(path: &Path) {
    let remaining: Vec<_> = fs::read_dir(path)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(
        remaining.is_empty(),
        "quedaron archivos en {path:?}: {remaining:?}"
    );
}

fn process_alive(pid: &str) -> bool {
    Command::new("/bin/kill")
        .arg("-0")
        .arg(pid)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

async fn assert_process_dead(pid: &str) {
    let mut alive = process_alive(pid);
    for _ in 0..50 {
        if !alive {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        alive = process_alive(pid);
    }
    assert!(!alive, "el proceso {pid} sigue vivo");
}

const LIST_ARGS: [&str; 11] = [
    "pr",
    "list",
    "--repo",
    "github.com/O/R",
    "--head=harness/1",
    "--state",
    "all",
    "--limit",
    "20",
    "--json",
    "number,url,state,isDraft,reviewDecision,statusCheckRollup,isCrossRepository",
];

#[test]
fn github_repo_analiza_direcciones_de_github() {
    for url in [
        "https://github.com/O/R.git",
        "https://usuario:clave@github.com/O/R",
        "ssh://git@github.com/O/R.git",
        "git@github.com:O/R.git",
        "https://GITHUB.COM/O/R/",
    ] {
        let parsed = github_repo(url).unwrap_or_else(|| panic!("no reconoció {url}"));
        assert_eq!(parsed.owner, "O", "{url}");
        assert_eq!(parsed.name, "R", "{url}");
        assert_eq!(parsed.slug(), "O/R", "{url}");
    }
    for url in [
        "https://gitlab.com/O/R",
        "https://dev.azure.com/O/P/_git/R",
        "http://github.com/O/R",
        "https://github.com.evil.io/O/R",
        "https://notgithub.com/O/R",
        "https://github.com/O",
        "https://github.com/O/R/extra",
        "file:///tmp/O/R",
        "",
    ] {
        assert!(github_repo(url).is_none(), "debería rechazar {url}");
    }
    assert_eq!(
        serde_json::to_value(GitHubRepo {
            owner: "O".to_owned(),
            name: "R".to_owned(),
        })
        .unwrap(),
        json!({"owner": "O", "name": "R"})
    );
}

#[tokio::test]
async fn find_pull_lee_estado_revision_y_comprobaciones_y_aisla_el_proceso() {
    let json = r#"[
      {
        "number": 12,
        "url": "https://github.com/o/r/pull/12",
        "state": "OPEN",
        "isDraft": false,
        "reviewDecision": "APPROVED",
        "isCrossRepository": false,
        "statusCheckRollup": [
          {"__typename": "CheckRun", "name": "pruebas", "status": "COMPLETED", "conclusion": "SUCCESS"},
          {"__typename": "CheckRun", "name": "omitida", "status": "COMPLETED", "conclusion": "SKIPPED"},
          {"__typename": "CheckRun", "name": "neutra", "status": "COMPLETED", "conclusion": "NEUTRAL"},
          {"__typename": "CheckRun", "name": "compila", "status": "IN_PROGRESS", "conclusion": null},
          {"__typename": "StatusContext", "context": "despliegue", "state": "PENDING"},
          {"__typename": "StatusContext", "context": "espera", "state": "EXPECTED"},
          {"__typename": "CheckRun", "name": "clippy", "status": "COMPLETED", "conclusion": "FAILURE"},
          {"__typename": "StatusContext", "context": "seguridad", "state": "ERROR"},
          {"__typename": "CheckRun", "name": "completa-sin-conclusion", "status": "COMPLETED", "conclusion": null}
        ]
      }
    ]"#;
    let fake = FakeGh::replying(json);
    let cli = fake.cli();
    let procs = fake.procs();
    let cancel = CancellationToken::new();
    let pull = find_pull(&cli, &repo(), "harness/1", &cancel, Some(&procs))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pull.number, 12);
    assert_eq!(pull.url, "https://github.com/o/r/pull/12");
    assert_eq!(pull.state, PullState::Open);
    assert!(!pull.draft);
    assert_eq!(pull.review, Some(PullReview::Approved));
    assert_eq!(
        pull.checks,
        PullChecks {
            passed: 3,
            pending: 3,
            failed: vec![
                "clippy".to_owned(),
                "seguridad".to_owned(),
                "completa-sin-conclusion".to_owned(),
            ],
        }
    );
    assert_eq!(fake.calls(), 1);
    assert_eq!(fake.args(1), LIST_ARGS);
    assert_eq!(fake.stdin(1), "");
    fake.assert_clean_workdir(1);
    let env = fake.env(1);
    assert_eq!(env.get("GH_PROMPT_DISABLED").map(String::as_str), Some("1"));
    assert_eq!(
        env.get("GH_NO_UPDATE_NOTIFIER").map(String::as_str),
        Some("1")
    );
    assert_eq!(env.get("NO_COLOR").map(String::as_str), Some("1"));
    assert_eq!(
        env.get("PATH").map(String::as_str),
        Some(cli.search_path.to_string_lossy().as_ref())
    );
    assert_empty_dir(&procs);

    let value = serde_json::to_value(&pull).unwrap();
    assert_eq!(
        value,
        json!({
            "number": 12,
            "url": "https://github.com/o/r/pull/12",
            "state": "open",
            "draft": false,
            "review": "approved",
            "checks": {
                "passed": 3,
                "pending": 3,
                "failed": ["clippy", "seguridad", "completa-sin-conclusion"]
            }
        })
    );
}

#[tokio::test]
async fn find_pull_descarta_forks_prefiere_abierta_y_mayor_numero_y_lee_revisiones() {
    let fork_and_closed_open = r#"[
      {"number": 99, "url": "https://github.com/O/R/pull/99", "state": "OPEN", "isDraft": false, "isCrossRepository": true, "reviewDecision": "APPROVED"},
      {"number": 8, "url": "https://github.com/O/R/pull/8", "state": "CLOSED", "isCrossRepository": false},
      {"number": 5, "url": "https://github.com/O/R/pull/5", "state": "OPEN", "isCrossRepository": false},
      {"number": 7, "url": "https://github.com/O/R/pull/7", "state": "OPEN", "isDraft": true, "isCrossRepository": false}
    ]"#;
    let fake = FakeGh::replying(fork_and_closed_open);
    let pull = find_pull(
        &fake.cli(),
        &repo(),
        "harness/1",
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(pull.number, 7);
    assert!(pull.draft);
    assert_eq!(pull.review, None);

    let only_fork = FakeGh::replying(
        r#"[{"number": 99, "url": "https://github.com/O/R/pull/99", "state": "OPEN", "isCrossRepository": true}]"#,
    );
    assert_eq!(
        find_pull(
            &only_fork.cli(),
            &repo(),
            "harness/1",
            &CancellationToken::new(),
            None
        )
        .await
        .unwrap(),
        None
    );

    let closed_and_merged = FakeGh::replying(
        r#"[
          {"number": 8, "url": "https://github.com/O/R/pull/8", "state": "CLOSED", "isCrossRepository": false},
          {"number": 3, "url": "https://github.com/O/R/pull/3", "state": "MERGED", "isCrossRepository": false}
        ]"#,
    );
    let pull = find_pull(
        &closed_and_merged.cli(),
        &repo(),
        "harness/1",
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(pull.number, 8);
    assert_eq!(pull.state, PullState::Closed);

    let merged = FakeGh::replying(
        r#"[{"number": 3, "url": "https://github.com/O/R/pull/3", "state": "MERGED", "isCrossRepository": false}]"#,
    );
    assert_eq!(
        find_pull(
            &merged.cli(),
            &repo(),
            "harness/1",
            &CancellationToken::new(),
            None
        )
        .await
        .unwrap()
        .unwrap()
        .state,
        PullState::Merged
    );

    for (decision, expected) in [
        ("\"APPROVED\"", Some(PullReview::Approved)),
        ("\"CHANGES_REQUESTED\"", Some(PullReview::ChangesRequested)),
        ("\"REVIEW_REQUIRED\"", Some(PullReview::Required)),
        ("\"\"", None),
        ("null", None),
    ] {
        let json = format!(
            r#"[{{"number": 1, "url": "https://github.com/O/R/pull/1", "state": "OPEN", "reviewDecision": {decision}}}]"#
        );
        let fake = FakeGh::replying(&json);
        let pull = find_pull(
            &fake.cli(),
            &repo(),
            "harness/1",
            &CancellationToken::new(),
            None,
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(pull.review, expected, "reviewDecision {decision}");
    }

    let missing = FakeGh::replying(
        r#"[{"number": 1, "url": "https://github.com/O/R/pull/1", "state": "OPEN"}]"#,
    );
    let pull = find_pull(
        &missing.cli(),
        &repo(),
        "harness/1",
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(pull.review, None);
    assert_eq!(pull.checks, PullChecks::default());
}

#[tokio::test]
async fn find_pull_rechaza_url_ajena_y_tolera_campos_desconocidos_o_ausentes() {
    let foreign = FakeGh::replying(
        r#"[{"number": 5, "url": "https://github.com/otro/R/pull/5", "state": "OPEN", "isCrossRepository": false}]"#,
    );
    assert_eq!(
        find_pull(
            &foreign.cli(),
            &repo(),
            "harness/1",
            &CancellationToken::new(),
            None
        )
        .await
        .unwrap(),
        None
    );

    let mismatch = FakeGh::replying(
        r#"[{"number": 5, "url": "https://github.com/O/R/pull/6", "state": "OPEN", "isCrossRepository": false}]"#,
    );
    assert_eq!(
        find_pull(
            &mismatch.cli(),
            &repo(),
            "harness/1",
            &CancellationToken::new(),
            None
        )
        .await
        .unwrap(),
        None
    );

    let unknown = FakeGh::replying(
        r#"[
          {
            "number": 4,
            "url": "https://github.com/O/R/pull/4",
            "state": "OPEN",
            "campoDesconocido": {"x": 1},
            "statusCheckRollup": [
              {"name": "sin-conclusion", "status": "COMPLETED"},
              {"__typename": "Desconocido", "campo": "x"},
              {"name": "otra", "conclusion": "SUCCESS"},
              {"context": "rara", "state": "RARO"}
            ]
          }
        ]"#,
    );
    let pull = find_pull(
        &unknown.cli(),
        &repo(),
        "harness/1",
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        pull.checks,
        PullChecks {
            passed: 1,
            pending: 0,
            failed: vec!["sin-conclusion".to_owned(), "rara".to_owned()],
        }
    );

    let malformed = FakeGh::replying("no es json");
    let error = find_pull(
        &malformed.cli(),
        &repo(),
        "harness/1",
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(error.reason, GhReason::Other);
}

#[tokio::test]
async fn create_pull_envia_argumentos_seguros_por_estandar_y_vuelve_a_consultar() {
    let created = r#"[{"number": 42, "url": "https://github.com/O/R/pull/42", "state": "OPEN", "isDraft": true, "isCrossRepository": false, "statusCheckRollup": [{"name": "tests", "status": "COMPLETED", "conclusion": "SUCCESS"}]}]"#;
    let behavior = format!(
        r#"if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
  if [ "$n" = "1" ]; then
    printf '%s\n' '[]'
  else
    /bin/cat <<'FIN_GH'
{created}
FIN_GH
  fi
  exit 0
fi
if [ "$1" = "pr" ] && [ "$2" = "create" ]; then
  printf '%s\n' 'https://github.com/O/R/pull/42'
  exit 0
fi
exit 9
"#
    );
    let fake = FakeGh::new(&behavior);
    let cli = fake.cli();
    let procs = fake.procs();
    let cancel = CancellationToken::new();
    let new = NewPull {
        head: "harness/1".to_owned(),
        base: "-base".to_owned(),
        title: "--no-lo-tomes".to_owned(),
        body: "-cuerpo\ncon saltos y `código`\n".to_owned(),
        draft: true,
    };
    let pull = create_pull(&cli, &repo(), new.clone(), &cancel, Some(&procs))
        .await
        .unwrap();
    assert_eq!(pull.number, 42);
    assert_eq!(pull.url, "https://github.com/O/R/pull/42");
    assert!(pull.draft);
    assert_eq!(pull.checks.passed, 1);
    assert_eq!(fake.calls(), 3);
    assert_eq!(fake.args(1), LIST_ARGS);
    assert_eq!(
        fake.args(2),
        [
            "pr",
            "create",
            "--repo",
            "github.com/O/R",
            "--head=harness/1",
            "--base=-base",
            "--title=--no-lo-tomes",
            "--body-file",
            "-",
            "--draft",
        ]
    );
    assert_eq!(fake.stdin(2), new.body);
    assert_eq!(fake.args(3), LIST_ARGS);
    assert_eq!(fake.stdin(2), new.body);
    for call in 1..=3 {
        fake.assert_clean_workdir(call);
    }
    assert_eq!(
        fake.env(2).get("GH_PROMPT_DISABLED").map(String::as_str),
        Some("1")
    );
    assert_empty_dir(&procs);

    let without_draft = r#"if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
  if [ "$n" = "1" ]; then printf '%s\n' '[]'; else printf '%s\n' '[{"number": 2, "url": "https://github.com/O/R/pull/2", "state": "OPEN", "isCrossRepository": false}]'; fi
  exit 0
fi
if [ "$1" = "pr" ] && [ "$2" = "create" ]; then
  printf '%s\n' 'https://github.com/O/R/pull/2'
  exit 0
fi
exit 9
"#;
    let fake = FakeGh::new(without_draft);
    create_pull(
        &fake.cli(),
        &repo(),
        NewPull {
            head: "harness/1".to_owned(),
            base: "main".to_owned(),
            title: "Un título normal".to_owned(),
            body: "Descripción".to_owned(),
            draft: false,
        },
        &cancel,
        None,
    )
    .await
    .unwrap();
    let create_args = fake.args(2);
    assert!(
        !create_args.iter().any(|arg| arg == "--draft"),
        "{create_args:?}"
    );
    assert!(create_args.contains(&"--base=main".to_owned()));
    assert!(create_args.contains(&"--title=Un título normal".to_owned()));
}

#[tokio::test]
async fn create_pull_abierta_existente_no_crea_y_cerrada_existente_crea_otra() {
    let open = r#"[{"number": 9, "url": "https://github.com/O/R/pull/9", "state": "OPEN", "isDraft": false, "isCrossRepository": false, "reviewDecision": "REVIEW_REQUIRED"}]"#;
    let fake = FakeGh::replying(open);
    let pull = create_pull(
        &fake.cli(),
        &repo(),
        NewPull {
            head: "harness/1".to_owned(),
            base: "main".to_owned(),
            title: "Título".to_owned(),
            body: "Cuerpo".to_owned(),
            draft: false,
        },
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(pull.number, 9);
    assert_eq!(pull.review, Some(PullReview::Required));
    assert_eq!(fake.calls(), 1);

    let behavior = r#"if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
  if [ "$n" = "1" ]; then
    printf '%s\n' '[{"number": 8, "url": "https://github.com/O/R/pull/8", "state": "CLOSED", "isCrossRepository": false}]'
  else
    printf '%s\n' '[{"number": 10, "url": "https://github.com/O/R/pull/10", "state": "OPEN", "isCrossRepository": false}]'
  fi
  exit 0
fi
if [ "$1" = "pr" ] && [ "$2" = "create" ]; then
  printf '%s\n' 'https://github.com/O/R/pull/10'
  exit 0
fi
exit 9
"#;
    let fake = FakeGh::new(behavior);
    let pull = create_pull(
        &fake.cli(),
        &repo(),
        NewPull {
            head: "harness/1".to_owned(),
            base: "main".to_owned(),
            title: "Título".to_owned(),
            body: "Cuerpo".to_owned(),
            draft: false,
        },
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(pull.number, 10);
    assert_eq!(fake.calls(), 3);
    assert_eq!(fake.args(2)[1], "create");
    assert_eq!(fake.stdin(2), "Cuerpo");
}

#[tokio::test]
async fn create_pull_si_gh_dice_que_ya_existe_vuelve_a_buscar_y_devuelve_la_abierta() {
    let behavior = r#"if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
  if [ "$n" = "1" ]; then
    printf '%s\n' '[]'
  else
    printf '%s\n' '[{"number": 15, "url": "https://github.com/O/R/pull/15", "state": "OPEN", "isCrossRepository": false}]'
  fi
  exit 0
fi
if [ "$1" = "pr" ] && [ "$2" = "create" ]; then
  printf '%s\n' 'a pull request for branch "harness/1" into branch "main" already exists:' >&2
  printf '%s\n' 'https://github.com/O/R/pull/15' >&2
  exit 1
fi
exit 9
"#;
    let fake = FakeGh::new(behavior);
    let pull = create_pull(
        &fake.cli(),
        &repo(),
        NewPull {
            head: "harness/1".to_owned(),
            base: "main".to_owned(),
            title: "Título".to_owned(),
            body: "Cuerpo".to_owned(),
            draft: false,
        },
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(pull.number, 15);
    assert_eq!(fake.calls(), 3);
    assert_eq!(fake.args(2)[1], "create");
}

#[tokio::test]
async fn create_pull_exito_usa_la_ultima_url_valida_aunque_falle_la_busqueda_posterior() {
    let behavior = r#"if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
  if [ "$n" = "1" ]; then
    printf '%s\n' '[]'
    exit 0
  fi
  printf '%s\n' 'HTTP 403: Resource not accessible by integration' >&2
  exit 1
fi
if [ "$1" = "pr" ] && [ "$2" = "create" ]; then
  /bin/cat <<'FIN_GH'
aviso previo
https://github.com/otro/R/pull/2
https://github.com/O/R/pull/abc
nota https://github.com/O/R/pull/3
https://github.com/O/R/pull/31
https://github.com/O/R/pull/32
FIN_GH
  exit 0
fi
exit 9
"#;
    let fake = FakeGh::new(behavior);
    let pull = create_pull(
        &fake.cli(),
        &repo(),
        NewPull {
            head: "harness/1".to_owned(),
            base: "main".to_owned(),
            title: "Título".to_owned(),
            body: "Cuerpo".to_owned(),
            draft: true,
        },
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        pull,
        PullRequest {
            number: 32,
            url: "https://github.com/O/R/pull/32".to_owned(),
            state: PullState::Open,
            draft: true,
            review: None,
            checks: PullChecks::default(),
        }
    );
    assert_eq!(fake.calls(), 3);

    let behavior = r#"if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
  if [ "$n" = "1" ]; then
    printf '%s\n' '[]'
    exit 0
  fi
  printf '%s\n' 'could not resolve host: api.github.com' >&2
  exit 1
fi
if [ "$1" = "pr" ] && [ "$2" = "create" ]; then
  printf '%s\n' 'https://github.com/otro/R/pull/9'
  exit 0
fi
exit 9
"#;
    let fake = FakeGh::new(behavior);
    let error = create_pull(
        &fake.cli(),
        &repo(),
        NewPull {
            head: "harness/1".to_owned(),
            base: "main".to_owned(),
            title: "Título".to_owned(),
            body: "Cuerpo".to_owned(),
            draft: false,
        },
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(error.reason, GhReason::Other);
    assert!(
        error.detail.contains("GitHub pudo haberla creado"),
        "{}",
        error.detail
    );
    assert!(!error.detail.contains("otro/R"), "{}", error.detail);
    assert!(!error.detail.contains("https://github.com/otro"));
}

#[tokio::test]
async fn create_pull_rechaza_rama_que_no_empieza_por_harness_sin_lanzar_gh() {
    let fake = FakeGh::new("exit 0\n");
    let cli = fake.cli();
    let cancel = CancellationToken::new();
    for head in ["main", "", "harness/"] {
        let error = find_pull(&cli, &repo(), head, &cancel, None)
            .await
            .unwrap_err();
        assert_eq!(error.reason, GhReason::Other, "{head:?}");
        let error = create_pull(
            &cli,
            &repo(),
            NewPull {
                head: head.to_owned(),
                base: "main".to_owned(),
                title: "Título".to_owned(),
                body: "Cuerpo".to_owned(),
                draft: false,
            },
            &cancel,
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(error.reason, GhReason::Other, "{head:?}");
    }
    assert_eq!(fake.calls(), 0);
}

#[tokio::test]
async fn clasifica_errores_reales_de_gh_sin_distinguir_mayusculas() {
    let cases: &[(&str, i32, GhReason)] = &[
        (
            "Please run gh auth login to authenticate",
            1,
            GhReason::Auth,
        ),
        ("HTTP 401: Unauthorized", 1, GhReason::Auth),
        ("Bad credentials", 1, GhReason::Auth),
        ("cualquier salida", 4, GhReason::Auth),
        (
            "Could not resolve to a Repository with the name 'O/R'.",
            1,
            GhReason::NoAccess,
        ),
        ("HTTP 403: Forbidden", 1, GhReason::NoAccess),
        ("HTTP 404: Not Found", 1, GhReason::NoAccess),
        (
            "Resource not accessible by integration",
            1,
            GhReason::NoAccess,
        ),
        (
            "You must be a collaborator on this repository",
            1,
            GhReason::NoAccess,
        ),
        (
            "No commits between main and harness/1",
            1,
            GhReason::NoChanges,
        ),
        ("Base ref must be a branch", 1, GhReason::BaseMissing),
        ("Base sha can't be blank", 1, GhReason::BaseMissing),
        (
            "error connecting to https://api.github.com",
            1,
            GhReason::Network,
        ),
        (
            "could not resolve host: api.github.com",
            1,
            GhReason::Network,
        ),
        (
            "dial tcp 140.82.121.6:443: connect: connection refused",
            1,
            GhReason::Network,
        ),
        (
            "Get \"https://api.github.com\": i/o timeout",
            1,
            GhReason::Network,
        ),
        (
            "Client.Timeout exceeded while awaiting headers",
            1,
            GhReason::Network,
        ),
        ("algo raro", 1, GhReason::Other),
        ("HTTP 400: validation failed", 1, GhReason::Other),
        ("pLeAsE rUn gh AUTH LOGIN", 1, GhReason::Auth),
        ("hTtP 404", 1, GhReason::NoAccess),
        ("cOuLd NoT rEsOlVe HoSt: github.com", 1, GhReason::Network),
    ];
    for (text, code, expected) in cases {
        let fake = FakeGh::failing(text, *code);
        let error = find_pull(
            &fake.cli(),
            &repo(),
            "harness/1",
            &CancellationToken::new(),
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(error.reason, *expected, "{text:?} (código {code})");
        assert_eq!(fake.calls(), 1);
    }
}

#[tokio::test]
async fn detalle_de_error_oculta_credenciales_y_tokens_de_github() {
    let text = "HTTP 401: Bad credentials https://usuario:clave@github.com/O/R.git/ ghp_SECRETO123 gho_OTRO456 github_pat_ABCdef789 ghr_REFRESH0";
    let fake = FakeGh::failing(text, 1);
    let error = find_pull(
        &fake.cli(),
        &repo(),
        "harness/1",
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(error.reason, GhReason::Auth);
    for hidden in [
        "usuario",
        "clave",
        "SECRETO123",
        "OTRO456",
        "ABCdef789",
        "REFRESH0",
    ] {
        assert!(
            !error.detail.contains(hidden),
            "se filtró {hidden}: {}",
            error.detail
        );
    }
    assert!(
        error.detail.contains("https://github.com/O/R.git/"),
        "{}",
        error.detail
    );
    assert!(error.detail.contains("***"), "{}", error.detail);
}

#[tokio::test]
async fn gh_ausente_es_not_installed() {
    let tmp = tempdir().unwrap();
    let cli = GhCli {
        program: tmp.path().join("no-existe/gh"),
        search_path: OsString::from("/usr/bin:/bin"),
    };
    let error = find_pull(&cli, &repo(), "harness/1", &CancellationToken::new(), None)
        .await
        .unwrap_err();
    assert_eq!(error.reason, GhReason::NotInstalled);
}

#[tokio::test]
async fn find_pull_cancelado_mata_el_proceso_y_limpia_proc_dir() {
    let fake = FakeGh::new("printf '%s\\n' \"$$\" > \"$dir/pid\"\n/bin/sleep 60\n");
    let cli = fake.cli();
    let procs = fake.procs();
    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();
    let procs_clone = procs.clone();
    let repo = repo();
    let cli_clone = cli.clone();
    let handle = tokio::spawn(async move {
        find_pull(
            &cli_clone,
            &repo,
            "harness/1",
            &cancel_clone,
            Some(&procs_clone),
        )
        .await
    });
    let pidfile = fake.logs.join("pid");
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read_to_string(&pidfile)
        .map(|text| text.trim().is_empty())
        .unwrap_or(true)
    {
        assert!(Instant::now() < deadline, "el gh falso no arrancó");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    while fs::read_dir(&procs)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(true)
    {
        assert!(
            Instant::now() < deadline,
            "el gh falso no se registró en proc_dir"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let pid = fs::read_to_string(&pidfile).unwrap().trim().to_owned();
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("la cancelación no terminó")
        .unwrap();
    let error = result.unwrap_err();
    assert_eq!(error.reason, GhReason::Cancelled);
    assert_empty_dir(&procs);
    assert_process_dead(&pid).await;
}

#[tokio::test]
async fn cancelar_la_busqueda_posterior_a_crear_devuelve_la_pull_request_creada() {
    let behavior = r#"if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
  if [ "$n" = "1" ]; then
    printf '%s\n' '[]'
    exit 0
  fi
  printf '%s\n' "$$" > "$dir/pid"
  /bin/sleep 60
fi
if [ "$1" = "pr" ] && [ "$2" = "create" ]; then
  printf '%s\n' 'https://github.com/O/R/pull/77'
  exit 0
fi
exit 9
"#;
    let fake = FakeGh::new(behavior);
    let cli = fake.cli();
    let procs = fake.procs();
    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();
    let procs_clone = procs.clone();
    let cli_clone = cli.clone();
    let handle = tokio::spawn(async move {
        create_pull(
            &cli_clone,
            &repo(),
            NewPull {
                head: "harness/1".to_owned(),
                base: "main".to_owned(),
                title: "Título".to_owned(),
                body: "Cuerpo".to_owned(),
                draft: true,
            },
            &cancel_clone,
            Some(&procs_clone),
        )
        .await
    });
    let pidfile = fake.logs.join("pid");
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read_to_string(&pidfile)
        .map(|text| text.trim().is_empty())
        .unwrap_or(true)
    {
        assert!(
            Instant::now() < deadline,
            "la búsqueda posterior no arrancó"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    while fs::read_dir(&procs)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(true)
    {
        assert!(
            Instant::now() < deadline,
            "la búsqueda posterior no se registró en proc_dir"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let pid = fs::read_to_string(&pidfile).unwrap().trim().to_owned();
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("la cancelación no terminó")
        .unwrap();
    let pull = result.unwrap();
    assert_eq!(
        pull,
        PullRequest {
            number: 77,
            url: "https://github.com/O/R/pull/77".to_owned(),
            state: PullState::Open,
            draft: true,
            review: None,
            checks: PullChecks::default(),
        }
    );
    assert_empty_dir(&procs);
    assert_process_dead(&pid).await;
}

#[test]
fn entorno_de_gh_filtra_secretos_y_conserva_la_configuracion() {
    if std::env::var("HARNESS_GITHUB_CHILD").is_ok() {
        return;
    }
    let tmp = tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .arg("entorno_de_gh_filtra_secretos_child")
        .arg("--exact")
        .arg("--nocapture")
        .env("HARNESS_GITHUB_CHILD", "1")
        .env("HARNESS_GITHUB_TEST_SECRET", "NO_DEBE_APARECER_123")
        .env("GH_CONFIG_DIR", tmp.path().join("gh-config"))
        .env("XDG_CONFIG_HOME", tmp.path().join("xdg-config"))
        .env("HOME", tmp.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "el hijo falló:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn entorno_de_gh_filtra_secretos_child() {
    if std::env::var("HARNESS_GITHUB_CHILD").ok().as_deref() != Some("1") {
        return;
    }
    let fake = FakeGh::replying("[]");
    let cli = fake.cli();
    find_pull(&cli, &repo(), "harness/1", &CancellationToken::new(), None)
        .await
        .unwrap();
    let env = fake.env(1);
    let raw = fake.env_raw(1);
    assert_eq!(env.get("GH_PROMPT_DISABLED").map(String::as_str), Some("1"));
    assert_eq!(
        env.get("GH_NO_UPDATE_NOTIFIER").map(String::as_str),
        Some("1")
    );
    assert_eq!(env.get("NO_COLOR").map(String::as_str), Some("1"));
    assert_eq!(
        env.get("PATH").map(String::as_str),
        Some(cli.search_path.to_string_lossy().as_ref())
    );
    let expected_gh_config = std::env::var("GH_CONFIG_DIR").unwrap();
    let expected_xdg = std::env::var("XDG_CONFIG_HOME").unwrap();
    assert_eq!(
        env.get("GH_CONFIG_DIR").map(String::as_str),
        Some(expected_gh_config.as_str())
    );
    assert_eq!(
        env.get("XDG_CONFIG_HOME").map(String::as_str),
        Some(expected_xdg.as_str())
    );
    assert!(!env.contains_key("HARNESS_GITHUB_TEST_SECRET"), "{raw}");
    assert!(!raw.contains("NO_DEBE_APARECER_123"), "{raw}");
    assert!(!raw.contains("HARNESS_GITHUB_CHILD"), "{raw}");
}

fn closed_list() -> &'static str {
    r#"[{"number":4,"url":"https://github.com/O/R/pull/4","state":"CLOSED","isDraft":false,"isCrossRepository":false}]"#
}

fn new_pull() -> NewPull {
    NewPull {
        head: "harness/1".to_owned(),
        base: "main".to_owned(),
        title: "Título".to_owned(),
        body: "Cuerpo".to_owned(),
        draft: true,
    }
}

#[tokio::test]
async fn create_pull_no_confunde_la_nueva_con_una_cerrada_que_devuelve_la_busqueda() {
    let gh = FakeGh::new(&format!(
        "case \"$2\" in\n  create) echo https://github.com/O/R/pull/9 ;;\n  *) printf '%s\\n' {} ;;\nesac\nexit 0\n",
        shell_quote(closed_list())
    ));
    let pull = create_pull(
        &gh.cli(),
        &repo(),
        new_pull(),
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(pull.number, 9);
    assert_eq!(pull.state, PullState::Open);
    assert!(pull.draft);
}

#[tokio::test]
async fn create_pull_no_enlaza_una_cerrada_si_gh_dice_que_ya_existe() {
    let gh = FakeGh::new(&format!(
        "case \"$2\" in\n  create) echo 'a pull request already exists' >&2; exit 1 ;;\n  *) printf '%s\\n' {} ;;\nesac\nexit 0\n",
        shell_quote(closed_list())
    ));
    let err = create_pull(
        &gh.cli(),
        &repo(),
        new_pull(),
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(err.reason, GhReason::Other);
}

#[tokio::test]
async fn una_comprobacion_fallida_sin_nombre_no_se_pierde() {
    let gh = FakeGh::replying(
        r#"[{"number":4,"url":"https://github.com/O/R/pull/4","state":"OPEN","statusCheckRollup":[{"status":"COMPLETED","conclusion":"FAILURE"}]}]"#,
    );
    let pull = find_pull(
        &gh.cli(),
        &repo(),
        "harness/1",
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(pull.checks.failed, ["sin nombre"]);
}

const QUERY_ARG: &str = "query($owner:String!,$name:String!,$number:Int!){repository(owner:$owner,name:$name){pullRequest(number:$number){number url state isDraft headRefName headRefOid isCrossRepository reviewThreads(last:100){totalCount nodes{id isResolved isOutdated path line originalLine comments(first:30){totalCount nodes{author{login} body url createdAt isMinimized}}}} reviews(last:50){totalCount nodes{id state author{login} body url submittedAt isMinimized}} comments(last:50){totalCount nodes{id author{login} body url createdAt isMinimized}}commits(last:1){nodes{commit{oid statusCheckRollup{contexts(last:100){totalCount nodes{__typename ... on CheckRun{databaseId name status conclusion detailsUrl title summary checkSuite{app{slug} workflowRun{workflow{name}}}} ... on StatusContext{context state description targetUrl}}}}}}}}}}";

fn pull_response(pull: serde_json::Value) -> String {
    json!({"data": {"repository": {"pullRequest": pull}}}).to_string()
}

#[tokio::test]
async fn pull_comments_envia_argumentos_exactos_y_aisla_el_proceso() {
    let response = pull_response(json!({
        "number": 12,
        "url": "https://github.com/O/R/pull/12",
        "state": "OPEN",
        "isDraft": false,
        "headRefName": "harness/1",
        "headRefOid": "abc123",
        "isCrossRepository": false,
        "reviewThreads": {"totalCount": 0, "nodes": []},
        "reviews": {"totalCount": 0, "nodes": []},
        "comments": {"totalCount": 0, "nodes": []}
    }));
    let fake = FakeGh::replying(&response);
    let cli = fake.cli();
    let procs = fake.procs();
    let result = pull_comments(&cli, &repo(), 12, &CancellationToken::new(), Some(&procs))
        .await
        .unwrap();
    assert_eq!(
        result,
        PullComments {
            number: 12,
            state: PullState::Open,
            head_branch: "harness/1".to_owned(),
            head_commit: "abc123".to_owned(),
            truncated: false,
            comments: Vec::new(),
            failed_checks: Vec::new(),
            checks_pending: false,
        }
    );
    assert_eq!(fake.calls(), 1);
    assert_eq!(
        fake.args(1),
        [
            "api".to_owned(),
            "graphql".to_owned(),
            "--hostname".to_owned(),
            "github.com".to_owned(),
            "-f".to_owned(),
            format!("query={QUERY_ARG}"),
            "-f".to_owned(),
            "owner=O".to_owned(),
            "-f".to_owned(),
            "name=R".to_owned(),
            "-F".to_owned(),
            "number=12".to_owned(),
        ]
    );
    assert_eq!(fake.stdin(1), "");
    fake.assert_clean_workdir(1);
    let env = fake.env(1);
    assert_eq!(env.get("GH_PROMPT_DISABLED").map(String::as_str), Some("1"));
    assert_eq!(
        env.get("GH_NO_UPDATE_NOTIFIER").map(String::as_str),
        Some("1")
    );
    assert_eq!(env.get("NO_COLOR").map(String::as_str), Some("1"));
    assert_eq!(
        env.get("PATH").map(String::as_str),
        Some(cli.search_path.to_string_lossy().as_ref())
    );
    assert_empty_dir(&procs);
}

#[tokio::test]
async fn pull_comments_lee_hilos_respuestas_revisiones_y_comentarios() {
    let response = pull_response(json!({
        "number": 12,
        "url": "https://github.com/O/R/pull/12",
        "state": "OPEN",
        "isDraft": false,
        "headRefName": "feat/rama",
        "headRefOid": "abc123",
        "isCrossRepository": false,
        "reviewThreads": {
            "totalCount": 4,
            "nodes": [
                {
                    "id": "resuelto",
                    "isResolved": true,
                    "isOutdated": false,
                    "path": "src/ignorado.rs",
                    "line": 1,
                    "comments": {"totalCount": 1, "nodes": [{"body": "no", "isMinimized": false}]}
                },
                {
                    "id": "hilo-b",
                    "isResolved": false,
                    "isOutdated": true,
                    "path": "src/b.rs",
                    "line": null,
                    "originalLine": 20,
                    "comments": {
                        "totalCount": 3,
                        "nodes": [
                            {
                                "author": {"login": "bob"},
                                "body": "Revisa esto\r\n<!-- oculto\nvarias -->\r\nlínea\t\u{0007}fin",
                                "url": "https://github.com/O/R/pull/12#discussion_r1",
                                "createdAt": "2026-01-02T10:00:00Z",
                                "isMinimized": false
                            },
                            {
                                "author": {"login": "carol"},
                                "body": "Hecho <!--pendiente-->",
                                "url": "https://github.com/O/R/pull/12#discussion_r2",
                                "createdAt": "2026-01-02T11:00:00Z",
                                "isMinimized": false
                            },
                            {
                                "author": {"login": "oculto"},
                                "body": "oculta",
                                "isMinimized": true
                            }
                        ]
                    }
                },
                {
                    "id": "hilo-a",
                    "isResolved": false,
                    "path": "src/a.rs",
                    "line": 10,
                    "originalLine": 99,
                    "comments": {
                        "totalCount": 3,
                        "nodes": [
                            {
                                "author": {"login": "oculto"},
                                "body": "oculta",
                                "isMinimized": true
                            },
                            {
                                "author": {"login": "ana"},
                                "body": "Primero visible",
                                "url": "HTTPS://GITHUB.COM/o/r/PULL/12#discussion_r3",
                                "createdAt": "2026-01-01T10:00:00Z",
                                "isMinimized": false
                            },
                            {
                                "author": {"login": "luis"},
                                "body": "Respuesta",
                                "url": "https://github.com/otro/R/pull/12#discussion_r4",
                                "createdAt": "2026-01-01T11:00:00Z",
                                "isMinimized": false
                            }
                        ]
                    }
                },
                {
                    "id": "hilo-vacio",
                    "isResolved": false,
                    "path": "src/c.rs",
                    "line": 30,
                    "comments": {
                        "totalCount": 2,
                        "nodes": [
                            {"body": "<!-- nada -->", "isMinimized": false},
                            {"body": "   ", "isMinimized": true}
                        ]
                    }
                }
            ]
        },
        "reviews": {
            "totalCount": 7,
            "nodes": [
                {"id": "r1", "state": "PENDING", "author": {"login": "a"}, "body": "pendiente", "submittedAt": "2026-01-01T00:00:00Z", "isMinimized": false},
                {"id": "r2", "state": "DISMISSED", "author": {"login": "a"}, "body": "descartada", "submittedAt": "2026-01-01T00:00:00Z", "isMinimized": false},
                {"id": "r3", "state": "APPROVED", "author": {"login": "a"}, "body": "oculta", "submittedAt": "2026-01-01T00:00:00Z", "isMinimized": true},
                {"id": "r4", "state": "COMMENTED", "author": {"login": "a"}, "body": "<!-- sin texto --> \r\n", "submittedAt": "2026-01-01T00:00:00Z", "isMinimized": false},
                {
                    "id": "r5",
                    "state": "COMMENTED",
                    "author": {"login": "dora"},
                    "body": "Revisión <b>uno</b>",
                    "url": "https://github.com/O/R/pull/12#pullrequestreview-5",
                    "submittedAt": "2026-01-03T10:00:00Z",
                    "isMinimized": false
                },
                {
                    "id": "r6",
                    "state": "APPROVED",
                    "author": {"login": "eva"},
                    "body": "Revisión dos",
                    "url": "https://github.com/ajeno/R/pull/12#pullrequestreview-6",
                    "submittedAt": "2026-01-04T10:00:00Z",
                    "isMinimized": false
                },
                {
                    "id": "r7",
                    "state": "CHANGES_REQUESTED",
                    "author": null,
                    "body": "Sin autor",
                    "submittedAt": null,
                    "isMinimized": false
                }
            ]
        },
        "comments": {
            "totalCount": 4,
            "nodes": [
                {"id": "c1", "author": {"login": "x"}, "body": "oculto", "isMinimized": true},
                {"id": "c2", "author": {"login": "x"}, "body": "  <!-- nada --> ", "isMinimized": false},
                {
                    "id": "c3",
                    "author": {"login": "fede"},
                    "body": "Comentario uno",
                    "url": "https://github.com/O/R/pull/12#issuecomment-1",
                    "createdAt": "2026-01-05T10:00:00Z",
                    "isMinimized": false
                },
                {
                    "id": "c4",
                    "author": {"login": "gabi"},
                    "body": "Comentario dos",
                    "url": "https://github.com/O/R/pull/12?otra=1",
                    "createdAt": "2026-01-06T10:00:00Z",
                    "isMinimized": false
                }
            ]
        }
    }));
    let fake = FakeGh::replying(&response);
    let comments = pull_comments(&fake.cli(), &repo(), 12, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert_eq!(comments.number, 12);
    assert_eq!(comments.state, PullState::Open);
    assert_eq!(comments.head_branch, "feat/rama");
    assert_eq!(comments.head_commit, "abc123");
    assert!(!comments.truncated);
    let kinds: Vec<PullCommentKind> = comments
        .comments
        .iter()
        .map(|comment| comment.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            PullCommentKind::Thread,
            PullCommentKind::Thread,
            PullCommentKind::Review,
            PullCommentKind::Review,
            PullCommentKind::Review,
            PullCommentKind::Comment,
            PullCommentKind::Comment,
        ]
    );

    let a = &comments.comments[0];
    assert_eq!(a.id, "hilo-a");
    assert_eq!(a.author.as_deref(), Some("ana"));
    assert_eq!(a.body, "Primero visible");
    assert_eq!(a.path.as_deref(), Some("src/a.rs"));
    assert_eq!(a.line, Some(10));
    assert!(!a.outdated);
    assert_eq!(a.url, "HTTPS://GITHUB.COM/o/r/PULL/12#discussion_r3");
    assert_eq!(a.at.as_deref(), Some("2026-01-01T10:00:00Z"));
    assert_eq!(a.replies.len(), 1);
    assert_eq!(a.replies[0].author.as_deref(), Some("luis"));
    assert_eq!(a.replies[0].body, "Respuesta");

    let b = &comments.comments[1];
    assert_eq!(b.id, "hilo-b");
    assert_eq!(b.author.as_deref(), Some("bob"));
    assert_eq!(b.body, "Revisa esto\n\nlínea\tfin");
    assert_eq!(b.path.as_deref(), Some("src/b.rs"));
    assert_eq!(b.line, Some(20));
    assert!(b.outdated);
    assert_eq!(b.url, "https://github.com/O/R/pull/12#discussion_r1");
    assert_eq!(b.replies.len(), 1);
    assert_eq!(b.replies[0].author.as_deref(), Some("carol"));
    assert_eq!(b.replies[0].body, "Hecho");

    let r1 = &comments.comments[2];
    assert_eq!(r1.id, "r5");
    assert_eq!(r1.author.as_deref(), Some("dora"));
    assert_eq!(r1.body, "Revisión <b>uno</b>");
    assert_eq!(r1.at.as_deref(), Some("2026-01-03T10:00:00Z"));
    assert_eq!(r1.url, "https://github.com/O/R/pull/12#pullrequestreview-5");
    assert!(r1.replies.is_empty());
    assert_eq!(r1.path, None);
    assert_eq!(r1.line, None);

    let r2 = &comments.comments[3];
    assert_eq!(r2.id, "r6");
    assert_eq!(r2.url, "");
    assert_eq!(r2.at.as_deref(), Some("2026-01-04T10:00:00Z"));

    let r3 = &comments.comments[4];
    assert_eq!(r3.id, "r7");
    assert_eq!(r3.author, None);
    assert_eq!(r3.at, None);

    let c1 = &comments.comments[5];
    assert_eq!(c1.id, "c3");
    assert_eq!(c1.kind, PullCommentKind::Comment);
    assert_eq!(c1.body, "Comentario uno");
    assert_eq!(c1.path, None);
    assert_eq!(c1.line, None);
    assert!(!c1.outdated);
    assert_eq!(c1.url, "https://github.com/O/R/pull/12#issuecomment-1");
    assert_eq!(c1.at.as_deref(), Some("2026-01-05T10:00:00Z"));

    let c2 = &comments.comments[6];
    assert_eq!(c2.id, "c4");
    assert_eq!(c2.url, "https://github.com/O/R/pull/12?otra=1");

    let value = serde_json::to_value(&comments).unwrap();
    assert_eq!(value["comments"][0]["kind"], "thread");
    assert_eq!(value["comments"][2]["kind"], "review");
    assert_eq!(value["comments"][5]["kind"], "comment");
    assert!(value["comments"][0].get("outdated").is_some());
    assert!(value["comments"][0]["replies"].is_array());
}

#[tokio::test]
async fn pull_comments_corta_textos_sin_partir_caracteres_y_marca_truncated() {
    let long_body = format!("{}😀resto", "á".repeat(3998));
    let long_reply = "😀".repeat(4001);
    let response = pull_response(json!({
        "number": 1,
        "state": "OPEN",
        "headRefName": "harness/1",
        "headRefOid": "abc",
        "isCrossRepository": false,
        "reviewThreads": {
            "totalCount": 1,
            "nodes": [{
                "id": "hilo",
                "isResolved": false,
                "path": "src/a.rs",
                "line": 1,
                "comments": {
                    "totalCount": 2,
                    "nodes": [
                        {"author": {"login": "a"}, "body": long_body, "isMinimized": false},
                        {"author": {"login": "b"}, "body": long_reply, "isMinimized": false}
                    ]
                }
            }]
        },
        "reviews": {"totalCount": 0, "nodes": []},
        "comments": {"totalCount": 0, "nodes": []}
    }));
    let fake = FakeGh::replying(&response);
    let comments = pull_comments(&fake.cli(), &repo(), 1, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert!(comments.truncated);
    let body = &comments.comments[0].body;
    assert_eq!(body.chars().count(), 4000);
    assert_eq!(body, &format!("{}😀…", "á".repeat(3998)));
    assert!(body.ends_with('…'));
    let reply = &comments.comments[0].replies[0].body;
    assert_eq!(reply.chars().count(), 4000);
    assert_eq!(reply, &format!("{}…", "😀".repeat(3999)));
}

#[tokio::test]
async fn pull_comments_truncated_por_total_count_y_tolera_nulos() {
    let response = pull_response(json!({
        "number": 2,
        "state": "CLOSED",
        "headRefName": "harness/2",
        "headRefOid": "def",
        "isCrossRepository": false,
        "reviewThreads": {
            "totalCount": 2,
            "nodes": [{
                "id": "hilo",
                "isResolved": null,
                "isOutdated": null,
                "path": null,
                "line": null,
                "originalLine": null,
                "comments": {
                    "totalCount": 1,
                    "nodes": [
                        null,
                        {
                            "author": null,
                            "body": "Hola",
                            "url": null,
                            "createdAt": null,
                            "isMinimized": null
                        }
                    ]
                }
            }]
        },
        "reviews": {
            "totalCount": 1,
            "nodes": [{
                "id": null,
                "state": "COMMENTED",
                "author": {"login": null},
                "body": "Revisión",
                "url": null,
                "submittedAt": null,
                "isMinimized": null
            }]
        },
        "comments": {
            "totalCount": 1,
            "nodes": [{
                "id": null,
                "author": null,
                "body": "Comentario",
                "url": null,
                "createdAt": null,
                "isMinimized": null
            }]
        }
    }));
    let fake = FakeGh::replying(&response);
    let comments = pull_comments(&fake.cli(), &repo(), 2, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert_eq!(comments.state, PullState::Closed);
    assert!(comments.truncated);
    assert_eq!(comments.comments.len(), 3);
    let thread = &comments.comments[0];
    assert_eq!(thread.id, "hilo");
    assert_eq!(thread.author, None);
    assert_eq!(thread.body, "Hola");
    assert_eq!(thread.path, None);
    assert_eq!(thread.line, None);
    assert!(!thread.outdated);
    assert_eq!(thread.url, "");
    assert_eq!(thread.at, None);
    assert!(thread.replies.is_empty());
    let review = &comments.comments[1];
    assert_eq!(review.id, "");
    assert_eq!(review.body, "Revisión");
    assert_eq!(review.author, None);
    let comment = &comments.comments[2];
    assert_eq!(comment.id, "");
    assert_eq!(comment.body, "Comentario");
}

#[tokio::test]
async fn pull_comments_trunca_si_un_hilo_tiene_mas_comentarios() {
    let response = pull_response(json!({
        "number": 3,
        "state": "MERGED",
        "headRefName": "harness/3",
        "headRefOid": "ghi",
        "isCrossRepository": false,
        "reviewThreads": {
            "totalCount": 1,
            "nodes": [{
                "id": "hilo",
                "isResolved": false,
                "path": "src/a.rs",
                "line": 5,
                "comments": {
                    "totalCount": 2,
                    "nodes": [{"author": {"login": "a"}, "body": "uno", "isMinimized": false}]
                }
            }]
        },
        "reviews": {"totalCount": 0, "nodes": []},
        "comments": {"totalCount": 2, "nodes": [
            {"id": "c", "author": {"login": "a"}, "body": "dos", "isMinimized": false}
        ]}
    }));
    let fake = FakeGh::replying(&response);
    let comments = pull_comments(&fake.cli(), &repo(), 3, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert!(comments.truncated);
    assert_eq!(comments.comments.len(), 2);
}

fn failing_with(stdout: &str, code: i32) -> String {
    format!("/bin/cat <<'FIN_GH'\n{stdout}\nFIN_GH\nexit {code}\n")
}

#[tokio::test]
async fn pull_comments_clasifica_respuestas_null_errores_fork_e_incompletas() {
    let no_access = json!({
        "data": {"repository": {"pullRequest": null}},
        "errors": [{"message": "Resource not accessible by integration"}]
    })
    .to_string();
    for (stdout, code, expected) in [
        (no_access.as_str(), 0, GhReason::NoAccess),
        (no_access.as_str(), 1, GhReason::NoAccess),
        (
            r#"{"data":{"repository":{"pullRequest":null}},"errors":[{"message":"HTTP 401: Bad credentials"}]}"#,
            0,
            GhReason::Auth,
        ),
        (
            r#"{"data":{"repository":{"pullRequest":null}},"errors":[{"message":"Please run gh auth login"}]}"#,
            1,
            GhReason::Auth,
        ),
        (
            r#"{"data":{"repository":{"pullRequest":null}},"errors":[{"message":"could not resolve host: api.github.com"}]}"#,
            0,
            GhReason::Network,
        ),
        (
            r#"{"data":{"repository":null},"errors":[{"message":"Could not resolve to a Repository"}]}"#,
            1,
            GhReason::NoAccess,
        ),
        (
            r#"{"data":{"repository":{"pullRequest":null}}}"#,
            0,
            GhReason::NoAccess,
        ),
    ] {
        let fake = FakeGh::new(&failing_with(stdout, code));
        let error = pull_comments(&fake.cli(), &repo(), 12, &CancellationToken::new(), None)
            .await
            .unwrap_err();
        assert_eq!(error.reason, expected, "{stdout} (código {code})");
    }

    let fork = pull_response(json!({
        "number": 12,
        "state": "OPEN",
        "headRefName": "harness/1",
        "headRefOid": "abc",
        "isCrossRepository": true,
        "reviewThreads": {"totalCount": 0, "nodes": []},
        "reviews": {"totalCount": 0, "nodes": []},
        "comments": {"totalCount": 0, "nodes": []}
    }));
    let fake = FakeGh::replying(&fork);
    let error = pull_comments(&fake.cli(), &repo(), 12, &CancellationToken::new(), None)
        .await
        .unwrap_err();
    assert_eq!(error.reason, GhReason::Other);

    let incomplete = pull_response(json!({
        "number": 12,
        "state": "OPEN",
        "headRefOid": "abc",
        "isCrossRepository": false
    }));
    let fake = FakeGh::replying(&incomplete);
    let error = pull_comments(&fake.cli(), &repo(), 12, &CancellationToken::new(), None)
        .await
        .unwrap_err();
    assert_eq!(error.reason, GhReason::Other);

    let broken = FakeGh::replying("no es json");
    let error = pull_comments(&broken.cli(), &repo(), 12, &CancellationToken::new(), None)
        .await
        .unwrap_err();
    assert_eq!(error.reason, GhReason::Other);

    let empty = FakeGh::replying("");
    let error = pull_comments(&empty.cli(), &repo(), 12, &CancellationToken::new(), None)
        .await
        .unwrap_err();
    assert_eq!(error.reason, GhReason::Other);

    for (text, expected) in [
        ("HTTP 403: Forbidden", GhReason::NoAccess),
        ("Please run gh auth login to authenticate", GhReason::Auth),
        ("Could not resolve host: api.github.com", GhReason::Network),
    ] {
        let fake = FakeGh::failing(text, 1);
        let error = pull_comments(&fake.cli(), &repo(), 12, &CancellationToken::new(), None)
            .await
            .unwrap_err();
        assert_eq!(error.reason, expected, "{text}");
    }
}

#[tokio::test]
async fn pull_comments_cancelado_mata_el_proceso_y_limpia_proc_dir() {
    let fake = FakeGh::new("printf '%s\\n' \"$$\" > \"$dir/pid\"\n/bin/sleep 60\n");
    let cli = fake.cli();
    let procs = fake.procs();
    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();
    let procs_clone = procs.clone();
    let repo = repo();
    let cli_clone = cli.clone();
    let handle = tokio::spawn(async move {
        pull_comments(&cli_clone, &repo, 12, &cancel_clone, Some(&procs_clone)).await
    });
    let pidfile = fake.logs.join("pid");
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read_to_string(&pidfile)
        .map(|text| text.trim().is_empty())
        .unwrap_or(true)
    {
        assert!(Instant::now() < deadline, "el gh falso no arrancó");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    while fs::read_dir(&procs)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(true)
    {
        assert!(
            Instant::now() < deadline,
            "el gh falso no se registró en proc_dir"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let pid = fs::read_to_string(&pidfile).unwrap().trim().to_owned();
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("la cancelación no terminó")
        .unwrap();
    let error = result.unwrap_err();
    assert_eq!(error.reason, GhReason::Cancelled);
    assert_empty_dir(&procs);
    assert_process_dead(&pid).await;
}

fn pull_with_contexts(number: u64, contexts: serde_json::Value) -> String {
    pull_response(json!({
        "number": number,
        "url": format!("https://github.com/O/R/pull/{number}"),
        "state": "OPEN",
        "isDraft": false,
        "headRefName": "harness/1",
        "headRefOid": "abc",
        "isCrossRepository": false,
        "reviewThreads": {"totalCount": 0, "nodes": []},
        "reviews": {"totalCount": 0, "nodes": []},
        "comments": {"totalCount": 0, "nodes": []},
        "commits": {
            "nodes": [{
                "commit": {
                    "oid": "abc",
                    "statusCheckRollup": {"contexts": contexts}
                }
            }]
        }
    }))
    .to_string()
}

fn action_check(
    database_id: u64,
    name: &str,
    workflow: &str,
    status: &str,
    conclusion: Option<&str>,
    app: &str,
) -> serde_json::Value {
    json!({
        "__typename": "CheckRun",
        "databaseId": database_id,
        "name": name,
        "status": status,
        "conclusion": conclusion,
        "detailsUrl": format!("https://github.com/O/R/actions/runs/9/job/{database_id}"),
        "title": "Título",
        "summary": "Resumen",
        "checkSuite": {
            "app": {"slug": app},
            "workflowRun": {"workflow": {"name": workflow}}
        }
    })
}

#[tokio::test]
async fn pull_comments_lee_comprobaciones_fallidas_y_failed_check_logs_lee_el_registro() {
    let response = pull_with_contexts(
        12,
        json!({
            "totalCount": 4,
            "nodes": [
                action_check(101, "clippy", "CI", "COMPLETED", Some("FAILURE"), "github-actions"),
                action_check(102, "tests", "CI", "COMPLETED", Some("SUCCESS"), "github-actions"),
                {
                    "__typename": "CheckRun",
                    "databaseId": 103,
                    "name": "formato",
                    "status": "COMPLETED",
                    "conclusion": "FAILURE",
                    "detailsUrl": "https://github.com/O/R/actions/runs/9/job/103",
                    "title": "Formato <b>roto</b>",
                    "summary": "Detalle <!-- oculto -->\r\ncon\u{0007}control",
                    "checkSuite": {
                        "app": {"slug": "github-actions"},
                        "workflowRun": {"workflow": {"name": "CI"}}
                    }
                },
                {
                    "__typename": "CheckRun",
                    "databaseId": 104,
                    "name": "sin-resumen",
                    "status": "COMPLETED",
                    "conclusion": "TIMED_OUT",
                    "detailsUrl": "https://github.com/O/R/actions/runs/9/job/104",
                    "title": null,
                    "summary": "   ",
                    "checkSuite": {"app": {"slug": "github-actions"}, "workflowRun": null}
                }
            ]
        }),
    );
    let fake = FakeGh::replying(&response);
    let comments = pull_comments(&fake.cli(), &repo(), 12, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert!(!comments.checks_pending);
    assert!(!comments.truncated);
    assert_eq!(comments.failed_checks.len(), 3);
    let clippy = comments
        .failed_checks
        .iter()
        .find(|check| check.id == "check:CI/clippy")
        .unwrap();
    assert_eq!(clippy.name, "clippy");
    assert_eq!(clippy.workflow.as_deref(), Some("CI"));
    assert_eq!(clippy.job, Some(101));
    assert_eq!(clippy.summary.as_deref(), Some("Título\n\nResumen"));
    assert_eq!(clippy.log, None);
    assert!(!clippy.log_error);
    assert_eq!(clippy.url, "https://github.com/O/R/actions/runs/9/job/101");
    let formato = comments
        .failed_checks
        .iter()
        .find(|check| check.id == "check:CI/formato")
        .unwrap();
    assert_eq!(
        formato.summary.as_deref(),
        Some("Formato <b>roto</b>\n\nDetalle \nconcontrol")
    );
    let sin_resumen = comments
        .failed_checks
        .iter()
        .find(|check| check.id == "check:/sin-resumen")
        .unwrap();
    assert_eq!(sin_resumen.workflow, None);
    assert_eq!(sin_resumen.summary, None);

    let value = serde_json::to_value(clippy).unwrap();
    assert_eq!(
        value,
        json!({
            "id": "check:CI/clippy",
            "name": "clippy",
            "workflow": "CI",
            "summary": "Título\n\nResumen",
            "log": null,
            "logError": false,
            "url": "https://github.com/O/R/actions/runs/9/job/101"
        })
    );
    assert!(value.get("job").is_none());

    let log = "\u{feff}2026-12-25T18:32:42.9610130Z ##[group]Run cargo clippy --locked\n2026-12-25T18:32:42.9611450Z shell: /bin/bash -e {0}\n2026-12-25T18:32:42.9611600Z env:\n2026-12-25T18:32:42.9611750Z   CARGO: x\n2026-12-25T18:32:42.9611900Z ##[endgroup]\n2026-12-25T18:32:43.0000000Z error[E0425]: no se encontró\n2026-12-25T18:32:44.0000000Z ##[error]Process completed with exit code 1.\n2026-12-25T18:32:44.1000000Z Post job cleanup.\n2026-12-25T18:32:44.2000000Z [command]/usr/bin/git status\n";
    let logs = FakeGh::replying(log);
    let cli = logs.cli();
    let procs = logs.procs();
    let mut checks = vec![clippy.clone()];
    failed_check_logs(
        &cli,
        &repo(),
        &mut checks,
        &CancellationToken::new(),
        Some(&procs),
    )
    .await;
    assert_eq!(logs.calls(), 1);
    assert_eq!(
        logs.args(1),
        [
            "api".to_owned(),
            "--hostname".to_owned(),
            "github.com".to_owned(),
            "repos/O/R/actions/jobs/101/logs".to_owned(),
        ]
    );
    assert_eq!(logs.stdin(1), "");
    logs.assert_clean_workdir(1);
    assert_empty_dir(&procs);
    assert_eq!(
        checks[0].log.as_deref(),
        Some(
            "Run cargo clippy --locked\nerror[E0425]: no se encontró\nError: Process completed with exit code 1."
        )
    );
    assert!(!checks[0].log_error);
}

#[tokio::test]
async fn pull_comments_ignora_canceladas_omitidas_y_correctas() {
    let response = pull_with_contexts(
        1,
        json!({
            "totalCount": 6,
            "nodes": [
                action_check(1, "cancelada", "CI", "COMPLETED", Some("CANCELLED"), "github-actions"),
                action_check(2, "omitida", "CI", "COMPLETED", Some("SKIPPED"), "github-actions"),
                action_check(3, "correcta", "CI", "COMPLETED", Some("SUCCESS"), "github-actions"),
                action_check(4, "neutra", "CI", "COMPLETED", Some("NEUTRAL"), "github-actions"),
                action_check(5, "stale", "CI", "COMPLETED", Some("STALE"), "github-actions"),
                {
                    "__typename": "StatusContext",
                    "context": "estado-ok",
                    "state": "SUCCESS",
                    "description": "todo bien",
                    "targetUrl": "https://github.com/O/R/commit/abc"
                }
            ]
        }),
    );
    let fake = FakeGh::replying(&response);
    let comments = pull_comments(&fake.cli(), &repo(), 1, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert!(comments.failed_checks.is_empty());
    assert!(!comments.checks_pending);
    assert!(!comments.truncated);
}

#[tokio::test]
async fn pull_comments_prefiere_la_ejecucion_repetida_con_mayor_database_id() {
    let pasa_despues = pull_with_contexts(
        2,
        json!({
            "totalCount": 2,
            "nodes": [
                action_check(50, "tests", "CI", "COMPLETED", Some("FAILURE"), "github-actions"),
                action_check(80, "tests", "CI", "COMPLETED", Some("SUCCESS"), "github-actions")
            ]
        }),
    );
    let fake = FakeGh::replying(&pasa_despues);
    let comments = pull_comments(&fake.cli(), &repo(), 2, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert!(comments.failed_checks.is_empty());
    assert!(!comments.checks_pending);

    let falla_despues = pull_with_contexts(
        3,
        json!({
            "totalCount": 2,
            "nodes": [
                action_check(50, "tests", "CI", "COMPLETED", Some("SUCCESS"), "github-actions"),
                action_check(80, "tests", "CI", "COMPLETED", Some("FAILURE"), "github-actions")
            ]
        }),
    );
    let fake = FakeGh::replying(&falla_despues);
    let comments = pull_comments(&fake.cli(), &repo(), 3, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert_eq!(comments.failed_checks.len(), 1);
    assert_eq!(comments.failed_checks[0].id, "check:CI/tests");
    assert_eq!(comments.failed_checks[0].job, Some(80));

    let repite_en_marcha = pull_with_contexts(
        4,
        json!({
            "totalCount": 2,
            "nodes": [
                action_check(50, "tests", "CI", "COMPLETED", Some("FAILURE"), "github-actions"),
                action_check(80, "tests", "CI", "IN_PROGRESS", None, "github-actions")
            ]
        }),
    );
    let fake = FakeGh::replying(&repite_en_marcha);
    let comments = pull_comments(&fake.cli(), &repo(), 4, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert!(comments.failed_checks.is_empty());
    assert!(comments.checks_pending);
}

#[tokio::test]
async fn pull_comments_lee_status_context_apps_ajenas_pendientes_y_urls_ajenas() {
    let response = pull_with_contexts(
        5,
        json!({
            "totalCount": 8,
            "nodes": [
                {
                    "__typename": "StatusContext",
                    "context": "seguridad",
                    "state": "ERROR",
                    "description": "Vulnerabilidad <!-- x --> encontrada",
                    "targetUrl": "https://github.com/O/R/commit/abc"
                },
                {
                    "__typename": "StatusContext",
                    "context": "en-curso",
                    "state": "PENDING",
                    "description": "esperando",
                    "targetUrl": "https://github.com/O/R/commit/abc"
                },
                {
                    "__typename": "StatusContext",
                    "context": "esperado",
                    "state": "EXPECTED",
                    "description": "esperando",
                    "targetUrl": "https://github.com/O/R/commit/abc"
                },
                action_check(20, "ajena", "Deploy", "COMPLETED", Some("FAILURE"), "otra-app"),
                {
                    "__typename": "CheckRun",
                    "databaseId": 21,
                    "name": "url-ajena",
                    "status": "COMPLETED",
                    "conclusion": "STARTUP_FAILURE",
                    "detailsUrl": "https://github.com/otro/R/actions/runs/1",
                    "title": "No",
                    "summary": null,
                    "checkSuite": {
                        "app": {"slug": "github-actions"},
                        "workflowRun": {"workflow": {"name": "CI"}}
                    }
                },
                {
                    "__typename": "CheckRun",
                    "databaseId": 22,
                    "name": "en-marcha",
                    "status": "QUEUED",
                    "conclusion": null,
                    "detailsUrl": "https://github.com/O/R/actions/runs/1",
                    "title": null,
                    "summary": null,
                    "checkSuite": {
                        "app": {"slug": "github-actions"},
                        "workflowRun": {"workflow": {"name": "CI"}}
                    }
                },
                {
                    "__typename": "StatusContext",
                    "context": "url-ajena",
                    "state": "FAILURE",
                    "description": "falló",
                    "targetUrl": "https://gitlab.com/O/R/commit/abc"
                },
                {
                    "__typename": "StatusContext",
                    "context": "http",
                    "state": "FAILURE",
                    "description": null,
                    "targetUrl": "http://github.com/O/R/commit/abc"
                }
            ]
        }),
    );
    let fake = FakeGh::replying(&response);
    let mut comments = pull_comments(&fake.cli(), &repo(), 5, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert!(comments.checks_pending);
    let ids: Vec<&str> = comments
        .failed_checks
        .iter()
        .map(|check| check.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "status:http",
            "status:seguridad",
            "status:url-ajena",
            "check:CI/url-ajena",
            "check:Deploy/ajena",
        ]
    );
    let seguridad = &comments.failed_checks[1];
    assert_eq!(seguridad.name, "seguridad");
    assert_eq!(seguridad.workflow, None);
    assert_eq!(seguridad.job, None);
    assert_eq!(
        seguridad.summary.as_deref(),
        Some("Vulnerabilidad  encontrada")
    );
    assert_eq!(seguridad.url, "https://github.com/O/R/commit/abc");
    assert_eq!(comments.failed_checks[0].url, "");
    assert_eq!(comments.failed_checks[2].url, "");
    assert_eq!(comments.failed_checks[0].summary, None);
    let ajena = &comments.failed_checks[4];
    assert_eq!(ajena.job, None);
    assert_eq!(ajena.workflow.as_deref(), Some("Deploy"));
    let url_ajena = &comments.failed_checks[3];
    assert_eq!(url_ajena.url, "");
    assert_eq!(url_ajena.job, Some(21));
    assert_eq!(url_ajena.summary.as_deref(), Some("No"));

    let logs = FakeGh::replying("##[error]no debería leerse");
    failed_check_logs(
        &logs.cli(),
        &repo(),
        &mut comments.failed_checks,
        &CancellationToken::new(),
        None,
    )
    .await;
    assert_eq!(logs.calls(), 1);
    assert!(comments.failed_checks[4].log.is_none());
    assert!(!comments.failed_checks[4].log_error);
    assert!(comments.failed_checks[3].log.is_some());
}

#[tokio::test]
async fn pull_comments_sin_status_check_rollup_y_mas_de_100_contextos() {
    let missing = pull_response(json!({
        "number": 6, "state": "OPEN", "headRefName": "harness/1", "headRefOid": "abc",
        "isCrossRepository": false,
        "reviewThreads": {"totalCount": 0, "nodes": []},
        "reviews": {"totalCount": 0, "nodes": []},
        "comments": {"totalCount": 0, "nodes": []}
    }));
    let fake = FakeGh::replying(&missing);
    let comments = pull_comments(&fake.cli(), &repo(), 6, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert!(comments.failed_checks.is_empty());
    assert!(!comments.checks_pending);
    assert!(!comments.truncated);

    for no_rollup in [
        json!({
            "number": 6, "state": "OPEN", "headRefName": "harness/1", "headRefOid": "abc",
            "isCrossRepository": false,
            "reviewThreads": {"totalCount": 0, "nodes": []},
            "reviews": {"totalCount": 0, "nodes": []},
            "comments": {"totalCount": 0, "nodes": []},
            "commits": {"nodes": []}
        }),
        json!({
            "number": 6, "state": "OPEN", "headRefName": "harness/1", "headRefOid": "abc",
            "isCrossRepository": false,
            "reviewThreads": {"totalCount": 0, "nodes": []},
            "reviews": {"totalCount": 0, "nodes": []},
            "comments": {"totalCount": 0, "nodes": []},
            "commits": {"nodes": [{"commit": {"oid": "abc", "statusCheckRollup": null}}]}
        }),
    ] {
        let response = pull_response(no_rollup);
        let fake = FakeGh::replying(&response);
        let comments = pull_comments(&fake.cli(), &repo(), 6, &CancellationToken::new(), None)
            .await
            .unwrap();
        assert!(comments.failed_checks.is_empty());
        assert!(!comments.checks_pending);
        assert!(!comments.truncated);
    }

    let truncated = pull_with_contexts(
        7,
        json!({
            "totalCount": 101,
            "nodes": [
                action_check(1, "a", "CI", "COMPLETED", Some("FAILURE"), "github-actions")
            ]
        }),
    );
    let fake = FakeGh::replying(&truncated);
    let comments = pull_comments(&fake.cli(), &repo(), 7, &CancellationToken::new(), None)
        .await
        .unwrap();
    assert!(comments.truncated);
    assert_eq!(comments.failed_checks.len(), 1);
    assert_eq!(comments.failed_checks[0].name, "a");
}

#[tokio::test]
async fn failed_check_logs_lee_solo_los_cinco_primeros_y_marca_errores_sin_estropear_los_demas() {
    let mut checks = vec![
        FailedCheck {
            id: "check:CI/0".to_owned(),
            name: "0".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(10),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
        FailedCheck {
            id: "check:CI/1".to_owned(),
            name: "1".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(11),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
        FailedCheck {
            id: "status:sin-job".to_owned(),
            name: "sin-job".to_owned(),
            workflow: None,
            job: None,
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
        FailedCheck {
            id: "check:CI/2".to_owned(),
            name: "2".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(12),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
        FailedCheck {
            id: "check:CI/3".to_owned(),
            name: "3".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(13),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
        FailedCheck {
            id: "check:CI/4".to_owned(),
            name: "4".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(14),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
        FailedCheck {
            id: "check:CI/5".to_owned(),
            name: "5".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(15),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
    ];
    let fake = FakeGh::replying("##[error]Falla");
    failed_check_logs(
        &fake.cli(),
        &repo(),
        &mut checks,
        &CancellationToken::new(),
        None,
    )
    .await;
    assert_eq!(fake.calls(), 5);
    for check in &checks[..6] {
        if check.job.is_some() {
            assert_eq!(check.log.as_deref(), Some("Error: Falla"), "{}", check.id);
        } else {
            assert_eq!(check.log, None);
        }
        assert!(!check.log_error);
    }
    assert_eq!(checks[6].log, None);
    assert!(!checks[6].log_error);

    let mut failing = vec![
        FailedCheck {
            id: "check:CI/11".to_owned(),
            name: "11".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(11),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
        FailedCheck {
            id: "check:CI/12".to_owned(),
            name: "12".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(12),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
        FailedCheck {
            id: "check:CI/13".to_owned(),
            name: "13".to_owned(),
            workflow: Some("CI".to_owned()),
            job: Some(13),
            summary: None,
            log: None,
            log_error: false,
            url: String::new(),
        },
    ];
    let behavior = r#"case "$*" in
  *"/jobs/12/logs"*)
    printf '%s\n' 'HTTP 500: error interno' >&2
    exit 1
    ;;
  *)
    printf '%s\n' '##[error]Falla'
    exit 0
    ;;
esac
"#;
    let fake = FakeGh::new(behavior);
    failed_check_logs(
        &fake.cli(),
        &repo(),
        &mut failing,
        &CancellationToken::new(),
        None,
    )
    .await;
    assert_eq!(fake.calls(), 3);
    assert_eq!(failing[0].log.as_deref(), Some("Error: Falla"));
    assert!(!failing[0].log_error);
    assert_eq!(failing[1].log, None);
    assert!(failing[1].log_error);
    assert_eq!(failing[2].log.as_deref(), Some("Error: Falla"));
    assert!(!failing[2].log_error);
}

#[tokio::test]
async fn failed_check_logs_reintenta_con_allow_escape_sequences_solo_cuando_hace_falta() {
    let check = || FailedCheck {
        id: "check:CI/clippy".to_owned(),
        name: "clippy".to_owned(),
        workflow: Some("CI".to_owned()),
        job: Some(7),
        summary: None,
        log: None,
        log_error: false,
        url: String::new(),
    };
    let retry_behavior = r#"case "$*" in
  *"--allow-escape-sequences"*)
    printf '%s\n' '##[error]Falla'
    exit 0
    ;;
  *)
    printf '%s\n' 'the response contains terminal escape sequences; use --allow-escape-sequences' >&2
    exit 1
    ;;
esac
"#;
    let fake = FakeGh::new(retry_behavior);
    let mut checks = vec![check()];
    failed_check_logs(
        &fake.cli(),
        &repo(),
        &mut checks,
        &CancellationToken::new(),
        None,
    )
    .await;
    assert_eq!(fake.calls(), 2);
    assert_eq!(
        fake.args(1),
        [
            "api".to_owned(),
            "--hostname".to_owned(),
            "github.com".to_owned(),
            "repos/O/R/actions/jobs/7/logs".to_owned(),
        ]
    );
    assert_eq!(
        fake.args(2),
        [
            "api".to_owned(),
            "--hostname".to_owned(),
            "github.com".to_owned(),
            "--allow-escape-sequences".to_owned(),
            "repos/O/R/actions/jobs/7/logs".to_owned(),
        ]
    );
    assert_eq!(checks[0].log.as_deref(), Some("Error: Falla"));
    assert!(!checks[0].log_error);

    let old_gh = FakeGh::replying("##[error]Falla");
    let mut checks = vec![check()];
    failed_check_logs(
        &old_gh.cli(),
        &repo(),
        &mut checks,
        &CancellationToken::new(),
        None,
    )
    .await;
    assert_eq!(old_gh.calls(), 1);
    assert_eq!(
        old_gh.args(1),
        [
            "api".to_owned(),
            "--hostname".to_owned(),
            "github.com".to_owned(),
            "repos/O/R/actions/jobs/7/logs".to_owned(),
        ]
    );
    assert_eq!(checks[0].log.as_deref(), Some("Error: Falla"));
    assert!(!checks[0].log_error);
}

#[tokio::test]
async fn failed_check_logs_tolera_salida_cortada_a_mitad_de_caracter_y_de_linea() {
    let log = "\u{feff}2026-12-25T18:32:42.9610130Z ##[group]Run cargo clippy --locked\n2026-12-25T18:32:42.9611450Z shell: /bin/bash -e {0}\n2026-12-25T18:32:42.9611600Z env:\n2026-12-25T18:32:42.9611750Z   CARGO: x\n2026-12-25T18:32:42.9611900Z ##[endgroup]\n2026-12-25T18:32:43.0000000Z error[E0425]: no se encontró\n2026-12-25T18:32:44.0000000Z ##[error]Process completed with exit code 1.\n";
    let behavior = format!("printf '\\342\\202'\n/bin/cat <<'FIN_GH'\n{log}FIN_GH\nexit 0\n");
    let fake = FakeGh::new(&behavior);
    let mut checks = vec![FailedCheck {
        id: "check:CI/clippy".to_owned(),
        name: "clippy".to_owned(),
        workflow: Some("CI".to_owned()),
        job: Some(7),
        summary: None,
        log: None,
        log_error: false,
        url: String::new(),
    }];
    failed_check_logs(
        &fake.cli(),
        &repo(),
        &mut checks,
        &CancellationToken::new(),
        None,
    )
    .await;
    assert!(!checks[0].log_error);
    assert_eq!(
        checks[0].log.as_deref(),
        Some(
            "Run cargo clippy --locked\nerror[E0425]: no se encontró\nError: Process completed with exit code 1."
        )
    );
}

#[tokio::test]
async fn failed_check_logs_cancelado_deja_de_leer_y_no_marca_error() {
    let fake = FakeGh::new("printf '%s\\n' \"$$\" > \"$dir/pid\"\n/bin/sleep 60\n");
    let cli = fake.cli();
    let procs = fake.procs();
    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();
    let procs_clone = procs.clone();
    let cli_clone = cli.clone();
    let repo = repo();
    let handle = tokio::spawn(async move {
        let mut checks = vec![
            FailedCheck {
                id: "check:CI/uno".to_owned(),
                name: "uno".to_owned(),
                workflow: Some("CI".to_owned()),
                job: Some(1),
                summary: None,
                log: None,
                log_error: false,
                url: String::new(),
            },
            FailedCheck {
                id: "check:CI/dos".to_owned(),
                name: "dos".to_owned(),
                workflow: Some("CI".to_owned()),
                job: Some(2),
                summary: None,
                log: None,
                log_error: false,
                url: String::new(),
            },
        ];
        failed_check_logs(
            &cli_clone,
            &repo,
            &mut checks,
            &cancel_clone,
            Some(&procs_clone),
        )
        .await;
        checks
    });
    let pidfile = fake.logs.join("pid");
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read_to_string(&pidfile)
        .map(|text| text.trim().is_empty())
        .unwrap_or(true)
    {
        assert!(Instant::now() < deadline, "el gh falso no arrancó");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    while fs::read_dir(&procs)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(true)
    {
        assert!(
            Instant::now() < deadline,
            "el gh falso no se registró en proc_dir"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let pid = fs::read_to_string(&pidfile).unwrap().trim().to_owned();
    cancel.cancel();
    let checks = tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("la cancelación no terminó")
        .unwrap();
    assert!(checks.iter().all(|check| check.log.is_none()));
    assert!(checks.iter().all(|check| !check.log_error));
    assert_empty_dir(&procs);
    assert_process_dead(&pid).await;
}

#[tokio::test]
async fn create_github_repo_envia_argumentos_exactos_y_da_ok() {
    let fake = FakeGh::new("exit 0\n");
    let cli = fake.cli();
    let procs = fake.procs();
    let tmp = tempdir().unwrap();
    let repo_path = tmp.path().join("repo con espacio");
    let cancel = CancellationToken::new();
    create_github_repo(&cli, &repo_path, "mi_repo-1.0", &cancel, Some(&procs))
        .await
        .unwrap();
    assert_eq!(fake.calls(), 1);
    assert_eq!(
        fake.args(1),
        vec![
            "repo".to_owned(),
            "create".to_owned(),
            "mi_repo-1.0".to_owned(),
            "--private".to_owned(),
            format!("--source={}", repo_path.display()),
            "--remote=origin".to_owned(),
        ]
    );
    assert!(!fake.args(1).iter().any(|arg| arg == "--push"));
    assert_eq!(
        fake.env(1).get("PATH").map(String::as_str),
        cli.search_path.to_str()
    );
    assert_eq!(
        fake.env(1).get("GH_PROMPT_DISABLED").map(String::as_str),
        Some("1")
    );
    fake.assert_clean_workdir(1);
    assert_empty_dir(&procs);

    let cien = "a".repeat(100);
    let fake = FakeGh::new("exit 0\n");
    create_github_repo(
        &fake.cli(),
        &repo_path,
        &cien,
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(fake.args(1)[2], cien);
}

#[tokio::test]
async fn create_github_repo_avisa_de_nombre_ocupado() {
    for text in [
        "repository O/R already exists",
        "GraphQL: Name ALREADY EXISTS on this account",
    ] {
        let fake = FakeGh::failing(text, 1);
        let error = create_github_repo(
            &fake.cli(),
            Path::new("/tmp/repo"),
            "R",
            &CancellationToken::new(),
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(error.reason, GhReason::NameTaken, "{text}");
        assert_eq!(fake.calls(), 1);
    }
}

#[tokio::test]
async fn create_github_repo_sin_sesion_es_auth() {
    let fake = FakeGh::failing(
        "To get started with GitHub CLI, please run:  gh auth login",
        1,
    );
    let error = create_github_repo(
        &fake.cli(),
        Path::new("/tmp/repo"),
        "R",
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(error.reason, GhReason::Auth);
    assert_eq!(fake.calls(), 1);
}

#[tokio::test]
async fn create_github_repo_rechaza_nombre_no_valido_sin_lanzar_gh() {
    let fake = FakeGh::new("exit 0\n");
    let cli = fake.cli();
    let cancel = CancellationToken::new();
    let long = "a".repeat(101);
    for name in [
        "",
        " ",
        "-repo",
        ".repo",
        "a/b",
        "a b",
        "con-ñ",
        long.as_str(),
        "a\nb",
    ] {
        let error = create_github_repo(&cli, Path::new("/tmp/repo"), name, &cancel, None)
            .await
            .unwrap_err();
        assert_eq!(error.reason, GhReason::Other, "{name:?}");
    }
    assert_eq!(fake.calls(), 0);
}
