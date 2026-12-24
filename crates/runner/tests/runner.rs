use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command as StdCommand, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use harness_runner::{filtered_env, kill_leftovers, run, run_until, Ending, ProcessSpec};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

fn base_spec(program: &str, args: Vec<OsString>, cwd: &Path) -> ProcessSpec {
    ProcessSpec {
        program: PathBuf::from(program),
        args,
        cwd: cwd.to_path_buf(),
        env: vec![(
            OsString::from("PATH"),
            OsString::from("/usr/bin:/bin:/usr/sbin:/sbin"),
        )],
        stdin: None,
        timeout: Duration::from_secs(5),
        max_output_bytes: 1024 * 1024,
        proc_dir: None,
    }
}

fn shell(script: &str, cwd: &Path, args: &[&str]) -> ProcessSpec {
    let mut argv = vec![
        OsString::from("-c"),
        OsString::from(script),
        OsString::from("sh"),
    ];
    argv.extend(args.iter().map(OsString::from));
    base_spec("/bin/sh", argv, cwd)
}

fn sh(script: &str, cwd: &Path) -> ProcessSpec {
    shell(script, cwd, &[])
}

fn process_exists(pid: i32) -> bool {
    // SAFETY: `kill(pid, 0)` solo consulta la existencia del proceso; no accede a memoria.
    unsafe { libc::kill(pid, 0) == 0 }
}

async fn wait_for_pid_file(path: &Path) -> i32 {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(pid) = text.trim().parse::<i32>() {
                return pid;
            }
        }
        assert!(
            Instant::now() < deadline,
            "no apareció el PID en {}",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn wait_for_pid_file_blocking(path: &Path) -> i32 {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(pid) = text.trim().parse::<i32>() {
                return pid;
            }
        }
        assert!(
            Instant::now() < deadline,
            "no apareció el PID en {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

async fn wait_pid_gone(pid: i32) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while process_exists(pid) {
        assert!(Instant::now() < deadline, "el proceso {pid} sigue vivo");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn wait_pid_gone_blocking(pid: i32) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while process_exists(pid) {
        assert!(Instant::now() < deadline, "el proceso {pid} sigue vivo");
        std::thread::sleep(Duration::from_millis(10));
    }
}

struct KillPidOnDrop {
    pid: i32,
}

impl KillPidOnDrop {
    fn new(pid: i32) -> Self {
        Self { pid }
    }
}

impl Drop for KillPidOnDrop {
    fn drop(&mut self) {
        if self.pid > 1 {
            // SAFETY: `kill` con SIGKILL solo envía una señal al proceso indicado; no toca memoria.
            unsafe {
                libc::kill(self.pid, libc::SIGKILL);
            }
            let deadline = Instant::now() + Duration::from_secs(1);
            while process_exists(self.pid) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

struct OwnedGroup {
    child: Option<Child>,
    pgid: i32,
}

impl OwnedGroup {
    fn spawn(script: &str, cwd: &Path, args: &[&str]) -> Self {
        let mut command = StdCommand::new("/bin/sh");
        command
            .arg("-c")
            .arg(script)
            .arg("sh")
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let child = command.spawn().expect("lanzar grupo de prueba");
        let pgid = child.id() as i32;
        Self {
            child: Some(child),
            pgid,
        }
    }

    fn wait(&mut self) -> ExitStatus {
        let mut child = self.child.take().expect("proceso ya recogido");
        child.wait().expect("esperar proceso")
    }

    fn kill_and_wait(&mut self) {
        if let Some(mut child) = self.child.take() {
            if self.pgid > 1 {
                // SAFETY: `killpg` solo envía una señal al grupo creado por este test; no toca memoria.
                unsafe {
                    libc::killpg(self.pgid, libc::SIGKILL);
                }
            }
            let _ = child.wait();
        }
    }
}

impl Drop for OwnedGroup {
    fn drop(&mut self) {
        self.kill_and_wait();
    }
}

fn current_lstart(pid: i32) -> String {
    let output = StdCommand::new("ps")
        .env("LC_ALL", "C")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .output()
        .expect("ejecutar ps");
    assert!(output.status.success(), "ps no encontró el proceso {pid}");
    String::from_utf8(output.stdout)
        .expect("ps devuelve UTF-8")
        .trim()
        .to_string()
}

fn write_record(procs: &Path, pgid: i32, started_at: &str) {
    let content = format!(r#"{{"pgid":{pgid},"startedAt":"{started_at}"}}"#);
    fs::write(procs.join(format!("{pgid}.json")), content).expect("escribir registro");
}

#[tokio::test]
async fn exit_code_and_streams() {
    let dir = tempdir().unwrap();
    let out = run(
        sh("printf out; printf err >&2; exit 7", dir.path()),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(out.ending, Ending::Exited(Some(7)));
    assert_eq!(out.stdout, b"out");
    assert_eq!(out.stderr, b"err");
    assert!(!out.truncated);
    assert!(out.duration > Duration::ZERO);

    let out = run(sh("kill -KILL $$", dir.path()), &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out.ending, Ending::Exited(None));
}

#[tokio::test]
async fn env_is_cleared_and_only_receives_given_variables() {
    let dir = tempdir().unwrap();
    let mut spec = sh(r#"printf '%s|%s' "${SOLO-pon}" "${HOME-pon}""#, dir.path());
    spec.env = vec![(OsString::from("SOLO"), OsString::from("si"))];
    let out = run(spec, &CancellationToken::new()).await.unwrap();
    assert_eq!(out.ending, Ending::Exited(Some(0)));
    assert_eq!(out.stdout, b"si|pon");
}

#[tokio::test]
async fn stdin_is_sent_to_cat() {
    let dir = tempdir().unwrap();
    let mut spec = base_spec("/bin/cat", Vec::new(), dir.path());
    spec.stdin = Some(b"hola\nmundo".to_vec());
    let out = run(spec, &CancellationToken::new()).await.unwrap();
    assert_eq!(out.ending, Ending::Exited(Some(0)));
    assert_eq!(out.stdout, b"hola\nmundo");
    assert!(out.stderr.is_empty());
}

#[tokio::test]
async fn broken_stdin_pipe_is_not_an_error() {
    let dir = tempdir().unwrap();
    let mut spec = sh("exit 0", dir.path());
    spec.stdin = Some(vec![b'x'; 1024 * 1024]);
    let out = run(spec, &CancellationToken::new()).await.unwrap();
    assert_eq!(out.ending, Ending::Exited(Some(0)));
}

#[tokio::test]
async fn stdin_write_does_not_block_timeout() {
    let dir = tempdir().unwrap();
    let pidfile = dir.path().join("pid");
    let pid_arg = pidfile.to_str().unwrap();
    let script = r#"echo $$ > "$1"; exec /bin/sleep 5"#;
    let mut spec = shell(script, dir.path(), &[pid_arg]);
    spec.stdin = Some(vec![b'z'; 4 * 1024 * 1024]);
    spec.timeout = Duration::from_millis(150);

    let started = Instant::now();
    let out = run(spec, &CancellationToken::new()).await.unwrap();
    assert_eq!(out.ending, Ending::TimedOut);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "el límite tardó {:?}",
        started.elapsed()
    );
    let pid = wait_for_pid_file(&pidfile).await;
    wait_pid_gone(pid).await;
}

#[tokio::test]
async fn timeout_kills_the_process_group() {
    let dir = tempdir().unwrap();
    let pidfile = dir.path().join("pid");
    let pid_arg = pidfile.to_str().unwrap();
    let script = r#"echo $$ > "$1"; exec /bin/sleep 5"#;
    let mut spec = shell(script, dir.path(), &[pid_arg]);
    spec.timeout = Duration::from_millis(150);

    let out = run(spec, &CancellationToken::new()).await.unwrap();
    assert_eq!(out.ending, Ending::TimedOut);
    assert!(out.duration >= Duration::from_millis(100));
    assert!(out.duration < Duration::from_secs(2));
    let pid = wait_for_pid_file(&pidfile).await;
    wait_pid_gone(pid).await;
}

#[tokio::test]
async fn pre_cancelled_token_does_not_launch() {
    let dir = tempdir().unwrap();
    let marker = dir.path().join("marker");
    let marker_arg = marker.to_str().unwrap();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let spec = shell(r#"echo lanzado > "$1""#, dir.path(), &[marker_arg]);
    let out = run(spec, &cancel).await.unwrap();
    assert_eq!(out.ending, Ending::Cancelled);
    assert!(out.stdout.is_empty());
    assert!(out.stderr.is_empty());
    assert!(!marker.exists());
}

#[tokio::test]
async fn cancellation_kills_group_and_does_not_block_on_stdin() {
    let dir = tempdir().unwrap();
    let pidfile = dir.path().join("pid");
    let pid_arg = pidfile.to_str().unwrap();
    let script = r#"echo $$ > "$1"; exec /bin/sleep 5"#;
    let mut spec = shell(script, dir.path(), &[pid_arg]);
    spec.stdin = Some(vec![b'z'; 4 * 1024 * 1024]);

    let cancel = CancellationToken::new();
    let cancel_task = {
        let cancel = cancel.clone();
        let pidfile = pidfile.clone();
        tokio::spawn(async move {
            wait_for_pid_file(&pidfile).await;
            cancel.cancel();
        })
    };
    let started = Instant::now();
    let out = run(spec, &cancel).await.unwrap();
    cancel_task.await.unwrap();
    assert_eq!(out.ending, Ending::Cancelled);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "la cancelación tardó {:?}",
        started.elapsed()
    );
    let pid = wait_for_pid_file(&pidfile).await;
    wait_pid_gone(pid).await;
}

#[tokio::test]
async fn background_process_holding_stdout_is_killed() {
    let dir = tempdir().unwrap();
    let main_pid = dir.path().join("main.pid");
    let child_pid = dir.path().join("child.pid");
    let main_arg = main_pid.to_str().unwrap();
    let child_arg = child_pid.to_str().unwrap();
    let script = r#"echo $$ > "$1"; /bin/sleep 30 & echo $! > "$2"; echo listo; exit 0"#;
    let spec = shell(script, dir.path(), &[main_arg, child_arg]);

    let started = Instant::now();
    let out = run(spec, &CancellationToken::new()).await.unwrap();
    assert_eq!(out.ending, Ending::Exited(Some(0)));
    assert_eq!(out.stdout, b"listo\n");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "esperó al proceso en segundo plano: {:?}",
        started.elapsed()
    );
    let main = wait_for_pid_file(&main_pid).await;
    let child = wait_for_pid_file(&child_pid).await;
    wait_pid_gone(main).await;
    wait_pid_gone(child).await;
}

#[tokio::test]
async fn readers_keep_what_was_read_when_output_stays_open() {
    let dir = tempdir().unwrap();
    let pidfile = dir.path().join("bg.pid");
    let pid_arg = pidfile.to_str().unwrap();
    let script = r#"set -m; /bin/sleep 30 & echo $! > "$1"; echo listo; exit 0"#;
    let mut spec = shell(script, dir.path(), &[pid_arg]);
    spec.timeout = Duration::from_secs(5);

    let started = Instant::now();
    let out = run(spec, &CancellationToken::new()).await.unwrap();
    let pid = wait_for_pid_file(&pidfile).await;
    let _cleanup = KillPidOnDrop::new(pid);

    assert_eq!(out.ending, Ending::Exited(Some(0)));
    assert_eq!(out.stdout, b"listo\n");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "los lectores esperaron {:?}",
        started.elapsed()
    );
    assert!(out.duration >= Duration::from_millis(800));
}

#[tokio::test]
async fn abandoning_the_future_kills_the_group() {
    let dir = tempdir().unwrap();
    let pidfile = dir.path().join("pid");
    let pid_arg = pidfile.to_str().unwrap();
    let script = r#"echo $$ > "$1"; exec /bin/sleep 30"#;
    let spec = shell(script, dir.path(), &[pid_arg]);

    let handle = tokio::spawn(async move {
        let token = CancellationToken::new();
        run(spec, &token).await
    });
    let pid = wait_for_pid_file(&pidfile).await;
    handle.abort();
    assert!(handle.await.unwrap_err().is_cancelled());
    wait_pid_gone(pid).await;
}

#[tokio::test]
async fn cancel_at_finish_repeatedly() {
    let dir = tempdir().unwrap();
    for _ in 0..50 {
        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        let cancel_task = tokio::spawn(async move {
            tokio::task::yield_now().await;
            c2.cancel();
        });
        let spec = sh("exit 0", dir.path());
        let out = tokio::time::timeout(Duration::from_secs(2), run(spec, &cancel))
            .await
            .expect("no debe colgarse")
            .expect("no debe fallar");
        cancel_task.await.unwrap();
        assert!(matches!(
            out.ending,
            Ending::Exited(Some(0)) | Ending::Cancelled
        ));
    }
}

#[tokio::test]
async fn output_keeps_the_tail_of_each_stream() {
    let dir = tempdir().unwrap();
    let mut spec = sh(
        "printf 0123456789ABCDEF; printf abcdefghijklmnop >&2",
        dir.path(),
    );
    spec.max_output_bytes = 10;
    let out = run(spec, &CancellationToken::new()).await.unwrap();
    assert_eq!(out.ending, Ending::Exited(Some(0)));
    assert_eq!(out.stdout, b"6789ABCDEF");
    assert_eq!(out.stderr, b"ghijklmnop");
    assert!(out.truncated);

    let mut spec = sh("printf 0123456789", dir.path());
    spec.max_output_bytes = 10;
    let out = run(spec, &CancellationToken::new()).await.unwrap();
    assert_eq!(out.stdout, b"0123456789");
    assert!(!out.truncated);

    let mut payload = vec![b'a'; 20_000];
    payload.extend_from_slice(b"final-diez");
    let expected = payload[payload.len() - 16..].to_vec();
    let mut spec = base_spec("/bin/cat", Vec::new(), dir.path());
    spec.stdin = Some(payload);
    spec.max_output_bytes = 16;
    let out = run(spec, &CancellationToken::new()).await.unwrap();
    assert_eq!(out.ending, Ending::Exited(Some(0)));
    assert_eq!(out.stdout, expected);
    assert!(out.truncated);
}

#[tokio::test]
async fn proc_record_exists_while_running_and_is_removed() {
    let dir = tempdir().unwrap();
    let pidfile = dir.path().join("pid");
    let procs = dir.path().join("procs");
    let pid_arg = pidfile.to_str().unwrap();
    let script = r#"echo $$ > "$1"; /bin/sleep 0.3"#;
    let mut spec = shell(script, dir.path(), &[pid_arg]);
    spec.proc_dir = Some(procs.clone());

    let handle = tokio::spawn(async move {
        let token = CancellationToken::new();
        run(spec, &token).await
    });
    let pid = wait_for_pid_file(&pidfile).await;
    let record_path = procs.join(format!("{pid}.json"));
    let deadline = Instant::now() + Duration::from_secs(2);
    while !record_path.exists() {
        assert!(Instant::now() < deadline, "no apareció el registro");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let content = fs::read_to_string(&record_path).unwrap();
    let value: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(value["pgid"], pid);
    let started_at = value["startedAt"].as_str().unwrap();
    assert!(!started_at.trim().is_empty());
    assert_eq!(started_at, current_lstart(pid));

    let out = handle.await.unwrap().unwrap();
    assert_eq!(out.ending, Ending::Exited(Some(0)));
    assert!(!record_path.exists());
    assert!(fs::read_dir(&procs).unwrap().next().is_none());
}

#[test]
fn kill_leftovers_kills_live_group_and_removes_record() {
    let dir = tempdir().unwrap();
    let procs = dir.path().join("procs");
    fs::create_dir_all(&procs).unwrap();
    let pidfile = dir.path().join("pid");
    let pid_arg = pidfile.to_str().unwrap();
    let script = r#"echo $$ > "$1"; exec /bin/sleep 30"#;
    let mut group = OwnedGroup::spawn(script, dir.path(), &[pid_arg]);
    let pid = wait_for_pid_file_blocking(&pidfile);
    assert_eq!(pid, group.pgid);
    let started_at = current_lstart(pid);
    write_record(&procs, pid, &started_at);

    let killed = kill_leftovers(&procs).unwrap();
    assert_eq!(killed, 1);
    assert!(fs::read_dir(&procs).unwrap().next().is_none());
    let status = group.wait();
    assert!(!status.success());
    wait_pid_gone_blocking(pid);
}

#[test]
fn kill_leftovers_ignores_already_finished_group() {
    let dir = tempdir().unwrap();
    let procs = dir.path().join("procs");
    fs::create_dir_all(&procs).unwrap();
    let pidfile = dir.path().join("pid");
    let pid_arg = pidfile.to_str().unwrap();
    let mut group = OwnedGroup::spawn(r#"echo $$ > "$1""#, dir.path(), &[pid_arg]);
    let pid = wait_for_pid_file_blocking(&pidfile);
    let status = group.wait();
    assert!(status.success());
    assert!(!process_exists(pid));
    write_record(&procs, pid, "Thu Jan  1 00:00:00 1970");

    let killed = kill_leftovers(&procs).unwrap();
    assert_eq!(killed, 0);
    assert!(fs::read_dir(&procs).unwrap().next().is_none());
}

#[test]
fn kill_leftovers_does_not_kill_group_with_another_start_time() {
    let dir = tempdir().unwrap();
    let procs = dir.path().join("procs");
    fs::create_dir_all(&procs).unwrap();
    let pidfile = dir.path().join("pid");
    let pid_arg = pidfile.to_str().unwrap();
    let script = r#"echo $$ > "$1"; exec /bin/sleep 30"#;
    let mut group = OwnedGroup::spawn(script, dir.path(), &[pid_arg]);
    let pid = wait_for_pid_file_blocking(&pidfile);
    assert_eq!(pid, group.pgid);
    write_record(&procs, pid, "Thu Jan  1 00:00:00 1970");

    let killed = kill_leftovers(&procs).unwrap();
    assert_eq!(killed, 0);
    assert!(fs::read_dir(&procs).unwrap().next().is_none());
    assert!(process_exists(pid));
    group.kill_and_wait();
    wait_pid_gone_blocking(pid);
}

#[test]
fn kill_leftovers_discards_invalid_files_without_killing() {
    let dir = tempdir().unwrap();
    let procs = dir.path();
    fs::write(procs.join("malo.json"), "no es json").unwrap();
    fs::write(procs.join("cero.json"), r#"{"pgid":0,"startedAt":"x"}"#).unwrap();
    fs::write(procs.join("uno.json"), r#"{"pgid":1,"startedAt":"x"}"#).unwrap();
    fs::write(procs.join("neg.json"), r#"{"pgid":-4,"startedAt":"x"}"#).unwrap();
    let unreadable = procs.join("ilegible.json");
    fs::write(&unreadable, r#"{"pgid":999999,"startedAt":"x"}"#).unwrap();
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();

    let killed = kill_leftovers(procs).unwrap();
    assert_eq!(killed, 0);
    assert!(fs::read_dir(procs).unwrap().next().is_none());
    assert_eq!(kill_leftovers(&procs.join("no-existe")).unwrap(), 0);
}

#[test]
fn filtered_env_keeps_allowlist_and_hides_secrets() {
    let allowed_name = "LC_HARNESS_ALLOWED";
    let denied_names = [
        "LC_HARNESS_TOKEN",
        "LC_HARNESS_SECRET",
        "LC_HARNESS_PASSWORD",
        "LC_HARNESS_PASSWD",
        "LC_HARNESS_API_KEY",
    ];
    std::env::set_var(allowed_name, "1");
    for name in denied_names {
        std::env::set_var(name, "secreto");
    }

    let search = OsStr::new("/opt/prueba/bin:/bin");
    let env = filtered_env(search);
    let map: HashMap<OsString, OsString> = env.iter().cloned().collect();

    assert_eq!(
        map.get(OsStr::new("PATH")),
        Some(&OsString::from("/opt/prueba/bin:/bin"))
    );
    assert_eq!(
        map.get(OsStr::new(allowed_name)),
        Some(&OsString::from("1"))
    );
    assert_eq!(
        env.iter()
            .filter(|(key, _)| key == OsStr::new("PATH"))
            .count(),
        1
    );
    for name in denied_names {
        assert!(!map.contains_key(OsStr::new(name)), "se filtró {name}");
    }

    const ALLOWED: &[&str] = &[
        "PATH",
        "HOME",
        "USER",
        "LOGNAME",
        "LANG",
        "TMPDIR",
        "SHELL",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
        "CLAUDE_CONFIG_DIR",
        "CARGO_HOME",
        "RUSTUP_HOME",
    ];
    const DENIED: &[&str] = &["TOKEN", "SECRET", "PASSWORD", "PASSWD", "API_KEY"];
    for (key, _) in &env {
        let name = key.to_str().unwrap();
        assert!(
            ALLOWED.contains(&name) || name.starts_with("LC_"),
            "variable no permitida: {name}"
        );
        let upper = name.to_ascii_uppercase();
        assert!(
            !DENIED.iter().any(|part| upper.contains(part)),
            "variable con secreto: {name}"
        );
    }

    std::env::remove_var(allowed_name);
    for name in denied_names {
        std::env::remove_var(name);
    }
}

#[tokio::test]
async fn run_until_mantiene_abierta_la_entrada() {
    let dir = tempdir().unwrap();
    let script = "read linea\nprintf '%s\n' \"$linea\"\n/bin/cat > /dev/null\nexit 0";
    let mut spec = sh(script, dir.path());
    spec.stdin = Some(b"hola\n".to_vec());
    spec.timeout = Duration::from_millis(250);
    let out = run_until(spec, &CancellationToken::new(), |_| false)
        .await
        .unwrap();
    assert_eq!(out.ending, Ending::TimedOut);
    assert_eq!(out.stdout, b"hola\n");
}

#[tokio::test]
async fn run_until_reconoce_solo_lineas_completas_aunque_lleguen_por_trozos() {
    let dir = tempdir().unwrap();
    let script = "printf '{\"id\":2'\n/bin/sleep 0.2\nprintf ',\"result\":{}}\\n'\n/bin/sleep 30";
    let mut spec = sh(script, dir.path());
    spec.timeout = Duration::from_secs(5);
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen_closure = std::sync::Arc::clone(&seen);
    let started = Instant::now();
    let out = run_until(spec, &CancellationToken::new(), move |line| {
        let text = String::from_utf8_lossy(line).into_owned();
        seen_closure.lock().unwrap().push(text.clone());
        serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|value| {
                (value.get("id").and_then(|id| id.as_i64()) == Some(2)
                    && value.get("result").is_some())
                .then_some(())
            })
            .is_some()
    })
    .await
    .unwrap();
    assert_eq!(out.ending, Ending::Stopped);
    assert_eq!(out.stdout, b"{\"id\":2,\"result\":{}}\n");
    assert_eq!(
        *seen.lock().unwrap(),
        vec!["{\"id\":2,\"result\":{}}".to_owned()]
    );
    assert!(started.elapsed() >= Duration::from_millis(150));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn run_until_no_considera_completa_una_linea_sin_salto() {
    let dir = tempdir().unwrap();
    let mut spec = sh("printf listo\n/bin/sleep 30", dir.path());
    spec.timeout = Duration::from_millis(250);
    let out = run_until(spec, &CancellationToken::new(), |line| line == b"listo")
        .await
        .unwrap();
    assert_eq!(out.ending, Ending::TimedOut);
}

#[tokio::test]
async fn run_until_devuelve_exited_si_el_proceso_termina_antes_de_done() {
    let dir = tempdir().unwrap();
    let spec = sh("printf 'linea\\n'\nexit 0", dir.path());
    let out = run_until(spec, &CancellationToken::new(), |_| false)
        .await
        .unwrap();
    assert_eq!(out.ending, Ending::Exited(Some(0)));
    assert_eq!(out.stdout, b"linea\n");
}

#[tokio::test]
async fn run_until_detiene_el_grupo_entero_al_cumplirse_done() {
    let dir = tempdir().unwrap();
    let main_pid = dir.path().join("main.pid");
    let child_pid = dir.path().join("child.pid");
    let main_arg = main_pid.to_str().unwrap();
    let child_arg = child_pid.to_str().unwrap();
    let script =
        r#"echo $$ > "$1"; /bin/sleep 30 & echo $! > "$2"; printf 'listo\n'; /bin/sleep 30"#;
    let spec = shell(script, dir.path(), &[main_arg, child_arg]);
    let started = Instant::now();
    let out = run_until(spec, &CancellationToken::new(), |line| line == b"listo")
        .await
        .unwrap();
    assert_eq!(out.ending, Ending::Stopped);
    assert_eq!(out.stdout, b"listo\n");
    assert!(started.elapsed() < Duration::from_secs(2));
    let main = wait_for_pid_file(&main_pid).await;
    let child = wait_for_pid_file(&child_pid).await;
    wait_pid_gone(main).await;
    wait_pid_gone(child).await;
}

#[tokio::test]
async fn run_until_respeta_tiempo_limite_y_cancelacion() {
    let dir = tempdir().unwrap();
    let mut spec = sh("exec /bin/sleep 5", dir.path());
    spec.timeout = Duration::from_millis(150);
    let out = run_until(spec, &CancellationToken::new(), |_| false)
        .await
        .unwrap();
    assert_eq!(out.ending, Ending::TimedOut);

    let pidfile = dir.path().join("pid");
    let pid_arg = pidfile.to_str().unwrap();
    let mut spec = shell(
        "echo $$ > \"$1\"; exec /bin/sleep 5",
        dir.path(),
        &[pid_arg],
    );
    let cancel = CancellationToken::new();
    let cancel_task = {
        let cancel = cancel.clone();
        let pidfile = pidfile.clone();
        tokio::spawn(async move {
            wait_for_pid_file(&pidfile).await;
            cancel.cancel();
        })
    };
    let started = Instant::now();
    let out = run_until(spec, &cancel, |_| false).await.unwrap();
    cancel_task.await.unwrap();
    assert_eq!(out.ending, Ending::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(2));
    let pid = wait_for_pid_file(&pidfile).await;
    wait_pid_gone(pid).await;

    spec = sh("exec /bin/sleep 5", dir.path());
    let cancel = CancellationToken::new();
    cancel.cancel();
    let out = run_until(spec, &cancel, |_| false).await.unwrap();
    assert_eq!(out.ending, Ending::Cancelled);
}

#[tokio::test]
async fn run_until_respeta_los_limites_con_una_salida_continua() {
    let dir = tempdir().unwrap();
    let mut spec = sh("exec /usr/bin/yes", dir.path());
    spec.timeout = Duration::from_millis(200);
    let started = Instant::now();
    let out = run_until(spec, &CancellationToken::new(), |_| false)
        .await
        .unwrap();
    assert_eq!(out.ending, Ending::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(3));

    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let out = run_until(sh("exec /usr/bin/yes", dir.path()), &cancel, |_| false)
        .await
        .unwrap();
    assert_eq!(out.ending, Ending::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(3));
}
