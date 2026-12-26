use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use harness_workspace::{list_remotes, push_base_if_empty, push_branch, PushReason};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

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

fn test_path() -> OsString {
    let mut dirs = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    for fixed in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs.push(PathBuf::from(fixed));
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| OsString::from("/usr/bin:/bin"))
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

fn commit_file(dir: &Path, name: &str, content: &str, message: &str) -> String {
    fs::write(dir.join(name), content).unwrap();
    git_ok(dir, &["add", "-A"]);
    git_ok(
        dir,
        &["-c", "commit.gpgsign=false", "commit", "-q", "-m", message],
    );
    git_ok(dir, &["rev-parse", "HEAD"]).trim().to_owned()
}

fn init_bare(path: &Path) -> String {
    fs::create_dir_all(path).unwrap();
    git_ok(path, &["init", "-q", "--bare"]);
    path.to_string_lossy().into_owned()
}

fn repo_with_harness_branch(tmp: &Path, branch: &str) -> (PathBuf, String) {
    let repo = tmp.join("repo");
    init_repo(&repo, "main");
    commit_file(&repo, "a.txt", "uno\n", "inicial");
    git_ok(&repo, &["checkout", "-q", "-b", branch]);
    let commit = commit_file(&repo, "a.txt", "dos\n", "rama");
    (repo, commit)
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn process_alive(pid: &str) -> bool {
    Command::new("/bin/kill")
        .arg("-0")
        .arg(pid)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[test]
fn subida_con_remotos_locales_aislada_de_la_configuracion_global() {
    if std::env::var("HARNESS_PUSH_CHILD").is_ok() {
        return;
    }
    let tmp = tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .arg("push_local_child")
        .arg("--exact")
        .arg("--nocapture")
        .env("HARNESS_PUSH_CHILD", "1")
        .env("HOME", tmp.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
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
async fn push_local_child() {
    if std::env::var("HARNESS_PUSH_CHILD").is_err() {
        return;
    }
    subir_y_repetir().await;
    base_vacia_sube_solo_esa_rama().await;
    base_con_ramas_no_sube_nada().await;
    base_remoto_no_listado_o_inexistente().await;
    base_autenticacion_del_remoto().await;
    base_rama_inexistente().await;
    no_forzar_ni_subir_etiquetas().await;
    rechazo_si_el_remoto_tiene_otro_contenido().await;
    subir_a_otra_rama_y_hacerla_avanzar().await;
    rechazo_a_otra_rama_sin_avance_rapido().await;
    hook_que_falla().await;
    remoto_inexistente().await;
    rama_borrada().await;
    cancelacion_a_mitad_de_la_subida().await;
    listar_remotos_y_credenciales().await;
    validacion_sin_ejecutar_push().await;
}

async fn subir_y_repetir() {
    let tmp = tempdir().unwrap();
    let (repo, commit) = repo_with_harness_branch(tmp.path(), "harness/1");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    let config_before = fs::read(repo.join(".git/config")).unwrap();
    let cancel = CancellationToken::new();

    let pushed = push_branch(&repo, "origin", "harness/1", "harness/1", &cancel, None)
        .await
        .unwrap();
    assert_eq!(pushed, commit);
    assert_eq!(
        git_ok(&bare, &["rev-parse", "refs/heads/harness/1"]).trim(),
        commit
    );
    let refs = git_ok(&bare, &["for-each-ref", "--format=%(refname)"]);
    assert_eq!(refs.trim(), "refs/heads/harness/1");
    assert_eq!(fs::read(repo.join(".git/config")).unwrap(), config_before);

    let again = push_branch(&repo, "origin", "harness/1", "harness/1", &cancel, None)
        .await
        .unwrap();
    assert_eq!(again, commit);
    assert_eq!(
        git_ok(
            &bare,
            &["for-each-ref", "--format=%(refname) %(objectname)"]
        )
        .trim(),
        format!("refs/heads/harness/1 {commit}")
    );
}

async fn base_vacia_sube_solo_esa_rama() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    let commit = commit_file(&repo, "a.txt", "uno\n", "inicial");
    git_ok(&repo, &["branch", "otra", "main"]);
    git_ok(&repo, &["tag", "v1", "main"]);
    git_ok(&repo, &["config", "push.followTags", "true"]);
    git_ok(&repo, &["config", "push.default", "matching"]);
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    git_ok(&repo, &["config", "remote.origin.push", "+refs/*:refs/*"]);
    let cancel = CancellationToken::new();

    let pushed = push_base_if_empty(&repo, "origin", "main", &cancel, None)
        .await
        .unwrap();
    assert!(pushed);
    assert_eq!(
        git_ok(
            &bare,
            &["for-each-ref", "--format=%(refname) %(objectname)"]
        )
        .trim(),
        format!("refs/heads/main {commit}")
    );
}

async fn base_con_ramas_no_sube_nada() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    commit_file(&repo, "a.txt", "uno\n", "inicial");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    git_ok(
        &repo,
        &["push", "-q", "origin", "main:refs/heads/existente"],
    );
    let before = git_ok(
        &bare,
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    commit_file(&repo, "a.txt", "dos\n", "avance");
    let cancel = CancellationToken::new();

    let pushed = push_base_if_empty(&repo, "origin", "main", &cancel, None)
        .await
        .unwrap();
    assert!(!pushed);
    let after = git_ok(
        &bare,
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    assert_eq!(after, before);
    assert!(!after.contains("refs/heads/main"));
}

async fn base_remoto_no_listado_o_inexistente() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    commit_file(&repo, "a.txt", "uno\n", "inicial");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    let missing = tmp.path().join("no-existe.git");
    git_ok(&repo, &["remote", "add", "roto", missing.to_str().unwrap()]);
    let cancel = CancellationToken::new();
    for remote in ["", "--algo", "no-existe"] {
        let err = push_base_if_empty(&repo, remote, "main", &cancel, None)
            .await
            .unwrap_err();
        assert_eq!(err.reason, PushReason::Other, "{remote:?}");
    }
    let err = push_base_if_empty(&repo, "roto", "main", &cancel, None)
        .await
        .unwrap_err();
    assert_eq!(err.reason, PushReason::Network);
    assert!(!err.detail.contains("ls-remote"));
    assert_eq!(
        git_ok(&bare, &["for-each-ref", "--format=%(refname)"]).trim(),
        ""
    );
}

async fn base_autenticacion_del_remoto() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    commit_file(&repo, "a.txt", "uno\n", "inicial");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    let real_git = git_bin();
    let wrapper_dir = tmp.path().join("bin");
    fs::create_dir_all(&wrapper_dir).unwrap();
    let wrapper = wrapper_dir.join("git");
    let script = format!(
        "#!/bin/sh\nfor arg in \"$@\"; do\n  if [ \"$arg\" = \"ls-remote\" ]; then\n    printf '%s\\n' \"fatal: Authentication failed for 'https://usuario:token@github.com/O/R.git/'\" >&2\n    exit 1\n  fi\ndone\nexec {} \"$@\"\n",
        shell_quote(&real_git.to_string_lossy())
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let original_path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![wrapper_dir];
    dirs.extend(std::env::split_paths(&original_path));
    std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());
    let err = push_base_if_empty(&repo, "origin", "main", &CancellationToken::new(), None)
        .await
        .unwrap_err();
    std::env::set_var("PATH", original_path);
    assert_eq!(err.reason, PushReason::Auth);
    assert!(!err.detail.contains("usuario"));
    assert!(!err.detail.contains("token"));
    assert!(err.detail.contains("https://github.com/O/R.git/"));
}

async fn base_rama_inexistente() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    commit_file(&repo, "a.txt", "uno\n", "inicial");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    let cancel = CancellationToken::new();
    let err = push_base_if_empty(&repo, "origin", "no-existe", &cancel, None)
        .await
        .unwrap_err();
    assert_eq!(err.reason, PushReason::BranchMissing);
    assert_eq!(
        git_ok(&bare, &["for-each-ref", "--format=%(refname)"]).trim(),
        ""
    );
}

async fn no_forzar_ni_subir_etiquetas() {
    let tmp = tempdir().unwrap();
    let (repo, commit) = repo_with_harness_branch(tmp.path(), "harness/1");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    git_ok(&repo, &["config", "push.followTags", "true"]);
    git_ok(&repo, &["config", "push.default", "matching"]);
    git_ok(&repo, &["config", "remote.origin.push", "+refs/*:refs/*"]);
    git_ok(&repo, &["branch", "otra", "main"]);
    git_ok(&repo, &["tag", "v1", "main"]);
    let cancel = CancellationToken::new();

    push_branch(&repo, "origin", "harness/1", "harness/1", &cancel, None)
        .await
        .unwrap();
    let refs = git_ok(
        &bare,
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    assert_eq!(refs.trim(), format!("refs/heads/harness/1 {commit}"));
    assert!(!refs.contains("v1"));
    assert!(!refs.contains("otra"));
}

async fn rechazo_si_el_remoto_tiene_otro_contenido() {
    let tmp = tempdir().unwrap();
    let (repo, commit_a) = repo_with_harness_branch(tmp.path(), "harness/1");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    let cancel = CancellationToken::new();
    push_branch(&repo, "origin", "harness/1", "harness/1", &cancel, None)
        .await
        .unwrap();
    assert_eq!(
        git_ok(&bare, &["rev-parse", "refs/heads/harness/1"]).trim(),
        commit_a
    );

    let commit_b = commit_file(&repo, "a.txt", "tres\n", "otra");
    let other = tmp.path().join("otro");
    git_ok(
        tmp.path(),
        &["clone", "-q", &bare_url, other.to_str().unwrap()],
    );
    git_ok(&other, &["config", "user.name", "Otra"]);
    git_ok(&other, &["config", "user.email", "otra@example.com"]);
    git_ok(&other, &["config", "commit.gpgsign", "false"]);
    git_ok(&other, &["checkout", "-q", "harness/1"]);
    let commit_c = commit_file(&other, "a.txt", "remoto\n", "remoto");
    git_ok(&other, &["push", "-q", "origin", "harness/1"]);
    assert_eq!(
        git_ok(&bare, &["rev-parse", "refs/heads/harness/1"]).trim(),
        commit_c
    );

    let err = push_branch(&repo, "origin", "harness/1", "harness/1", &cancel, None)
        .await
        .unwrap_err();
    assert_eq!(err.reason, PushReason::Rejected);
    assert!(!err.detail.contains("--porcelain"));
    assert_eq!(
        git_ok(&bare, &["rev-parse", "refs/heads/harness/1"]).trim(),
        commit_c
    );
    assert_eq!(
        git_ok(&repo, &["rev-parse", "refs/heads/harness/1"]).trim(),
        commit_b
    );
}

async fn subir_a_otra_rama_y_hacerla_avanzar() {
    let tmp = tempdir().unwrap();
    let (repo, commit_a) = repo_with_harness_branch(tmp.path(), "harness/1");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    let cancel = CancellationToken::new();

    let pushed = push_branch(&repo, "origin", "harness/1", "harness/otra", &cancel, None)
        .await
        .unwrap();
    assert_eq!(pushed, commit_a);
    assert_eq!(
        git_ok(&bare, &["rev-parse", "refs/heads/harness/otra"]).trim(),
        commit_a
    );
    let missing = run_git(&bare, &["rev-parse", "--verify", "refs/heads/harness/1"]);
    assert!(!missing.status.success());
    let refs = git_ok(&bare, &["for-each-ref", "--format=%(refname)"]);
    assert_eq!(refs.trim(), "refs/heads/harness/otra");

    let commit_b = commit_file(&repo, "a.txt", "tres\n", "avanza");
    let again = push_branch(&repo, "origin", "harness/1", "harness/otra", &cancel, None)
        .await
        .unwrap();
    assert_eq!(again, commit_b);
    assert_eq!(
        git_ok(&bare, &["rev-parse", "refs/heads/harness/otra"]).trim(),
        commit_b
    );
}

async fn rechazo_a_otra_rama_sin_avance_rapido() {
    let tmp = tempdir().unwrap();
    let (repo, commit_a) = repo_with_harness_branch(tmp.path(), "harness/1");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    let cancel = CancellationToken::new();
    push_branch(&repo, "origin", "harness/1", "harness/otra", &cancel, None)
        .await
        .unwrap();
    assert_eq!(
        git_ok(&bare, &["rev-parse", "refs/heads/harness/otra"]).trim(),
        commit_a
    );

    let commit_b = commit_file(&repo, "a.txt", "tres\n", "otra");
    let other = tmp.path().join("otro");
    git_ok(
        tmp.path(),
        &["clone", "-q", &bare_url, other.to_str().unwrap()],
    );
    git_ok(&other, &["config", "user.name", "Otra"]);
    git_ok(&other, &["config", "user.email", "otra@example.com"]);
    git_ok(&other, &["config", "commit.gpgsign", "false"]);
    git_ok(&other, &["checkout", "-q", "harness/otra"]);
    let commit_c = commit_file(&other, "a.txt", "remoto\n", "remoto");
    git_ok(&other, &["push", "-q", "origin", "harness/otra"]);
    assert_eq!(
        git_ok(&bare, &["rev-parse", "refs/heads/harness/otra"]).trim(),
        commit_c
    );

    let err = push_branch(&repo, "origin", "harness/1", "harness/otra", &cancel, None)
        .await
        .unwrap_err();
    assert_eq!(err.reason, PushReason::Rejected);
    assert_eq!(
        git_ok(&bare, &["rev-parse", "refs/heads/harness/otra"]).trim(),
        commit_c
    );
    assert_eq!(
        git_ok(&repo, &["rev-parse", "refs/heads/harness/1"]).trim(),
        commit_b
    );
}

async fn hook_que_falla() {
    let tmp = tempdir().unwrap();
    let (repo, _) = repo_with_harness_branch(tmp.path(), "harness/hook");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    let hook = repo.join(".git/hooks/pre-push");
    fs::write(&hook, "#!/bin/sh\necho 'no paso' >&2\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let cancel = CancellationToken::new();
    let err = push_branch(
        &repo,
        "origin",
        "harness/hook",
        "harness/hook",
        &cancel,
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(err.reason, PushReason::Hook);
    assert_eq!(
        git_ok(&bare, &["for-each-ref", "--format=%(refname)"]).trim(),
        ""
    );
}

async fn remoto_inexistente() {
    let tmp = tempdir().unwrap();
    let (repo, _) = repo_with_harness_branch(tmp.path(), "harness/1");
    let missing = tmp.path().join("no-existe.git");
    git_ok(&repo, &["remote", "add", "roto", missing.to_str().unwrap()]);
    let cancel = CancellationToken::new();
    let err = push_branch(&repo, "roto", "harness/1", "harness/1", &cancel, None)
        .await
        .unwrap_err();
    assert_eq!(err.reason, PushReason::Network);
    assert!(!err.detail.contains("push --porcelain"));
}

async fn rama_borrada() {
    let tmp = tempdir().unwrap();
    let (repo, _) = repo_with_harness_branch(tmp.path(), "harness/borrada");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    git_ok(&repo, &["checkout", "-q", "main"]);
    git_ok(&repo, &["branch", "-D", "harness/borrada"]);
    let cancel = CancellationToken::new();
    let err = push_branch(
        &repo,
        "origin",
        "harness/borrada",
        "harness/borrada",
        &cancel,
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(err.reason, PushReason::BranchMissing);
    assert_eq!(
        git_ok(&bare, &["for-each-ref", "--format=%(refname)"]).trim(),
        ""
    );
}

async fn cancelacion_a_mitad_de_la_subida() {
    let tmp = tempdir().unwrap();
    let (repo, _) = repo_with_harness_branch(tmp.path(), "harness/cancel");
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);
    let marker = tmp.path().join("pid");
    let hook = repo.join(".git/hooks/pre-push");
    fs::write(
        &hook,
        format!(
            "#!/bin/sh\necho $$ > {}\nsleep 60\n",
            shell_quote(&marker.to_string_lossy())
        ),
    )
    .unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let procs = tmp.path().join("procs");
    fs::create_dir_all(&procs).unwrap();
    let cancel = CancellationToken::new();
    let repo_clone = repo.clone();
    let procs_clone = procs.clone();
    let cancel_clone = cancel.clone();
    let handle = tokio::spawn(async move {
        push_branch(
            &repo_clone,
            "origin",
            "harness/cancel",
            "harness/cancel",
            &cancel_clone,
            Some(&procs_clone),
        )
        .await
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read_to_string(&marker)
        .map(|text| text.trim().is_empty())
        .unwrap_or(true)
    {
        assert!(Instant::now() < deadline, "el hook no arrancó");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let pid = fs::read_to_string(&marker).unwrap().trim().to_owned();
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("la subida no terminó al cancelar")
        .unwrap();
    let err = result.unwrap_err();
    assert_eq!(err.reason, PushReason::Cancelled);
    let remaining: Vec<_> = fs::read_dir(&procs)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(remaining.is_empty(), "proc_dir quedó con {remaining:?}");
    let mut alive = process_alive(&pid);
    for _ in 0..50 {
        if !alive {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        alive = process_alive(&pid);
    }
    assert!(!alive, "el proceso del hook {pid} sigue vivo");
}

async fn listar_remotos_y_credenciales() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    commit_file(&repo, "a.txt", "uno\n", "inicial");
    git_ok(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://usuario:token@github.com/O/R.git",
        ],
    );
    git_ok(
        &repo,
        &[
            "remote",
            "add",
            "zeta",
            tmp.path().join("z.git").to_str().unwrap(),
        ],
    );
    git_ok(
        &repo,
        &[
            "remote",
            "add",
            "alfa",
            "https://otro:clave@gitlab.com/G/R.git",
        ],
    );
    git_ok(
        &repo,
        &["remote", "add", "beta", "git@github.com:O/SSH.git"],
    );
    let remotes = list_remotes(&repo).await;
    let names: Vec<&str> = remotes.iter().map(|remote| remote.name.as_str()).collect();
    assert_eq!(names, ["origin", "alfa", "beta", "zeta"]);
    assert_eq!(remotes[0].url, "https://github.com/O/R.git");
    assert_eq!(remotes[1].url, "https://gitlab.com/G/R.git");
    assert_eq!(remotes[2].url, "git@github.com:O/SSH.git");
    for remote in &remotes {
        assert!(!remote.url.contains("usuario"));
        assert!(!remote.url.contains("token"));
        assert!(!remote.url.contains("clave"));
    }
    let json = serde_json::to_value(&remotes[0]).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"name": "origin", "url": "https://github.com/O/R.git"})
    );
}

async fn validacion_sin_ejecutar_push() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    commit_file(&repo, "a.txt", "uno\n", "inicial");
    git_ok(&repo, &["branch", "harness/1", "main"]);
    let bare = tmp.path().join("remoto.git");
    let bare_url = init_bare(&bare);
    git_ok(&repo, &["remote", "add", "origin", &bare_url]);

    let real_git = git_bin();
    let wrapper_dir = tmp.path().join("bin");
    fs::create_dir_all(&wrapper_dir).unwrap();
    let log = tmp.path().join("git.log");
    let wrapper = wrapper_dir.join("git");
    let script = format!(
        "#!/bin/sh\n{{\n  printf '@@@\\n'\n  for arg in \"$@\"; do printf '%s\\n' \"$arg\"; done\n}} >> {}\nfor arg in \"$@\"; do\n  if [ \"$arg\" = \"push\" ]; then\n    printf '%s\\n' \"fatal: Authentication failed for 'https://usuario:token@github.com/O/R.git/'\" >&2\n    exit 1\n  fi\ndone\nexec {} \"$@\"\n",
        shell_quote(&log.to_string_lossy()),
        shell_quote(&real_git.to_string_lossy())
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let original_path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![wrapper_dir];
    dirs.extend(std::env::split_paths(&original_path));
    let new_path = std::env::join_paths(dirs).unwrap();
    std::env::set_var("PATH", &new_path);

    let cancel = CancellationToken::new();
    let err = push_branch(&repo, "no-existe", "harness/1", "harness/1", &cancel, None)
        .await
        .unwrap_err();
    assert_eq!(err.reason, PushReason::Other);
    let err = push_branch(&repo, "--algo", "harness/1", "harness/1", &cancel, None)
        .await
        .unwrap_err();
    assert_eq!(err.reason, PushReason::Other);
    let err = push_branch(&repo, "origin", "main", "harness/1", &cancel, None)
        .await
        .unwrap_err();
    assert_eq!(err.reason, PushReason::Other);
    let log_before = fs::read_to_string(&log).unwrap_or_default();
    for target in [
        "main",
        "harness/",
        "harness/con espacio",
        "harness/con\nsalto",
        "harness/a..b",
        "harness/a:b",
        "harness/a~b",
        "harness/a^b",
        "harness/a?b",
        "harness/a*b",
        "harness/a[b",
        "harness/a\\b",
        "harness/a@{b",
        "harness/acaba/",
        "harness/acaba.",
        "harness/acaba.lock",
    ] {
        let err = push_branch(&repo, "origin", "harness/1", target, &cancel, None)
            .await
            .unwrap_err();
        assert_eq!(err.reason, PushReason::Other, "{target:?}");
    }
    for branch in [
        "",
        "main con espacio",
        "main\nsalto",
        "main..x",
        "main:x",
        "main~x",
        "main^x",
        "main?x",
        "main*x",
        "main[x",
        "main\\x",
        "main@{x",
        "main//x",
        "main/",
        "main.",
        "main.lock",
        "-main",
        ".main",
        "/main",
    ] {
        let err = push_base_if_empty(&repo, "origin", branch, &cancel, None)
            .await
            .unwrap_err();
        assert_eq!(err.reason, PushReason::Other, "{branch:?}");
    }
    assert_eq!(fs::read_to_string(&log).unwrap_or_default(), log_before);
    let push_blocks = |text: &str| {
        text.split("@@@\n")
            .filter(|block| !block.trim().is_empty())
            .filter(|block| block.lines().any(|line| line == "push"))
            .count()
    };
    assert_eq!(push_blocks(&log_before), 0, "{log_before}");

    let err = push_branch(&repo, "origin", "harness/1", "harness/1", &cancel, None)
        .await
        .unwrap_err();
    assert_eq!(err.reason, PushReason::Auth);
    assert!(!err.detail.contains("usuario"));
    assert!(!err.detail.contains("token"));
    assert!(!err.detail.contains("--porcelain"));
    assert!(err.detail.contains("https://github.com/O/R.git/"));
    let log_after = fs::read_to_string(&log).unwrap();
    assert_eq!(push_blocks(&log_after), 1, "{log_after}");
    std::env::set_var("PATH", original_path);
}
