//! Herramientas instaladas que se ofrecen al redactor de un proyecto nuevo.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

use harness_agents::SearchDirs;
use harness_runner::{filtered_env, run, Ending, ProcessSpec};
use tokio_util::sync::CancellationToken;

const TOOL_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_OUTPUT_BYTES: usize = 64 * 1024;

struct Tool {
    name: &'static str,
    args: &'static [&'static str],
    needs_version: bool,
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "node",
        args: &["--version"],
        needs_version: true,
    },
    Tool {
        name: "npm",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "pnpm",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "yarn",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "bun",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "deno",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "python3",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "uv",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "cargo",
        args: &["--version"],
        needs_version: true,
    },
    Tool {
        name: "go",
        args: &["version"],
        needs_version: false,
    },
    Tool {
        name: "java",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "mvn",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "gradle",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "dotnet",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "ruby",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "bundle",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "php",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "composer",
        args: &["--version"],
        needs_version: false,
    },
    Tool {
        name: "swift",
        args: &["--version"],
        needs_version: false,
    },
];

/// Lista de herramientas instaladas y su versión, para el prompt del redactor.
///
/// Nunca falla: la herramienta que no responde a tiempo o falla aparece solo
/// con su nombre. `node` y `cargo` solo cuentan si su versión responde.
pub(super) async fn installed_tools(
    dirs: &SearchDirs,
    search_path: &OsStr,
    cancel: &CancellationToken,
) -> String {
    installed_tools_with_timeout(dirs, search_path, cancel, TOOL_TIMEOUT).await
}

async fn installed_tools_with_timeout(
    dirs: &SearchDirs,
    search_path: &OsStr,
    cancel: &CancellationToken,
    timeout: Duration,
) -> String {
    let results = futures::future::join_all(
        TOOLS
            .iter()
            .map(|tool| describe_tool(tool, dirs, search_path, cancel, timeout)),
    )
    .await;
    let lines: Vec<String> = results.into_iter().flatten().collect();
    if lines.is_empty() {
        "- Ninguna conocida".to_owned()
    } else {
        lines.join("\n")
    }
}

async fn describe_tool(
    tool: &Tool,
    dirs: &SearchDirs,
    search_path: &OsStr,
    cancel: &CancellationToken,
    timeout: Duration,
) -> Option<String> {
    let program = harness_agents::locate(tool.name, dirs)?;
    if !is_tool_candidate(tool.name, &program) {
        return None;
    }
    let version = tool_version(tool, program, search_path, cancel, timeout).await;
    match version {
        Some(version) => Some(format!("- {}: {version}", tool.name)),
        None if tool.needs_version => None,
        None => Some(format!("- {}", tool.name)),
    }
}

async fn tool_version(
    tool: &Tool,
    program: PathBuf,
    search_path: &OsStr,
    cancel: &CancellationToken,
    timeout: Duration,
) -> Option<String> {
    let spec = ProcessSpec {
        program,
        args: tool.args.iter().map(OsString::from).collect(),
        cwd: std::env::temp_dir(),
        env: filtered_env(search_path),
        stdin: None,
        timeout,
        max_output_bytes: MAX_OUTPUT_BYTES,
        proc_dir: None,
    };
    let output = run(spec, cancel).await.ok()?;
    if output.ending != Ending::Exited(Some(0)) {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    first_non_empty_line(&stdout).map(str::to_owned)
}

fn is_tool_candidate(name: &str, program: &Path) -> bool {
    !(name == "java" && program == Path::new("/usr/bin/java"))
}

fn first_non_empty_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use tempfile::tempdir;

    fn fake_tool(dir: &Path, name: &str, body: &str) {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn search_path(dir: &Path) -> OsString {
        std::env::join_paths([
            dir.to_path_buf(),
            PathBuf::from("/bin"),
            PathBuf::from("/usr/bin"),
        ])
        .unwrap()
    }

    async fn tools_of(dir: &Path, timeout: Duration) -> String {
        let dirs = SearchDirs::new(vec![dir.to_path_buf()]);
        let path = search_path(dir);
        installed_tools_with_timeout(&dirs, &path, &CancellationToken::new(), timeout).await
    }

    #[tokio::test]
    async fn sin_herramientas_conocidas_lo_dice() {
        let temp = tempdir().unwrap();
        let text = tools_of(temp.path(), Duration::from_secs(1)).await;
        assert_eq!(text, "- Ninguna conocida");
    }

    #[tokio::test]
    async fn herramientas_falsas_version_fallo_y_cuelgue() {
        let temp = tempdir().unwrap();
        let bin = temp.path();
        fake_tool(bin, "node", "printf '\\n v20.11.0 \\nsegunda\\n'");
        fake_tool(bin, "pnpm", "printf '9.1.0\\n'");
        fake_tool(bin, "yarn", "echo fallo >&2; exit 1");
        fake_tool(bin, "cargo", "echo roto >&2; exit 1");
        fake_tool(bin, "go", "if [ \"$1\" = version ]; then printf 'go version go1.22.1 darwin/arm64\\n'; else exit 2; fi");
        fake_tool(bin, "swift", "/bin/sleep 30");

        let started = std::time::Instant::now();
        let text = tools_of(bin, Duration::from_secs(2)).await;
        assert!(started.elapsed() < Duration::from_secs(5), "{text}");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            vec![
                "- node: v20.11.0",
                "- pnpm: 9.1.0",
                "- yarn",
                "- go: go version go1.22.1 darwin/arm64",
                "- swift",
            ]
        );
        assert!(!text.contains("cargo"));
    }

    #[tokio::test]
    async fn cancelar_corta_las_herramientas_colgadas() {
        let temp = tempdir().unwrap();
        let bin = temp.path();
        fake_tool(bin, "swift", "/bin/sleep 30");
        let dirs = SearchDirs::new(vec![bin.to_path_buf()]);
        let path = search_path(bin);
        let cancel = CancellationToken::new();
        let cancel2 = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            cancel2.cancel();
        });
        let started = std::time::Instant::now();
        let text =
            installed_tools_with_timeout(&dirs, &path, &cancel, Duration::from_secs(10)).await;
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(text, "- swift");
    }

    #[tokio::test]
    async fn las_herramientas_se_ejecutan_a_la_vez() {
        let temp = tempdir().unwrap();
        let bin = temp.path();
        let uno = bin.join("uno");
        let dos = bin.join("dos");
        let wait_for = |other: &Path| {
            format!(
                "touch \"$0\"; i=0; while [ ! -f '{}' ] && [ $i -lt 200 ]; do /bin/sleep 0.01; i=$((i+1)); done; if [ -f '{}' ]; then echo 1.0; else exit 1; fi",
                other.display(),
                other.display()
            )
        };
        fake_tool(
            bin,
            "pnpm",
            &wait_for(&dos).replace("$0", &uno.display().to_string()),
        );
        fake_tool(
            bin,
            "yarn",
            &wait_for(&uno).replace("$0", &dos.display().to_string()),
        );
        let text = tools_of(bin, Duration::from_secs(2)).await;
        assert!(text.contains("- pnpm: 1.0"), "{text}");
        assert!(text.contains("- yarn: 1.0"), "{text}");
    }

    #[test]
    fn java_del_sistema_no_cuenta() {
        assert!(!is_tool_candidate("java", Path::new("/usr/bin/java")));
        assert!(is_tool_candidate(
            "java",
            Path::new("/opt/homebrew/bin/java")
        ));
        assert!(is_tool_candidate("node", Path::new("/usr/bin/node")));
    }
}
