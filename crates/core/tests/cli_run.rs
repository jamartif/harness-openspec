use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use harness_core::{Phase, Role, Run};
use tempfile::TempDir;

const FAKE_CLAUDE: &str = r####"#!/bin/sh
dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
printf '%s %s\n' "$0" "$*" >> "$dir/calls.log"
prompt=$(cat)
case "$prompt" in
  *"Eres quien redacta"*)
    cat <<'JSON'
{"type":"result","is_error":false,"result":"borrador","total_cost_usd":0.0123,"modelUsage":{"modelo-prueba":{"inputTokens":111,"outputTokens":22,"cacheReadInputTokens":3,"cacheCreationInputTokens":4}},"structured_output":{"changeId":"mejora","title":"Mejora de prueba","proposal":"## Why\n\nPropuesta falsa para la prueba.\n","design":null,"skipSpecs":false,"specs":[{"capability":"mejora","content":"## ADDED Requirements\n\n### Requirement: Mejora\n\nEl sistema SHALL mejorar.\n\n#### Scenario: Uso\n\n- **WHEN** se usa\n- **THEN** funciona\n"}],"tasks":[{"title":"Aplicar mejora","instructions":"Cambia src/app.txt y su test.","files":["src/app.txt","tests/app.test.txt"]}],"openQuestions":["¿Alguna duda?"]}}
JSON
    exit 0
    ;;
esac
cat <<'JSON'
{"type":"result","is_error":false,"result":"revisión","total_cost_usd":0.002,"modelUsage":{"modelo-prueba":{"inputTokens":50,"outputTokens":10,"cacheReadInputTokens":0,"cacheCreationInputTokens":0}},"structured_output":{"summary":"Revisión falsa sin bloqueantes.","findings":[]}}
JSON
exit 0
"####;

const FAKE_OPENCODE: &str = r####"#!/bin/sh
dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
printf '%s %s\n' "$0" "$*" >> "$dir/calls.log"
cat >/dev/null
if [ -f "$dir/block" ]; then
  printf '%s\n' "$$" > "$dir/block-shell.pid"
  sleep 60 &
  child=$!
  printf '%s\n' "$child" > "$dir/block-child.pid"
  wait "$child"
  exit 0
fi
printf 'cambio de prueba\n' >> src/app.txt
printf '// test cambiado\n' >> tests/app.test.txt
printf '%s\n' '{"type":"text","part":{"type":"text","text":"Listo."}}'
printf '%s\n' '{"type":"step_finish","part":{"tokens":{"input":30,"output":10,"cache":{"read":5,"write":1},"reasoning":2},"cost":0.005}}'
exit 0
"####;

const FAKE_OPENSPEC: &str = r####"#!/bin/sh
dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
printf '%s %s\n' "$0" "$*" >> "$dir/calls.log"
case "$1" in
  --version)
    printf '2.4.2\n'
    exit 0
    ;;
  init)
    mkdir -p openspec/changes/archive openspec/specs
    printf 'schema: spec-driven\n' > openspec/config.yaml
    exit 0
    ;;
  validate)
    id="$2"
    if [ -d "openspec/changes/$id" ]; then
      printf '{"items":[{"id":"%s","valid":true,"issues":[]}]}' "$id"
      exit 0
    fi
    printf '{"items":[{"id":"%s","valid":false,"issues":[{"level":"ERROR","path":"","message":"no existe"}]}]}' "$id"
    exit 1
    ;;
  archive)
    mkdir -p openspec/changes/archive
    mv "openspec/changes/$2" "openspec/changes/archive/2026-12-24-$2"
    exit 0
    ;;
esac
exit 0
"####;

struct FakeEnv {
    _tmp: TempDir,
    root: PathBuf,
    home: PathBuf,
    bin: PathBuf,
    tmp_dir: PathBuf,
    repo: PathBuf,
    data: PathBuf,
    example: PathBuf,
}

impl FakeEnv {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let home = root.join("home");
        let bin = root.join("bin");
        let tmp_dir = root.join("tmp");
        let repo = root.join("repo");
        let data = root.join("datos");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&tmp_dir).unwrap();
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::create_dir_all(repo.join("tests")).unwrap();

        write_executable(&bin.join("claude"), FAKE_CLAUDE);
        write_executable(&bin.join("opencode"), FAKE_OPENCODE);
        write_executable(&bin.join("openspec"), FAKE_OPENSPEC);

        fs::write(repo.join("src/app.txt"), "original\n").unwrap();
        fs::write(repo.join("tests/app.test.txt"), "// test original\n").unwrap();

        let env = Self {
            example: example_bin(),
            _tmp: tmp,
            root,
            home,
            bin,
            tmp_dir,
            repo,
            data,
        };
        env.git_ok(&env.repo, &["init", "-q", "-b", "main"]);
        env.git_ok(&env.repo, &["config", "user.name", "Prueba"]);
        env.git_ok(&env.repo, &["config", "user.email", "prueba@example.com"]);
        env.git_ok(&env.repo, &["config", "commit.gpgsign", "false"]);
        env.git_ok(&env.repo, &["add", "-A"]);
        env.git_ok(&env.repo, &["commit", "-q", "-m", "inicial"]);
        env
    }

    fn default_data(&self) -> PathBuf {
        self.home
            .join("Library/Application Support/harness-openspec-cli")
    }

    fn command(&self, args: &[String]) -> Command {
        let mut command = Command::new(&self.example);
        command.args(args);
        command.current_dir(&self.root);
        command.env_clear();
        command.env("HOME", &self.home);
        command.env(
            "PATH",
            format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", self.bin.display()),
        );
        command.env("LANG", "C");
        command.env("TMPDIR", &self.tmp_dir);
        command
    }

    fn run_cli(&self, args: &[String]) -> Output {
        let mut command = self.command(args);
        command.stdin(Stdio::null());
        command.output().expect("ejecutar el ejemplo run")
    }

    fn spawn(&self, args: &[String]) -> Session {
        let mut command = self.command(args);
        command.stdin(Stdio::piped());
        command.stdout(Stdio::piped());
        command.stderr(Stdio::piped());
        Session::new(command)
    }

    fn git_command(&self, dir: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(git_bin());
        command.arg("-C").arg(dir).args(args);
        command.env_clear();
        command.env("HOME", &self.home);
        command.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_CONFIG_NOSYSTEM", "1");
        command.env("LANG", "C");
        command
    }

    fn git_ok(&self, dir: &Path, args: &[&str]) -> String {
        let output = self.git_command(dir, args).output().expect("ejecutar git");
        assert!(
            output.status.success(),
            "git {:?} falló: {}\n{}",
            args,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn calls_log(&self) -> String {
        fs::read_to_string(self.bin.join("calls.log")).unwrap_or_default()
    }

    fn run_ids(&self, data_dir: &Path) -> Vec<String> {
        let runs = data_dir.join("runs");
        let Ok(entries) = fs::read_dir(&runs) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        ids.sort();
        ids
    }
}

fn write_executable(path: &Path, content: &str) {
    fs::write(path, content).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn git_bin() -> PathBuf {
    for candidate in [
        "/usr/bin/git",
        "/opt/homebrew/bin/git",
        "/usr/local/bin/git",
    ] {
        if Path::new(candidate).is_file() {
            return PathBuf::from(candidate);
        }
    }
    panic!("no se encontró git");
}

fn example_bin() -> PathBuf {
    // `cargo test` compila los ejemplos del paquete. Según la versión de Cargo,
    // el ejecutable de la prueba puede estar en <target>/<perfil>/deps/ o en una
    // ruta de compilación dentro de <target>/<perfil>/build/. Buscamos hacia
    // arriba un ancestro que contenga examples/run, que es donde queda el ejemplo.
    let test_exe = std::env::current_exe().expect("ruta del ejecutable de la prueba");
    for ancestor in test_exe.ancestors() {
        let candidate = ancestor.join("examples").join("run");
        if candidate.is_file() {
            return candidate;
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest
        .parent()
        .and_then(Path::parent)
        .unwrap_or(&manifest);
    for profile in ["debug", "release"] {
        let candidate = workspace
            .join("target")
            .join(profile)
            .join("examples")
            .join("run");
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!(
        "no se encontró el ejemplo compilado run a partir de {}; cargo test debería construirlo",
        test_exe.display()
    );
}

fn s(value: &str) -> String {
    value.to_owned()
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn read_pid(path: &Path) -> i32 {
    fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("no se pudo leer {}: {err}", path.display()))
        .trim()
        .parse()
        .expect("pid válido")
}

fn process_alive(pid: i32) -> bool {
    Command::new("/bin/kill")
        .arg("-0")
        .arg(pid.to_string())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn wait_not_alive(pid: i32, timeout: Duration) {
    let start = Instant::now();
    while process_alive(pid) {
        if start.elapsed() >= timeout {
            panic!("el proceso {pid} sigue vivo");
        }
        thread::sleep(Duration::from_millis(20));
    }
}

struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: Arc<Mutex<Vec<u8>>>,
    stderr: Arc<Mutex<Vec<u8>>>,
    stdout_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
}

impl Session {
    fn new(mut command: Command) -> Self {
        let mut child = command.spawn().expect("lanzar el ejemplo run");
        let stdin = child.stdin.take();
        let stdout = Arc::new(Mutex::new(Vec::new()));
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let stdout_thread = child
            .stdout
            .take()
            .map(|pipe| start_reader(pipe, stdout.clone()));
        let stderr_thread = child
            .stderr
            .take()
            .map(|pipe| start_reader(pipe, stderr.clone()));
        Self {
            child,
            stdin,
            stdout,
            stderr,
            stdout_thread,
            stderr_thread,
        }
    }

    fn send(&mut self, text: &str) {
        let stdin = self.stdin.as_mut().expect("entrada estándar abierta");
        stdin.write_all(text.as_bytes()).unwrap();
        stdin.flush().unwrap();
    }

    fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout.lock().unwrap()).into_owned()
    }

    fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr.lock().unwrap()).into_owned()
    }

    fn wait_for(&mut self, needle: &str, timeout: Duration) -> String {
        let start = Instant::now();
        loop {
            let text = self.stdout_text();
            if text.contains(needle) {
                return text;
            }
            if let Some(status) = self.child.try_wait().unwrap() {
                panic!(
                    "el proceso terminó ({status}) antes de mostrar «{needle}».\nSTDOUT:\n{}\nSTDERR:\n{}",
                    self.stdout_text(),
                    self.stderr_text()
                );
            }
            if start.elapsed() >= timeout {
                panic!(
                    "no apareció «{needle}» a tiempo.\nSTDOUT:\n{}\nSTDERR:\n{}",
                    self.stdout_text(),
                    self.stderr_text()
                );
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_exit(&mut self, timeout: Duration) -> (ExitStatus, String, String) {
        let start = Instant::now();
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            if start.elapsed() >= timeout {
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!(
                    "el proceso no terminó a tiempo.\nSTDOUT:\n{}\nSTDERR:\n{}",
                    self.stdout_text(),
                    self.stderr_text()
                );
            }
            thread::sleep(Duration::from_millis(20));
        };
        if let Some(thread) = self.stdout_thread.take() {
            thread.join().ok();
        }
        if let Some(thread) = self.stderr_thread.take() {
            thread.join().ok();
        }
        (status, self.stdout_text(), self.stderr_text())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_reader<R: Read + Send + 'static>(
    mut reader: R,
    buffer: Arc<Mutex<Vec<u8>>>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(count) => buffer.lock().unwrap().extend_from_slice(&chunk[..count]),
            }
        }
    })
}

#[test]
fn ayuda_muestra_uso_y_sale_cero() {
    let env = FakeEnv::new();
    let output = env.run_cli(&[s("--help")]);
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.is_empty(), "{stderr}");
    assert!(stdout.contains("Uso:"), "{stdout}");
    assert!(stdout.contains("--resume <id>"), "{stdout}");
    assert!(stdout.contains("--check NOMBRE=CMD"), "{stdout}");
    assert!(stdout.contains("sin sandbox"), "{stdout}");
    assert!(!env.data.exists());
    assert!(!env.default_data().exists());
}

#[test]
fn argumentos_incorrectos_salen_dos_sin_crear_nada() {
    let env = FakeEnv::new();
    let repo = path_string(&env.repo);
    let data = path_string(&env.data);
    let cases: Vec<Vec<String>> = vec![
        vec![
            repo.clone(),
            s("main"),
            s("peticion"),
            s("--data"),
            data.clone(),
            s("--desconocida"),
        ],
        vec![
            repo.clone(),
            s("main"),
            s("peticion"),
            s("--data"),
            data.clone(),
            s("--setup"),
        ],
        vec![
            repo.clone(),
            s("main"),
            s("peticion"),
            s("--data"),
            data.clone(),
            s("--check"),
            s("tests"),
        ],
        vec![
            repo.clone(),
            s("main"),
            s("peticion"),
            s("--data"),
            data.clone(),
            s("--drafter"),
            s("gemini:gpt-5"),
        ],
        vec![
            repo.clone(),
            s("main"),
            s("peticion"),
            s("--data"),
            data.clone(),
            s("--reviewer"),
            s("claude:"),
        ],
        vec![
            repo.clone(),
            s("main"),
            s("peticion"),
            s("--resume"),
            s("20261224-101112-a1b2"),
            s("--data"),
            data.clone(),
        ],
        vec![s("--resume"), s("20261224-101112-a1b2")],
        vec![s("--resume"), s("--data"), data.clone()],
    ];

    for args in cases {
        let output = env.run_cli(&args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "args {args:?}\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Error:"), "args {args:?}: {stderr}");
        assert!(
            !env.data.exists(),
            "args {args:?} crearon la carpeta de datos"
        );
        assert!(
            !env.default_data().exists(),
            "args {args:?} crearon la carpeta de datos por omisión"
        );
    }
}

#[test]
fn data_dentro_del_repositorio_se_rechaza() {
    let env = FakeEnv::new();
    let repo = path_string(&env.repo);
    let inside_nonexistent = path_string(&env.repo.join("sub/datos"));
    let inside_existing = env.repo.join("datos-existentes");
    fs::create_dir_all(&inside_existing).unwrap();

    for bad_data in [
        path_string(&env.repo),
        inside_nonexistent,
        path_string(&inside_existing),
    ] {
        let output = env.run_cli(&[
            repo.clone(),
            s("main"),
            s("peticion"),
            s("--data"),
            bad_data.clone(),
        ]);
        assert_eq!(output.status.code(), Some(2), "data {bad_data}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("--data"), "{stderr}");
        assert!(
            !env.repo.join("sub/datos").exists(),
            "no debe crearse la carpeta de datos dentro del repositorio"
        );
        assert_eq!(
            fs::read_dir(&inside_existing).unwrap().count(),
            0,
            "la carpeta existente no debe tocarse"
        );
        assert_eq!(
            env.run_ids(&inside_existing),
            Vec::<String>::new(),
            "no debe crearse ninguna ejecución"
        );
        assert!(!env.default_data().exists());
    }
}

#[test]
fn resume_de_id_inexistente_sale_uno() {
    let env = FakeEnv::new();
    let output = env.run_cli(&[
        s("--resume"),
        s("20261224-101112-a1b2"),
        s("--data"),
        path_string(&env.data),
    ]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("20261224-101112-a1b2"), "{stderr}");
    assert!(!env.data.exists());
    assert!(!env.default_data().exists());
}

#[test]
fn recorrido_completo_aprueba_hasta_entrega() {
    let env = FakeEnv::new();
    let args = vec![
        path_string(&env.repo),
        s("main"),
        s("Añade una mejora"),
        s("--check"),
        s("tests=test -f src/app.txt"),
        s("--check"),
        s("vieja=false"),
        s("--data"),
        path_string(&env.data),
    ];
    let mut session = env.spawn(&args);
    let output = session.wait_for("Orden [a = aprobar", Duration::from_secs(30));
    assert!(output.contains("sin sandbox"), "{output}");
    assert!(output.contains("Carpeta de datos:"), "{output}");
    assert!(output.contains("Para reanudar:"), "{output}");
    assert!(output.contains("Título: Mejora de prueba"), "{output}");
    assert!(output.contains("Dudas abiertas:"), "{output}");
    assert!(output.contains("¿Alguna duda?"), "{output}");
    assert!(output.contains("Tareas (1):"), "{output}");
    assert!(output.contains("Aplicar mejora"), "{output}");
    assert!(output.contains("Cambia src/app.txt y su test."), "{output}");
    assert!(output.contains("Revisión de la propuesta"), "{output}");
    assert!(output.contains("sin bloqueantes"), "{output}");
    assert!(
        output.contains("Archivos de la propuesta en la copia:"),
        "{output}"
    );
    assert!(
        output.contains("Propuesta falsa para la prueba."),
        "{output}"
    );
    assert!(
        output.contains("--- openspec/changes/mejora/tasks.md ---"),
        "{output}"
    );
    assert!(output.contains("- [ ] 1.1 Aplicar mejora"), "{output}");
    assert!(
        output.contains("info: Fase Preparación: inicio"),
        "{output}"
    );
    assert!(output.contains("info: Redactor: inicio"), "{output}");

    let ids = env.run_ids(&env.data);
    assert_eq!(ids.len(), 1, "{ids:?}");
    let id = ids[0].clone();
    assert!(output.contains(&id), "{output}");
    assert!(env
        .git_ok(&env.repo, &["branch", "--list", &format!("harness/{id}")])
        .trim()
        .is_empty());

    session.send("a\n");
    let result = session.wait_for(
        "e <comentario> = cambiar lo especificado",
        Duration::from_secs(30),
    );
    assert!(result.contains("RESULTADO PARA APROBAR"), "{result}");
    assert!(result.contains("src/app.txt (modificado)"), "{result}");
    assert!(
        result.contains("tests/app.test.txt (modificado)"),
        "{result}"
    );
    assert!(result.contains("TESTS EXISTENTES MODIFICADOS"), "{result}");
    assert!(result.contains("tests: correcta"), "{result}");
    assert!(result.contains("vieja: FALLIDA"), "{result}");
    assert!(
        result.contains("ya fallaba antes de la ejecución"),
        "{result}"
    );
    assert!(result.contains("Revisión del diff"), "{result}");
    assert!(result.contains("Diff completo respecto a"), "{result}");
    assert!(result.contains("cambio de prueba"), "{result}");
    assert!(result.contains("// test cambiado"), "{result}");
    assert!(result.contains("info: Implementador: inicio"), "{result}");
    assert!(env
        .git_ok(&env.repo, &["branch", "--list", &format!("harness/{id}")])
        .trim()
        .is_empty());

    session.send("a\n");
    let (status, final_output, stderr) = session.wait_exit(Duration::from_secs(30));
    assert_eq!(status.code(), Some(0), "{stderr}\n{final_output}");
    assert!(
        final_output.contains("ENTREGA COMPLETADA"),
        "{final_output}"
    );
    assert!(
        final_output.contains(&format!("Rama entregada: harness/{id}")),
        "{final_output}"
    );
    assert!(final_output.contains("git -C "), "{final_output}");
    assert!(final_output.contains("diff main..."), "{final_output}");
    assert!(final_output.contains("Resumen de uso:"), "{final_output}");
    assert!(final_output.contains("función: redactor"), "{final_output}");
    assert!(final_output.contains("función: revisor"), "{final_output}");
    assert!(
        final_output.contains("función: implementador"),
        "{final_output}"
    );
    assert!(final_output.contains("0.0123 USD"), "{final_output}");
    assert!(final_output.contains("0.0050 USD"), "{final_output}");

    assert_eq!(
        env.git_ok(&env.repo, &["symbolic-ref", "--short", "HEAD"])
            .trim(),
        "main"
    );
    assert_eq!(
        fs::read_to_string(env.repo.join("src/app.txt")).unwrap(),
        "original\n"
    );
    assert_eq!(
        fs::read_to_string(env.repo.join("tests/app.test.txt")).unwrap(),
        "// test original\n"
    );
    let delivered = env.git_ok(&env.repo, &["show", &format!("harness/{id}:src/app.txt")]);
    assert!(delivered.contains("cambio de prueba"), "{delivered}");

    let calls = env.calls_log();
    for tool in ["claude", "opencode", "openspec"] {
        let fake_path = path_string(&env.bin.join(tool));
        assert!(
            calls.contains(&format!("{fake_path} ")),
            "no consta la CLI falsa {tool}:\n{calls}"
        );
    }
}

#[test]
fn eof_no_aprueba_y_usa_la_carpeta_por_omision() {
    let env = FakeEnv::new();
    let output = env.run_cli(&[
        path_string(&env.repo),
        s("main"),
        s("Añade una mejora"),
        s("--check"),
        s("tests=test -f src/app.txt"),
    ]);
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("Título: Mejora de prueba"), "{stdout}");
    assert!(stdout.contains("Orden [a = aprobar"), "{stdout}");
    assert!(!stdout.contains("ENTREGA COMPLETADA"), "{stdout}");
    assert!(!stdout.contains("Resultado aprobado"), "{stdout}");
    assert!(stderr.is_empty(), "{stderr}");

    let default_data = env.default_data();
    let ids = env.run_ids(&default_data);
    assert_eq!(ids.len(), 1, "{ids:?}");
    let run: Run = serde_json::from_slice(
        &fs::read(default_data.join("runs").join(&ids[0]).join("run.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(run.phase, Phase::AwaitingSpec);
    assert!(!run.calls.iter().any(|call| call.role == Role::Implementer));
    assert!(env
        .git_ok(
            &env.repo,
            &["branch", "--list", &format!("harness/{}", ids[0])]
        )
        .trim()
        .is_empty());

    let calls = env.calls_log();
    assert!(calls.contains(&format!("{} ", env.bin.join("claude").display())));
    assert!(calls.contains(&format!("{} ", env.bin.join("openspec").display())));
    assert!(!calls.contains(&format!("{} ", env.bin.join("opencode").display())));
}

#[test]
fn las_senales_terminan_tambien_esperando_una_orden() {
    let env = FakeEnv::new();
    for signal in ["-INT", "-TERM"] {
        let mut session = env.spawn(&[
            path_string(&env.repo),
            s("main"),
            s("Añade una mejora"),
            s("--data"),
            path_string(&env.data),
        ]);
        session.wait_for("Orden [a = aprobar", Duration::from_secs(30));
        let kill = Command::new("/bin/kill")
            .arg(signal)
            .arg(session.child.id().to_string())
            .status()
            .unwrap();
        assert!(kill.success());
        // La entrada sigue abierta: `session.stdin` no se cierra.
        let (status, output, stderr) = session.wait_exit(Duration::from_secs(10));
        assert_eq!(status.code(), Some(130), "{signal}: {stderr}\n{output}");
        assert!(output.contains("--resume"), "{output}");
    }
}

#[test]
fn sigint_cancela_sin_dejar_procesos_y_se_puede_reanudar() {
    let env = FakeEnv::new();
    fs::write(env.bin.join("block"), "1").unwrap();
    let args = vec![
        path_string(&env.repo),
        s("main"),
        s("Añade una mejora"),
        s("--check"),
        s("tests=test -f src/app.txt"),
        s("--data"),
        path_string(&env.data),
    ];
    let mut session = env.spawn(&args);
    session.wait_for("Orden [a = aprobar", Duration::from_secs(30));
    session.send("a\n");

    let child_pid_file = env.bin.join("block-child.pid");
    let shell_pid_file = env.bin.join("block-shell.pid");
    let start = Instant::now();
    while !child_pid_file.is_file() || !shell_pid_file.is_file() {
        if start.elapsed() >= Duration::from_secs(30) {
            panic!(
                "el agente falso no arrancó.\nSTDOUT:\n{}\nSTDERR:\n{}",
                session.stdout_text(),
                session.stderr_text()
            );
        }
        thread::sleep(Duration::from_millis(20));
    }
    session.wait_for("Implementador: inicio", Duration::from_secs(10));
    let child_pid = read_pid(&child_pid_file);
    let shell_pid = read_pid(&shell_pid_file);

    let kill = Command::new("/bin/kill")
        .arg("-INT")
        .arg(session.child.id().to_string())
        .status()
        .expect("enviar SIGINT");
    assert!(kill.success(), "no se pudo enviar SIGINT");

    let (status, output, stderr) = session.wait_exit(Duration::from_secs(30));
    assert_eq!(status.code(), Some(130), "{stderr}\n{output}");
    assert!(output.contains("Interrumpido"), "{output}");
    let ids = env.run_ids(&env.data);
    assert_eq!(ids.len(), 1, "{ids:?}");
    let id = ids[0].clone();
    assert!(
        output.contains(&format!("--resume {id} --data")),
        "{output}"
    );
    assert!(output.contains("Resumen de uso:"), "{output}");
    assert!(output.contains("función: implementador"), "{output}");
    assert!(output.contains("desconocido"), "{output}");

    wait_not_alive(child_pid, Duration::from_secs(5));
    wait_not_alive(shell_pid, Duration::from_secs(5));
    let procs = env.data.join("runs").join(&id).join("procs");
    assert_eq!(
        fs::read_dir(&procs).unwrap().count(),
        0,
        "quedaron archivos de procesos en {}",
        procs.display()
    );

    fs::remove_file(env.bin.join("block")).unwrap();
    let mut resumed = env.spawn(&[
        s("--resume"),
        id.clone(),
        s("--data"),
        path_string(&env.data),
    ]);
    let resumed_output = resumed.wait_for(
        "e <comentario> = cambiar lo especificado",
        Duration::from_secs(30),
    );
    assert!(
        !resumed_output.contains("Fase Preparación: inicio"),
        "al reanudar no deben repetirse eventos antiguos:\n{resumed_output}"
    );
    assert!(
        resumed_output.contains("info: Fase Implementación: inicio"),
        "{resumed_output}"
    );
    assert!(
        resumed_output.contains("info: Implementador: inicio"),
        "{resumed_output}"
    );
    resumed.send("a\n");
    let (resumed_status, resumed_final, resumed_err) = resumed.wait_exit(Duration::from_secs(30));
    assert_eq!(
        resumed_status.code(),
        Some(0),
        "{resumed_err}\n{resumed_final}"
    );
    assert!(
        resumed_final.contains("ENTREGA COMPLETADA"),
        "{resumed_final}"
    );
    let branch = env
        .git_ok(
            &env.repo,
            &["rev-parse", "--verify", &format!("harness/{id}")],
        )
        .trim()
        .to_owned();
    assert!(!branch.is_empty());

    let calls = env.calls_log();
    let opencode_calls = calls
        .lines()
        .filter(|line| line.starts_with(&format!("{} ", env.bin.join("opencode").display())))
        .count();
    assert!(
        opencode_calls >= 2,
        "el implementador falso debe haberse usado antes y después de reanudar:\n{calls}"
    );
}
