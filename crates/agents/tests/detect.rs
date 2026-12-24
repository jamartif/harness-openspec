use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use harness_agents::{detect_all, AgentId, AgentReport, Problem, SearchDirs, Session};
use tempfile::tempdir;

const TIMEOUT: Duration = Duration::from_secs(2);
/// Para las pruebas que no miden el tiempo: con la máquina cargada, 2 s no bastan.
const AMPLIO: Duration = Duration::from_secs(30);

fn write_cli(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    let content = format!("#!/bin/sh\n{body}\n");
    fs::write(&path, content).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn dirs_for(dir: &Path) -> SearchDirs {
    SearchDirs::new(vec![dir.to_path_buf()])
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn claude_normal(dir: &Path) -> PathBuf {
    write_cli(
        dir,
        "claude",
        r#"if [ "$1" = "--version" ]; then
  printf '%s\n' '2.1.352 (Claude Code)'
elif [ "$1" = "auth" ]; then
  printf '%s\n' '{"loggedIn": true}'
else
  exit 1
fi"#,
    )
}

fn codex_normal(dir: &Path) -> PathBuf {
    write_cli(
        dir,
        "codex",
        r#"if [ "$1" = "--version" ]; then
  printf '%s\n' 'codex-cli 0.179.0'
elif [ "$1" = "login" ]; then
  printf '%s\n' 'Logged in using ChatGPT' >&2
else
  exit 1
fi"#,
    )
}

fn copilot_normal(dir: &Path) -> PathBuf {
    write_cli(
        dir,
        "copilot",
        r#"if [ "$1" = "--version" ]; then
  printf '%s\n' 'GitHub Copilot CLI 1.0.129.' 'Segunda línea'
else
  exit 1
fi"#,
    )
}

fn opencode_normal(dir: &Path) -> PathBuf {
    write_cli(
        dir,
        "opencode",
        r#"if [ "$1" = "--version" ]; then
  printf '%s\n' 'opencode v2.6.7'
elif [ "$1" = "auth" ]; then
  printf '%s\n' '[{"id":"a","name":"Cuenta","connections":[{"type":"oauth","id":"x","label":"GitHub","method":"browser"}]}]'
else
  exit 1
fi"#,
    )
}

#[tokio::test]
async fn las_cuatro_cli_presentes_con_salidas_reales() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let claude = claude_normal(dir);
    let codex = codex_normal(dir);
    let copilot = copilot_normal(dir);
    let opencode = opencode_normal(dir);

    let reports = detect_all(&dirs_for(dir), AMPLIO).await;
    assert_eq!(
        reports,
        vec![
            AgentReport::installed(
                AgentId::Claude,
                path_string(&claude),
                Some("2.1.352".to_owned()),
                Session::SignedIn,
                None,
            ),
            AgentReport::installed(
                AgentId::Codex,
                path_string(&codex),
                Some("0.179.0".to_owned()),
                Session::SignedIn,
                None,
            ),
            AgentReport::installed(
                AgentId::Copilot,
                path_string(&copilot),
                Some("1.0.129".to_owned()),
                Session::Unknown,
                None,
            ),
            AgentReport::installed(
                AgentId::OpenCode,
                path_string(&opencode),
                Some("2.6.7".to_owned()),
                Session::SignedIn,
                None,
            ),
        ]
    );
}

#[tokio::test]
async fn ninguna_cli_instalada_devuelve_cuatro_no_instalados_en_orden() {
    let temp = tempdir().unwrap();
    let reports = detect_all(&dirs_for(temp.path()), AMPLIO).await;
    let expected: Vec<AgentReport> = AgentId::ALL
        .iter()
        .map(|&id| AgentReport::not_installed(id))
        .collect();
    assert_eq!(reports, expected);
    let ids: Vec<AgentId> = reports.iter().map(|report| report.id).collect();
    assert_eq!(ids, AgentId::ALL);
}

#[tokio::test]
async fn opencode_bloqueado_en_sesion_agota_tiempo_sin_afectar_a_los_demas() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let claude = claude_normal(dir);
    let codex = codex_normal(dir);
    let copilot = copilot_normal(dir);
    let opencode = write_cli(
        dir,
        "opencode",
        r#"if [ "$1" = "--version" ]; then
  printf '%s\n' 'opencode v2.6.7'
elif [ "$1" = "auth" ]; then
  exec /bin/sleep 30
else
  exit 1
fi"#,
    );

    let start = Instant::now();
    let reports = detect_all(&dirs_for(dir), TIMEOUT).await;
    let elapsed = start.elapsed();

    assert!(elapsed < Duration::from_secs(5), "tardó {elapsed:?}");
    assert_eq!(
        reports,
        vec![
            AgentReport::installed(
                AgentId::Claude,
                path_string(&claude),
                Some("2.1.352".to_owned()),
                Session::SignedIn,
                None,
            ),
            AgentReport::installed(
                AgentId::Codex,
                path_string(&codex),
                Some("0.179.0".to_owned()),
                Session::SignedIn,
                None,
            ),
            AgentReport::installed(
                AgentId::Copilot,
                path_string(&copilot),
                Some("1.0.129".to_owned()),
                Session::Unknown,
                None,
            ),
            AgentReport::installed(
                AgentId::OpenCode,
                path_string(&opencode),
                Some("2.6.7".to_owned()),
                Session::Unknown,
                Some(Problem::Timeout),
            ),
        ]
    );
}

#[tokio::test]
async fn cli_que_deja_un_proceso_en_segundo_plano_con_la_salida_abierta_agota_tiempo() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let codex = write_cli(
        dir,
        "codex",
        r#"if [ "$1" = "--version" ]; then
  /bin/sleep 30 &
  printf '%s\n' 'codex-cli 0.179.0'
  exit 0
elif [ "$1" = "login" ]; then
  printf '%s\n' 'Logged in using ChatGPT' >&2
else
  exit 1
fi"#,
    );

    let start = Instant::now();
    let reports = detect_all(&dirs_for(dir), TIMEOUT).await;
    let elapsed = start.elapsed();

    assert!(elapsed < Duration::from_secs(5), "tardó {elapsed:?}");
    assert_eq!(
        reports,
        vec![
            AgentReport::not_installed(AgentId::Claude),
            AgentReport::installed(
                AgentId::Codex,
                path_string(&codex),
                None,
                Session::SignedIn,
                Some(Problem::Timeout),
            ),
            AgentReport::not_installed(AgentId::Copilot),
            AgentReport::not_installed(AgentId::OpenCode),
        ]
    );
}

#[tokio::test]
async fn error_en_version_marca_fallida_pero_consulta_la_sesion() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let claude = write_cli(
        dir,
        "claude",
        r#"if [ "$1" = "--version" ]; then
  printf '%s\n' '2.1.352 (Claude Code)'
  exit 1
elif [ "$1" = "auth" ]; then
  printf '%s\n' '{"loggedIn": true}'
else
  exit 1
fi"#,
    );

    let reports = detect_all(&dirs_for(dir), AMPLIO).await;
    assert_eq!(
        reports[0],
        AgentReport::installed(
            AgentId::Claude,
            path_string(&claude),
            None,
            Session::SignedIn,
            Some(Problem::Failed),
        )
    );
}

#[tokio::test]
async fn ejecutable_que_no_se_puede_lanzar_queda_instalado_con_fallo() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let path = dir.join("claude");
    fs::write(&path, "#!/no/existe/interprete-de-prueba\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();

    let reports = detect_all(&dirs_for(dir), AMPLIO).await;
    assert_eq!(
        reports[0],
        AgentReport::installed(
            AgentId::Claude,
            path_string(&path),
            None,
            Session::Unknown,
            Some(Problem::Failed),
        )
    );
}

#[tokio::test]
async fn datos_de_cuenta_no_aparecen_en_el_json() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    write_cli(
        dir,
        "claude",
        r#"if [ "$1" = "--version" ]; then
  printf '%s\n' '2.1.352 (Claude Code)'
  printf '%s\n' 'correo persona@example.com organizacion ACME token TOKEN_SECRETO_123' >&2
elif [ "$1" = "auth" ]; then
  printf '%s\n' '{"loggedIn": true, "email": "persona@example.com", "organization": "ACME", "token": "TOKEN_SECRETO_123"}'
  printf '%s\n' 'correo persona@example.com organizacion ACME token TOKEN_SECRETO_123' >&2
else
  exit 1
fi"#,
    );

    let reports = detect_all(&dirs_for(dir), AMPLIO).await;
    let json = serde_json::to_string(&reports).unwrap();
    assert!(!json.contains("persona@example.com"));
    assert!(!json.contains("ACME"));
    assert!(!json.contains("TOKEN_SECRETO_123"));
    assert_eq!(reports[0].session, Session::SignedIn);
}

#[tokio::test]
async fn el_hijo_encuentra_un_programa_auxiliar_en_las_carpetas_de_busqueda() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    write_cli(dir, "auxiliar", "exit 0");
    let claude = write_cli(
        dir,
        "claude",
        r#"if command -v auxiliar >/dev/null 2>&1; then
  if [ "$1" = "--version" ]; then
    printf '%s\n' '2.1.352 (Claude Code)'
  elif [ "$1" = "auth" ]; then
    printf '%s\n' '{"loggedIn": true}'
  else
    exit 1
  fi
else
  printf '%s\n' 'falta el programa auxiliar' >&2
  exit 1
fi"#,
    );

    let reports = detect_all(&dirs_for(dir), AMPLIO).await;
    assert_eq!(
        reports[0],
        AgentReport::installed(
            AgentId::Claude,
            path_string(&claude),
            Some("2.1.352".to_owned()),
            Session::SignedIn,
            None,
        )
    );
}

#[tokio::test]
async fn solo_codex_instalado_devuelve_cuatro_entradas() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let codex = codex_normal(dir);

    let reports = detect_all(&dirs_for(dir), TIMEOUT).await;
    assert_eq!(reports.len(), 4);
    let ids: Vec<AgentId> = reports.iter().map(|report| report.id).collect();
    assert_eq!(ids, AgentId::ALL);
    let installed: Vec<bool> = reports.iter().map(|report| report.installed).collect();
    assert_eq!(installed, [false, true, false, false]);
    assert_eq!(
        reports[1],
        AgentReport::installed(
            AgentId::Codex,
            path_string(&codex),
            Some("0.179.0".to_owned()),
            Session::SignedIn,
            None,
        )
    );
    for (index, id) in [AgentId::Claude, AgentId::Copilot, AgentId::OpenCode]
        .into_iter()
        .enumerate()
    {
        let report_index = match index {
            0 => 0,
            1 => 2,
            _ => 3,
        };
        assert_eq!(reports[report_index], AgentReport::not_installed(id));
    }
}
