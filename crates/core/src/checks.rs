//! Ejecución de las comprobaciones del proyecto y detección de regresiones.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::time::Duration;

use harness_runner::{filtered_env, run, Ending, ProcessSpec};
use tokio_util::sync::CancellationToken;

use crate::model::{Check, CheckResult, CoreError};

/// Tope de salida por flujo al ejecutar una comprobación.
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
/// Caracteres que se conservan de la salida de una comprobación.
pub const OUTPUT_TAIL_CHARS: usize = 6000;

/// Resultado de lanzar un comando de comprobación o preparación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandResult {
    pub passed: bool,
    pub timed_out: bool,
    pub output_tail: String,
    pub duration_ms: u64,
}

/// Ejecuta `/bin/sh -c <command>` en `work` con el entorno filtrado y `CI=true`.
pub async fn run_command(
    work: &Path,
    command: &str,
    timeout: Duration,
    search_path: &OsStr,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<CommandResult, CoreError> {
    let mut env = filtered_env(search_path);
    env.push((OsString::from("CI"), OsString::from("true")));
    let spec = ProcessSpec {
        program: std::path::PathBuf::from("/bin/sh"),
        args: vec![OsString::from("-c"), OsString::from(command)],
        cwd: work.to_path_buf(),
        env,
        stdin: None,
        timeout,
        max_output_bytes: MAX_OUTPUT_BYTES,
        proc_dir: proc_dir.map(Path::to_path_buf),
    };
    let output = run(spec, cancel).await.map_err(CoreError::Io)?;
    if output.ending == Ending::Cancelled {
        return Err(CoreError::Cancelled);
    }
    let duration_ms = u64::try_from(output.duration.as_millis()).unwrap_or(u64::MAX);

    let stdout = strip_ansi(&String::from_utf8_lossy(&output.stdout));
    let stderr = strip_ansi(&String::from_utf8_lossy(&output.stderr));

    let timed_out = output.ending == Ending::TimedOut;
    let passed = output.ending == Ending::Exited(Some(0));
    let note = if timed_out {
        format!(
            "\nla comprobación agotó el tiempo límite de {}",
            format_duration(timeout)
        )
    } else {
        String::new()
    };
    let tail_budget = OUTPUT_TAIL_CHARS.saturating_sub(note.chars().count());
    let mut output_tail = combine_output(&stdout, &stderr, tail_budget);
    if timed_out {
        if !output_tail.is_empty() && !output_tail.ends_with('\n') {
            output_tail.push('\n');
        }
        output_tail.push_str(note.trim_start_matches('\n'));
    }

    Ok(CommandResult {
        passed,
        timed_out,
        output_tail,
        duration_ms,
    })
}

/// Ejecuta las comprobaciones en serie, todas aunque alguna falle.
pub async fn run_checks(
    work: &Path,
    checks: &[Check],
    baseline: &[CheckResult],
    timeout: Duration,
    search_path: &OsStr,
    cancel: &CancellationToken,
    proc_dir: Option<&Path>,
) -> Result<Vec<CheckResult>, CoreError> {
    let mut results = Vec::with_capacity(checks.len());
    for check in checks {
        let outcome =
            run_command(work, &check.command, timeout, search_path, cancel, proc_dir).await?;
        let failed_before = baseline
            .iter()
            .find(|result| result.name == check.name)
            .is_some_and(|result| !result.passed);
        results.push(CheckResult {
            name: check.name.clone(),
            passed: outcome.passed,
            failed_before,
            timed_out: outcome.timed_out,
            output_tail: outcome.output_tail,
            duration_ms: outcome.duration_ms,
        });
    }
    Ok(results)
}

/// Comprobaciones que fallan ahora y no fallaban antes.
pub fn regressions(results: &[CheckResult]) -> Vec<&CheckResult> {
    results
        .iter()
        .filter(|result| !result.passed && !result.failed_before)
        .collect()
}

/// Texto con nombre y salida de cada fallo, último 6000 caracteres en total.
pub fn failure_text(results: &[&CheckResult]) -> String {
    if results.is_empty() {
        return String::new();
    }
    let headers: Vec<String> = results
        .iter()
        .map(|result| format!("{}:\n", result.name))
        .collect();
    let overhead: usize = headers
        .iter()
        .map(|header| header.chars().count())
        .sum::<usize>()
        + 2 * results.len().saturating_sub(1);
    if overhead >= OUTPUT_TAIL_CHARS {
        let full = results
            .iter()
            .map(|result| format!("{}:\n{}", result.name, result.output_tail))
            .collect::<Vec<_>>()
            .join("\n\n");
        return tail_chars(&full, OUTPUT_TAIL_CHARS);
    }

    let mut remaining = OUTPUT_TAIL_CHARS - overhead;
    let mut tails = vec![String::new(); results.len()];
    for index in (0..results.len()).rev() {
        let chars: Vec<char> = results[index].output_tail.chars().collect();
        let take = chars.len().min(remaining);
        tails[index] = chars[chars.len() - take..].iter().collect();
        remaining -= take;
    }

    let mut text = String::new();
    for (index, header) in headers.iter().enumerate() {
        if index > 0 {
            text.push_str("\n\n");
        }
        text.push_str(header);
        text.push_str(&tails[index]);
    }
    text
}

/// Quita las secuencias de escape del terminal (colores, cursor, enlaces).
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            // CSI: termina en un carácter entre '@' y '~'.
            Some('[') => {
                chars.next();
                while let Some(&next) = chars.peek() {
                    if !(' '..='~').contains(&next) {
                        break;
                    }
                    chars.next();
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            // OSC: termina en BEL o en ESC \; sin cierre, acaba con la línea.
            Some(']') => {
                while let Some(&next) = chars.peek() {
                    if next == '\n' {
                        break;
                    }
                    chars.next();
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\u{1b}' {
                        if chars.peek() == Some(&'\\') {
                            chars.next();
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Junta salida estándar y de error conservando el final de cada una.
///
/// Si no caben en `budget`, la salida de error se limita a sus últimos 1500
/// caracteres y la estándar ocupa el resto; si una sobra, la otra aprovecha el
/// espacio. El orden sigue siendo estándar y luego error.
fn combine_output(stdout: &str, stderr: &str, budget: usize) -> String {
    const STDERR_LIMIT: usize = 1500;
    let separator = !stdout.is_empty() && !stderr.is_empty() && !stdout.ends_with('\n');
    let sep = usize::from(separator);
    let stdout_chars = stdout.chars().count();
    let stderr_chars = stderr.chars().count();
    if stdout_chars + sep + stderr_chars <= budget {
        let mut combined = String::new();
        if !stdout.is_empty() {
            combined.push_str(stdout);
        }
        if !stderr.is_empty() {
            if separator {
                combined.push('\n');
            }
            combined.push_str(stderr);
        }
        return combined;
    }

    let stderr_cap = stderr_chars.min(STDERR_LIMIT).min(budget);
    let remaining_for_stdout = budget.saturating_sub(stderr_cap).saturating_sub(sep);
    let (stdout_take, stderr_take) = if stdout_chars <= remaining_for_stdout {
        let stdout_take = stdout_chars;
        let stderr_take = stderr_chars.min(budget.saturating_sub(stdout_take).saturating_sub(sep));
        (stdout_take, stderr_take)
    } else {
        let stderr_take = stderr_cap;
        let stdout_take = budget
            .saturating_sub(stderr_take)
            .saturating_sub(sep)
            .min(stdout_chars);
        (stdout_take, stderr_take)
    };

    let mut combined = String::new();
    if stdout_take > 0 {
        combined.push_str(&tail_chars(stdout, stdout_take));
    }
    if separator && stdout_take > 0 && stderr_take > 0 {
        combined.push('\n');
    }
    if stderr_take > 0 {
        combined.push_str(&tail_chars(stderr, stderr_take));
    }
    combined
}

fn format_duration(duration: Duration) -> String {
    if duration.subsec_millis() == 0 && duration.as_secs() > 0 {
        format!("{} segundos", duration.as_secs())
    } else if duration.as_secs() == 0 {
        format!("{} ms", duration.subsec_millis())
    } else {
        format!("{} s", duration.as_secs_f64())
    }
}

pub(crate) fn tail_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_owned();
    }
    text.chars().skip(count - max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Arc;
    use std::time::Instant;

    use tempfile::tempdir;

    fn search_path() -> &'static OsStr {
        OsStr::new("/usr/bin:/bin")
    }

    fn check(name: &str, command: &str) -> Check {
        Check {
            name: name.to_owned(),
            command: command.to_owned(),
            fix: None,
        }
    }

    fn result(name: &str, passed: bool, failed_before: bool, tail: &str) -> CheckResult {
        CheckResult {
            name: name.to_owned(),
            passed,
            failed_before,
            timed_out: false,
            output_tail: tail.to_owned(),
            duration_ms: 1,
        }
    }

    #[tokio::test]
    async fn run_command_exito_filtra_entorno_y_pone_ci() {
        let temp = tempdir().unwrap();
        let cancel = CancellationToken::new();
        std::env::set_var("HARNESS_CORE_TEST_SECRET", "valor-oculto");
        let outcome = run_command(
            temp.path(),
            "printf 'hola'; printf ' aviso' >&2; printf ' ci=%s' \"$CI\"; printf ' secreto=%s' \"${HARNESS_CORE_TEST_SECRET-ninguno}\"",
            Duration::from_secs(10),
            search_path(),
            &cancel,
            None,
        )
        .await
        .unwrap();
        std::env::remove_var("HARNESS_CORE_TEST_SECRET");

        assert!(outcome.passed);
        assert!(!outcome.timed_out);
        assert!(
            outcome.output_tail.contains("hola"),
            "{}",
            outcome.output_tail
        );
        assert!(
            outcome.output_tail.contains("aviso"),
            "{}",
            outcome.output_tail
        );
        assert!(
            outcome.output_tail.contains("ci=true"),
            "{}",
            outcome.output_tail
        );
        assert!(
            outcome.output_tail.contains("secreto=ninguno"),
            "{}",
            outcome.output_tail
        );
        assert!(!outcome.output_tail.contains("valor-oculto"));
    }

    #[tokio::test]
    async fn run_command_fallo_no_cero() {
        let temp = tempdir().unwrap();
        let cancel = CancellationToken::new();
        let outcome = run_command(
            temp.path(),
            "printf 'detalle'; printf ' error' >&2; exit 3",
            Duration::from_secs(10),
            search_path(),
            &cancel,
            None,
        )
        .await
        .unwrap();
        assert!(!outcome.passed);
        assert!(!outcome.timed_out);
        assert!(outcome.output_tail.contains("detalle"));
        assert!(outcome.output_tail.contains("error"));
    }

    #[tokio::test]
    async fn run_command_tiempo_limite_cuenta_como_fallo() {
        let temp = tempdir().unwrap();
        let cancel = CancellationToken::new();
        let started = Instant::now();
        let outcome = run_command(
            temp.path(),
            "echo parcial; sleep 10",
            Duration::from_millis(100),
            search_path(),
            &cancel,
            None,
        )
        .await
        .unwrap();
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(!outcome.passed);
        assert!(outcome.timed_out);
        assert!(
            outcome.output_tail.contains("tiempo límite"),
            "{}",
            outcome.output_tail
        );
        assert!(
            outcome.output_tail.contains("parcial"),
            "{}",
            outcome.output_tail
        );
    }

    #[tokio::test]
    async fn run_checks_todas_se_ejecutan_y_failed_before_sale_del_baseline() {
        let temp = tempdir().unwrap();
        let checks = vec![
            check("ya-fallaba", "printf 'fallo viejo'; exit 1"),
            check("nueva-falla", "printf 'fallo nuevo'; exit 1"),
            check("antes-pasaba", "printf 'roto'; exit 1"),
            check("pasa", "printf 'ok'; exit 0"),
        ];
        let baseline = vec![
            result("ya-fallaba", false, false, "viejo"),
            result("antes-pasaba", true, false, "ok"),
        ];
        let cancel = CancellationToken::new();
        let results = run_checks(
            temp.path(),
            &checks,
            &baseline,
            Duration::from_secs(10),
            search_path(),
            &cancel,
            None,
        )
        .await
        .unwrap();
        assert_eq!(results.len(), 4);
        assert!(!results[0].passed && results[0].failed_before);
        assert!(!results[1].passed && !results[1].failed_before);
        assert!(!results[2].passed && !results[2].failed_before);
        assert!(results[3].passed && !results[3].failed_before);

        let failed = regressions(&results);
        let names: Vec<&str> = failed.iter().map(|result| result.name.as_str()).collect();
        assert_eq!(names, vec!["nueva-falla", "antes-pasaba"]);
    }

    #[tokio::test]
    async fn run_checks_cancelar_no_ejecuta_las_siguientes() {
        let temp = tempdir().unwrap();
        let marker = temp.path().join("segunda-ejecutada");
        let checks = vec![
            check("larga", "sleep 10"),
            check("siguiente", &format!("printf x > '{}'", marker.display())),
        ];
        let cancel = CancellationToken::new();
        let cancel2 = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            cancel2.cancel();
        });
        let error = run_checks(
            temp.path(),
            &checks,
            &[],
            Duration::from_secs(10),
            search_path(),
            &cancel,
            None,
        )
        .await
        .unwrap_err();
        assert!(matches!(error, CoreError::Cancelled), "{error}");
        assert!(!marker.exists());
    }

    #[tokio::test]
    async fn run_command_cancelado_devuelve_cancelled() {
        let temp = tempdir().unwrap();
        let cancel = CancellationToken::new();
        cancel.cancel();
        let marker = temp.path().join("no-escrito");
        let error = run_command(
            temp.path(),
            &format!("printf x > '{}'", marker.display()),
            Duration::from_secs(10),
            search_path(),
            &cancel,
            None,
        )
        .await
        .unwrap_err();
        assert!(matches!(error, CoreError::Cancelled), "{error}");
        assert!(!marker.exists());
    }

    #[tokio::test]
    async fn run_checks_sigue_tras_un_fallo() {
        let temp = tempdir().unwrap();
        let checks = vec![check("falla", "exit 2"), check("pasa", "printf bien")];
        let cancel = CancellationToken::new();
        let results = run_checks(
            temp.path(),
            &checks,
            &[],
            Duration::from_secs(10),
            search_path(),
            &cancel,
            None,
        )
        .await
        .unwrap();
        assert_eq!(results.len(), 2);
        assert!(!results[0].passed);
        assert!(results[1].passed);
        assert!(results[1].output_tail.contains("bien"));
    }

    #[test]
    fn regressions_solo_mira_las_que_fallan_ahora() {
        let results = vec![
            result("pasa", true, false, ""),
            result("regresion", false, false, "x"),
            result("ya-fallaba", false, true, "y"),
        ];
        let names: Vec<&str> = regressions(&results)
            .iter()
            .map(|result| result.name.as_str())
            .collect();
        assert_eq!(names, vec!["regresion"]);
    }

    #[test]
    fn failure_text_incluye_nombres_y_respeta_limite_y_utf8() {
        let huge = "ñ🦤".repeat(4000);
        let a = result("primera", false, false, &huge);
        let b = result("segunda", false, false, &huge);
        let text = failure_text(&[&a, &b]);
        assert!(text.chars().count() <= OUTPUT_TAIL_CHARS);
        assert!(text.contains("primera:"), "{text:.200}");
        assert!(text.contains("segunda:"), "{text:.200}");
        assert!(
            text.ends_with("ñ🦤"),
            "{}",
            text.chars().rev().take(4).collect::<String>()
        );
        assert!(text.is_char_boundary(text.len()));

        let short = failure_text(&[&a]);
        assert!(short.contains("primera:"));
        assert!(short.chars().count() <= OUTPUT_TAIL_CHARS);
        assert!(short.ends_with("ñ🦤"));
        assert_eq!(failure_text(&[]), "");
    }

    #[tokio::test]
    async fn failure_text_de_una_comprobacion_real() {
        let temp = tempdir().unwrap();
        let cancel = CancellationToken::new();
        let checks = vec![check("roto", "printf 'salida rota'; exit 1")];
        let results = run_checks(
            temp.path(),
            &checks,
            &[],
            Duration::from_secs(10),
            search_path(),
            &cancel,
            None,
        )
        .await
        .unwrap();
        let failed = regressions(&results);
        let text = failure_text(&failed);
        assert!(text.contains("roto:"));
        assert!(text.contains("salida rota"));
    }

    #[test]
    fn strip_ansi_quita_colores_y_enlaces_y_conserva_el_texto() {
        assert_eq!(
            strip_ansi("\u{1b}[32m✓\u{1b}[39m a[0] \u{1b}[1;31mñ\u{1b}[0m\n"),
            "✓ a[0] ñ\n"
        );
        assert_eq!(
            strip_ansi("\u{1b}]8;;http://x\u{7}ver\u{1b}]8;;\u{1b}\\ fin"),
            "ver fin"
        );
        assert_eq!(strip_ansi("\u{1b}]sin cierre\nqueda"), "\nqueda");
        assert_eq!(strip_ansi("corte \u{1b}["), "corte ");
        assert_eq!(strip_ansi("corte \u{1b}[3\nqueda"), "corte \nqueda");
    }

    #[tokio::test]
    async fn run_command_guarda_la_salida_sin_colores() {
        let temp = tempdir().unwrap();
        let outcome = run_command(
            temp.path(),
            "printf '\\033[31mrojo\\033[0m\\n'; printf '\\033[33maviso\\033[0m\\n' >&2; exit 1",
            Duration::from_secs(10),
            search_path(),
            &CancellationToken::new(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(outcome.output_tail, "rojo\naviso\n");
    }

    #[test]
    fn combine_output_conserva_final_de_stdout_y_limita_stderr() {
        let stdout = format!("inicio-estandar {} final-test-nombre\n", "x".repeat(6000));
        let stderr = format!("{} aviso-final\n", "e".repeat(9000));
        let combined = combine_output(&stdout, &stderr, OUTPUT_TAIL_CHARS);
        assert!(combined.chars().count() <= OUTPUT_TAIL_CHARS);
        assert!(
            combined.contains("final-test-nombre"),
            "se pierde el final de stdout: {}",
            combined.chars().take(200).collect::<String>()
        );
        assert!(combined.ends_with("aviso-final\n"));
        assert!(!combined.contains(&"e".repeat(1600)));
        assert!(
            combined.find("final-test-nombre").unwrap() < combined.find("aviso-final").unwrap()
        );

        let short_stdout = "solo-final\n";
        let long_stderr = format!("{} cola-error", "e".repeat(9000));
        let combined = combine_output(short_stdout, &long_stderr, OUTPUT_TAIL_CHARS);
        assert!(combined.starts_with("solo-final\n"));
        assert!(combined.ends_with("cola-error"));
        assert_eq!(combined.chars().count(), OUTPUT_TAIL_CHARS);
        assert!(
            combined.matches('e').count() > 1500,
            "stderr debe aprovechar el espacio que sobra"
        );

        let short_stderr = "error-corto\n";
        let long_stdout = format!("{} cola-estandar", "s".repeat(9000));
        let combined = combine_output(&long_stdout, short_stderr, OUTPUT_TAIL_CHARS);
        assert!(combined.ends_with("error-corto\n"));
        assert!(combined.contains("cola-estandar"));
        assert!(combined.chars().count() <= OUTPUT_TAIL_CHARS);
        assert!(combined.matches('s').count() > 4000);

        assert_eq!(
            combine_output("hola\n", "aviso\n", OUTPUT_TAIL_CHARS),
            "hola\naviso\n"
        );
        assert_eq!(
            combine_output("sin-salto", "aviso", OUTPUT_TAIL_CHARS),
            "sin-salto\naviso"
        );
    }

    #[tokio::test]
    async fn run_command_conserva_stdout_con_mucho_stderr() {
        let temp = tempdir().unwrap();
        let cancel = CancellationToken::new();
        let outcome = run_command(
            temp.path(),
            "printf 'linea-estandar-final\n'; i=0; while [ $i -lt 12000 ]; do printf 'e'; i=$((i+1)); done >&2; printf '\nerror-final\n' >&2; exit 1",
            Duration::from_secs(10),
            search_path(),
            &cancel,
            None,
        )
        .await
        .unwrap();
        assert!(!outcome.passed);
        assert!(outcome.output_tail.chars().count() <= OUTPUT_TAIL_CHARS);
        assert!(
            outcome.output_tail.contains("linea-estandar-final"),
            "{}",
            outcome.output_tail
        );
        assert!(outcome.output_tail.contains("error-final"));
        assert!(
            outcome.output_tail.find("linea-estandar-final").unwrap()
                < outcome.output_tail.find("error-final").unwrap()
        );
    }

    #[tokio::test]
    async fn checks_con_archivo_temporal_y_proc_dir() {
        let temp = tempdir().unwrap();
        let procs = temp.path().join("procs");
        fs::create_dir_all(&procs).unwrap();
        let cancel = Arc::new(CancellationToken::new());
        let outcome = run_command(
            temp.path(),
            "printf listo",
            Duration::from_secs(10),
            search_path(),
            &cancel,
            Some(&procs),
        )
        .await
        .unwrap();
        assert!(outcome.passed);
        assert_eq!(fs::read_dir(&procs).unwrap().count(), 0);
    }
}
