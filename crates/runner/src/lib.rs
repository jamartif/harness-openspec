use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// Descripción completa de un proceso a ejecutar en su propio grupo.
#[derive(Debug, Clone)]
pub struct ProcessSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<(OsString, OsString)>,
    pub stdin: Option<Vec<u8>>,
    pub timeout: Duration,
    pub max_output_bytes: usize,
    pub proc_dir: Option<PathBuf>,
}

/// Cómo terminó la ejecución principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    Exited(Option<i32>),
    TimedOut,
    Cancelled,
    Stopped,
}

/// Resultado de una ejecución, con la salida ya recortada.
#[derive(Debug, Clone)]
pub struct ProcessOutput {
    pub ending: Ending,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub truncated: bool,
    pub duration: Duration,
}

/// Ejecuta el proceso con límite de tiempo, cancelación y limpieza del grupo.
pub async fn run(spec: ProcessSpec, cancel: &CancellationToken) -> io::Result<ProcessOutput> {
    let started = Instant::now();
    if cancel.is_cancelled() {
        return Ok(ProcessOutput {
            ending: Ending::Cancelled,
            stdout: Vec::new(),
            stderr: Vec::new(),
            truncated: false,
            duration: started.elapsed(),
        });
    }

    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .env_clear()
        .envs(
            spec.env
                .iter()
                .map(|(key, value)| (key.as_os_str(), value.as_os_str())),
        )
        .stdin(if spec.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);

    let mut child = command.spawn()?;
    let pid = child
        .id()
        .ok_or_else(|| io::Error::other("el proceso lanzado no tiene identificador"))?;
    let pgid = pid as i32;
    let mut guard = GroupGuard::new(pgid);

    // El registro permite limpiar el grupo si el motor muere de golpe.
    let proc_file = if let Some(dir) = spec.proc_dir.as_deref() {
        Some(write_proc_record(dir, pgid)?)
    } else {
        None
    };

    let stdout_buffer = Arc::new(Mutex::new(TailBuffer::new(spec.max_output_bytes)));
    let stderr_buffer = Arc::new(Mutex::new(TailBuffer::new(spec.max_output_bytes)));

    let stdout_reader = child
        .stdout
        .take()
        .map(|reader| tokio::spawn(read_stream(reader, Arc::clone(&stdout_buffer))));
    let stderr_reader = child
        .stderr
        .take()
        .map(|reader| tokio::spawn(read_stream(reader, Arc::clone(&stderr_buffer))));

    let stdin_task = match (spec.stdin, child.stdin.take()) {
        (Some(bytes), Some(mut stdin)) => Some(tokio::spawn(async move {
            // Un BrokenPipe significa que el proceso cerró su entrada: no es un error.
            let _ = stdin.write_all(&bytes).await;
            let _ = stdin.shutdown().await;
        })),
        _ => None,
    };

    let ending;
    let mut reaped = false;
    let mut wait_error = None;
    {
        let wait = child.wait();
        tokio::pin!(wait);
        tokio::select! {
            biased;
            result = &mut wait => {
                match result {
                    Ok(status) => {
                        ending = Ending::Exited(status.code());
                        reaped = true;
                    }
                    Err(err) => {
                        ending = Ending::Exited(None);
                        wait_error = Some(err);
                    }
                }
            }
            _ = tokio::time::sleep(spec.timeout) => {
                ending = Ending::TimedOut;
            }
            _ = cancel.cancelled() => {
                ending = Ending::Cancelled;
            }
        }
    }

    cleanup_group(&mut child, pgid, reaped).await;
    guard.disarm();

    if let Some(path) = proc_file {
        let _ = std::fs::remove_file(path);
    }
    if let Some(task) = stdin_task {
        task.abort();
        let _ = task.await;
    }

    let reader_deadline = Instant::now() + Duration::from_secs(1);
    finish_reader(stdout_reader, reader_deadline).await;
    finish_reader(stderr_reader, reader_deadline).await;

    let (stdout, stdout_truncated) = {
        let buffer = lock_buffer(&stdout_buffer);
        (buffer.to_vec(), buffer.truncated)
    };
    let (stderr, stderr_truncated) = {
        let buffer = lock_buffer(&stderr_buffer);
        (buffer.to_vec(), buffer.truncated)
    };

    if let Some(err) = wait_error {
        return Err(err);
    }

    Ok(ProcessOutput {
        ending,
        stdout,
        stderr,
        truncated: stdout_truncated || stderr_truncated,
        duration: started.elapsed(),
    })
}

/// Como `run`, pero mantiene abierta la entrada y termina el grupo en cuanto
/// una línea completa de la salida cumple `done`.
pub async fn run_until(
    spec: ProcessSpec,
    cancel: &CancellationToken,
    done: impl Fn(&[u8]) -> bool + Send,
) -> io::Result<ProcessOutput> {
    let started = Instant::now();
    if cancel.is_cancelled() {
        return Ok(ProcessOutput {
            ending: Ending::Cancelled,
            stdout: Vec::new(),
            stderr: Vec::new(),
            truncated: false,
            duration: started.elapsed(),
        });
    }

    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .env_clear()
        .envs(
            spec.env
                .iter()
                .map(|(key, value)| (key.as_os_str(), value.as_os_str())),
        )
        .stdin(if spec.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);

    let mut child = command.spawn()?;
    let pid = child
        .id()
        .ok_or_else(|| io::Error::other("el proceso lanzado no tiene identificador"))?;
    let pgid = pid as i32;
    let mut guard = GroupGuard::new(pgid);

    let proc_file = if let Some(dir) = spec.proc_dir.as_deref() {
        Some(write_proc_record(dir, pgid)?)
    } else {
        None
    };

    let stdout_buffer = Arc::new(Mutex::new(TailBuffer::new(spec.max_output_bytes)));
    let stderr_buffer = Arc::new(Mutex::new(TailBuffer::new(spec.max_output_bytes)));

    let (stdout_reader, mut line_rx) = match child.stdout.take() {
        Some(reader) => {
            let (line_tx, line_rx) = tokio::sync::mpsc::unbounded_channel();
            let handle = tokio::spawn(read_stream_lines(
                reader,
                Arc::clone(&stdout_buffer),
                line_tx,
            ));
            (Some(handle), Some(line_rx))
        }
        None => (None, None),
    };
    let stderr_reader = child
        .stderr
        .take()
        .map(|reader| tokio::spawn(read_stream(reader, Arc::clone(&stderr_buffer))));

    let stdin_task = match (spec.stdin, child.stdin.take()) {
        (Some(bytes), Some(mut stdin)) => Some(tokio::spawn(async move {
            // Se escribe la entrada y se deja abierta hasta que el proceso termina.
            let _ = stdin.write_all(&bytes).await;
            std::future::pending::<()>().await;
        })),
        _ => None,
    };

    let ending;
    let mut reaped = false;
    let mut wait_error = None;
    {
        let wait = child.wait();
        tokio::pin!(wait);
        let timeout_sleep = tokio::time::sleep(spec.timeout);
        tokio::pin!(timeout_sleep);
        let mut lines_open = line_rx.is_some();
        loop {
            tokio::select! {
                biased;
                // Van primero: una salida continua no debe retrasar el límite ni la cancelación.
                _ = &mut timeout_sleep => {
                    ending = Ending::TimedOut;
                    break;
                }
                _ = cancel.cancelled() => {
                    ending = Ending::Cancelled;
                    break;
                }
                line = async {
                    match line_rx.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => None,
                    }
                }, if lines_open => {
                    match line {
                        Some(line) => {
                            if done(&line) {
                                ending = Ending::Stopped;
                                break;
                            }
                        }
                        None => lines_open = false,
                    }
                }
                result = &mut wait => {
                    match result {
                        Ok(status) => {
                            ending = Ending::Exited(status.code());
                            reaped = true;
                        }
                        Err(err) => {
                            ending = Ending::Exited(None);
                            wait_error = Some(err);
                        }
                    }
                    break;
                }
            }
        }
    }

    cleanup_group(&mut child, pgid, reaped).await;
    guard.disarm();

    if let Some(path) = proc_file {
        let _ = std::fs::remove_file(path);
    }
    if let Some(task) = stdin_task {
        task.abort();
        let _ = task.await;
    }

    let reader_deadline = Instant::now() + Duration::from_secs(1);
    finish_reader(stdout_reader, reader_deadline).await;
    finish_reader(stderr_reader, reader_deadline).await;

    let (stdout, stdout_truncated) = {
        let buffer = lock_buffer(&stdout_buffer);
        (buffer.to_vec(), buffer.truncated)
    };
    let (stderr, stderr_truncated) = {
        let buffer = lock_buffer(&stderr_buffer);
        (buffer.to_vec(), buffer.truncated)
    };

    if let Some(err) = wait_error {
        return Err(err);
    }

    Ok(ProcessOutput {
        ending,
        stdout,
        stderr,
        truncated: stdout_truncated || stderr_truncated,
        duration: started.elapsed(),
    })
}

/// Mata los grupos de procesos registrados en `proc_dir` que sigan siendo nuestros.
pub fn kill_leftovers(proc_dir: &Path) -> io::Result<usize> {
    let entries = match std::fs::read_dir(proc_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(err),
    };

    let mut killed = 0usize;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        if !file_type.is_file() {
            continue;
        }

        let content = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(_) => {
                let _ = std::fs::remove_file(&path);
                continue;
            }
        };
        let record: ProcRecord = match serde_json::from_str(&content) {
            Ok(record) => record,
            Err(_) => {
                let _ = std::fs::remove_file(&path);
                continue;
            }
        };
        if record.pgid <= 1 {
            let _ = std::fs::remove_file(&path);
            continue;
        }

        let pgid = record.pgid;
        if let Some(current) = ps_lstart(pgid) {
            if current != record.started_at.trim() {
                let _ = std::fs::remove_file(&path);
                continue;
            }
        }

        if let Ok(()) = killpg_raw(pgid, libc::SIGKILL) {
            killed += 1;
        }

        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match killpg_raw(pgid, 0) {
                Ok(()) => {}
                Err(err) if matches!(err.raw_os_error(), Some(libc::ESRCH) | Some(libc::EPERM)) => {
                    break;
                }
                Err(_) => break,
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = std::fs::remove_file(&path);
    }
    Ok(killed)
}

/// Entorno permitido y sin secretos, con `PATH` sustituido por `search_path`.
pub fn filtered_env(search_path: &OsStr) -> Vec<(OsString, OsString)> {
    const ALLOWED: &[&str] = &[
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

    let mut env = Vec::new();
    for (key, value) in std::env::vars_os() {
        let Some(name) = key.to_str() else {
            continue;
        };
        if !ALLOWED.contains(&name) && !name.starts_with("LC_") {
            continue;
        }
        let upper = name.to_ascii_uppercase();
        if DENIED.iter().any(|part| upper.contains(part)) {
            continue;
        }
        env.push((key, value));
    }
    env.push((OsString::from("PATH"), search_path.to_os_string()));
    env
}

async fn read_stream<R: AsyncRead + Unpin>(mut reader: R, buffer: Arc<Mutex<TailBuffer>>) {
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => lock_buffer(&buffer).push(&chunk[..n]),
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

async fn read_stream_lines<R: AsyncRead + Unpin>(
    mut reader: R,
    buffer: Arc<Mutex<TailBuffer>>,
    lines: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
) {
    let mut chunk = [0u8; 8192];
    let mut pending = Vec::new();
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                lock_buffer(&buffer).push(&chunk[..n]);
                for &byte in &chunk[..n] {
                    if byte == b'\n' {
                        let line = std::mem::take(&mut pending);
                        if lines.send(line).is_err() {
                            return;
                        }
                    } else {
                        pending.push(byte);
                    }
                }
            }
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

async fn finish_reader(handle: Option<JoinHandle<()>>, deadline: Instant) {
    let Some(mut handle) = handle else {
        return;
    };
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        handle.abort();
        let _ = handle.await;
        return;
    }
    if tokio::time::timeout(remaining, &mut handle).await.is_err() {
        handle.abort();
        let _ = handle.await;
    }
}

fn lock_buffer(buffer: &Mutex<TailBuffer>) -> std::sync::MutexGuard<'_, TailBuffer> {
    buffer
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct TailBuffer {
    limit: usize,
    data: VecDeque<u8>,
    truncated: bool,
}

impl TailBuffer {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            data: VecDeque::new(),
            truncated: false,
        }
    }

    fn push(&mut self, chunk: &[u8]) {
        if chunk.is_empty() {
            return;
        }
        if self.limit == 0 {
            self.truncated = true;
            return;
        }
        if chunk.len() >= self.limit {
            if chunk.len() > self.limit || !self.data.is_empty() {
                self.truncated = true;
            }
            self.data.clear();
            let start = chunk.len() - self.limit;
            self.data.extend(&chunk[start..]);
            return;
        }
        let total = self.data.len() + chunk.len();
        if total > self.limit {
            self.truncated = true;
            let drop = total - self.limit;
            let from_data = drop.min(self.data.len());
            self.data.drain(..from_data);
            let from_chunk = drop - from_data;
            self.data.extend(&chunk[from_chunk..]);
        } else {
            self.data.extend(chunk);
        }
    }

    fn to_vec(&self) -> Vec<u8> {
        self.data.iter().copied().collect()
    }
}

async fn cleanup_group(child: &mut Child, pgid: i32, mut reaped: bool) {
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        match killpg_raw(pgid, libc::SIGKILL) {
            Ok(()) => break,
            Err(err) => match err.raw_os_error() {
                Some(libc::ESRCH) => break,
                Some(libc::EPERM) => {
                    if !reaped
                        && tokio::time::timeout(Duration::from_millis(50), child.wait())
                            .await
                            .is_ok()
                    {
                        reaped = true;
                    }
                    if Instant::now() >= deadline {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                _ => break,
            },
        }
    }
    if !reaped
        && tokio::time::timeout(Duration::from_secs(1), child.wait())
            .await
            .is_err()
    {
        let _ = child.start_kill();
        let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
    }
}

fn killpg_raw(pgid: i32, sig: i32) -> io::Result<()> {
    if pgid <= 1 {
        return Err(io::Error::from_raw_os_error(libc::EINVAL));
    }
    // SAFETY: `pgid` ya se comprobó mayor que 1; `killpg` solo envía una señal al grupo y no toca memoria.
    let result = unsafe { libc::killpg(pgid, sig) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

struct GroupGuard {
    pid: i32,
    armed: bool,
}

impl GroupGuard {
    fn new(pid: i32) -> Self {
        Self { pid, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for GroupGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            match killpg_raw(self.pid, libc::SIGKILL) {
                Ok(()) => break,
                Err(err) => match err.raw_os_error() {
                    Some(libc::ESRCH) => break,
                    Some(libc::EPERM) => {
                        reap_child_blocking(self.pid as u32);
                        if Instant::now() >= deadline {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    _ => break,
                },
            }
        }
        reap_child_blocking(self.pid as u32);
    }
}

fn reap_child_blocking(pid: u32) {
    let pid = pid as libc::pid_t;
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        let mut status: libc::c_int = 0;
        // SAFETY: `waitpid` solo consulta el estado del hijo indicado y escribe en `status`, un entero válido.
        let result = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
        if result != 0 {
            if result < 0 {
                let err = io::Error::last_os_error();
                if err.raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
            }
            break;
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ProcRecord {
    pgid: i32,
    #[serde(rename = "startedAt")]
    started_at: String,
}

fn write_proc_record(dir: &Path, pgid: i32) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let started_at = ps_lstart(pgid).unwrap_or_default();
    let record = ProcRecord { pgid, started_at };
    let json = serde_json::to_vec(&record).map_err(|err| io::Error::other(err.to_string()))?;
    let path = dir.join(format!("{pgid}.json"));
    let temp = dir.join(format!("{pgid}.json.tmp"));
    std::fs::write(&temp, json)?;
    std::fs::rename(&temp, &path)?;
    Ok(path)
}

fn ps_lstart(pid: i32) -> Option<String> {
    let output = std::process::Command::new("ps")
        .env("LC_ALL", "C")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}
