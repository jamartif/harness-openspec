use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use harness_workspace::{
    create_pull, find_pull, github_repo, GhCli, GhReason, GitHubRepo, NewPull, PullChecks,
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
if [ -f "$counter" ]; then
  n=$(/bin/cat "$counter")
  n=$((n + 1))
else
  n=1
fi
printf '%s' "$n" > "$counter"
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
