use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use harness_workspace::{ChangeStatus, Workspace, WorkspaceError};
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

fn collect_files(base: &Path, dir: &Path, rel: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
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
            value.extend_from_slice(target.as_os_str().as_bytes());
            out.insert(rel_path.to_string_lossy().into_owned(), value);
        } else if meta.file_type().is_dir() {
            collect_files(base, &entry.path(), &rel_path, out);
        } else {
            out.insert(
                rel_path.to_string_lossy().into_owned(),
                fs::read(entry.path()).unwrap(),
            );
        }
    }
    let _ = base;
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
    collect_files(repo, repo, Path::new(""), &mut files);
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

fn base_repo(tmp: &Path) -> PathBuf {
    let repo = tmp.join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    write_file(&repo, "docs/nota.txt", "nota\n");
    commit_all(&repo, "inicial");
    repo
}

async fn create_no_cancel(
    root: impl AsRef<Path>,
    repo: impl AsRef<Path>,
    base_branch: &str,
    run_branch: &str,
) -> Result<(Workspace, harness_workspace::SourceInfo), WorkspaceError> {
    let cancel = CancellationToken::new();
    Workspace::create(root, repo, base_branch, run_branch, &cancel, None).await
}

async fn create_workspace(tmp: &Path, repo: &Path) -> (Workspace, harness_workspace::SourceInfo) {
    let root = tmp.join("workspace");
    create_no_cancel(&root, repo, "main", "harness/1")
        .await
        .expect("crear copia")
}

async fn work_files(ws: &Workspace) -> BTreeMap<String, ChangeStatus> {
    ws.changed_files()
        .await
        .unwrap()
        .into_iter()
        .map(|file| (file.path, file.status))
        .collect()
}

#[tokio::test]
async fn crear_y_entregar_deja_origen_intacto() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    write_file(&repo, "carpeta con espacios/ñandú.txt", "tilde\n");
    write_file(&repo, "script.sh", "#!/bin/sh\necho hola\n");
    fs::set_permissions(repo.join("script.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    commit_all(&repo, "inicial");

    let before = snapshot_repo(&repo);
    let (ws, info) = create_no_cancel(tmp.path().join("workspace"), &repo, "main", "harness/1")
        .await
        .unwrap();
    assert!(!info.dirty);
    assert_eq!(info.base_commit, before.head);
    assert_eq!(snapshot_repo(&repo), before);
    assert_eq!(
        git_ok(&ws.work(), &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
        "harness/1"
    );

    let push = run_git(&ws.work(), &["push", "origin", "harness/1"]);
    assert!(!push.status.success(), "el push desde la copia debe fallar");
    assert_eq!(snapshot_repo(&repo), before);

    write_file(&ws.work(), "a.txt", "cambio\n");
    let new_commit = ws.commit("cambio").await.unwrap();
    ws.deliver(&repo, "harness/1").await.unwrap();

    let after = snapshot_repo(&repo);
    assert_eq!(after.head, before.head);
    assert_eq!(after.branch, before.branch);
    assert_eq!(after.config, before.config);
    assert_eq!(after.index, before.index);
    assert_eq!(after.status, before.status);
    assert_eq!(after.files, before.files);
    let before_lines: Vec<&str> = before.refs.lines().collect();
    let mut after_lines: Vec<&str> = after.refs.lines().collect();
    let expected_line = format!("refs/heads/harness/1 {new_commit}");
    assert!(after_lines.contains(&expected_line.as_str()));
    after_lines.retain(|line| *line != expected_line);
    assert_eq!(after_lines, before_lines);
    assert_eq!(
        git_ok(&repo, &["rev-parse", "refs/heads/harness/1"])
            .trim()
            .to_string(),
        new_commit
    );

    ws.deliver(&repo, "harness/1").await.unwrap();
    assert_eq!(snapshot_repo(&repo), after);
}

#[tokio::test]
async fn origen_sucio_no_se_incluye_y_queda_intacto() {
    let tmp = tempdir().unwrap();
    let repo = base_repo(tmp.path());
    write_file(&repo, "a.txt", "local\n");
    write_file(&repo, "sin-commit.txt", "untracked\n");
    let before = snapshot_repo(&repo);

    let (ws, info) = create_workspace(tmp.path(), &repo).await;
    assert!(info.dirty);
    assert_eq!(info.base_commit, before.head);
    assert_eq!(
        fs::read_to_string(ws.work().join("a.txt")).unwrap(),
        "uno\n"
    );
    assert!(!ws.work().join("sin-commit.txt").exists());
    assert_eq!(snapshot_repo(&repo), before);
}

#[tokio::test]
async fn crear_errores_basicos_y_raiz_a_medias() {
    let tmp = tempdir().unwrap();
    let no_repo = tmp.path().join("no-repo");
    fs::create_dir_all(&no_repo).unwrap();
    let err = create_no_cancel(tmp.path().join("w1"), &no_repo, "main", "harness/1")
        .await
        .unwrap_err();
    assert!(matches!(err, WorkspaceError::NotARepository(_)));

    let vacio = tmp.path().join("vacio");
    init_repo(&vacio, "main");
    let err = create_no_cancel(tmp.path().join("w2"), &vacio, "main", "harness/1")
        .await
        .unwrap_err();
    assert!(matches!(err, WorkspaceError::NoCommits));

    let repo = base_repo(tmp.path());
    let before = snapshot_repo(&repo);
    let err = create_no_cancel(tmp.path().join("w3"), &repo, "noexiste", "harness/1")
        .await
        .unwrap_err();
    match err {
        WorkspaceError::BranchNotFound(name) => assert_eq!(name, "noexiste"),
        other => panic!("error inesperado: {other}"),
    }
    let err = create_no_cancel(tmp.path().join("w4"), &repo, "-main", "harness/1")
        .await
        .unwrap_err();
    match err {
        WorkspaceError::BranchNotFound(name) => assert_eq!(name, "-main"),
        other => panic!("error inesperado: {other}"),
    }
    let err = create_no_cancel(tmp.path().join("w5"), &repo, "main", "-mala")
        .await
        .unwrap_err();
    assert!(matches!(err, WorkspaceError::Git(_)));
    assert_eq!(snapshot_repo(&repo), before);

    let parcial = tmp.path().join("parcial");
    write_file(&parcial, "git/resto.txt", "viejo\n");
    write_file(&parcial, "work/viejo.txt", "viejo\n");
    let (ws, _) = create_no_cancel(&parcial, &repo, "main", "harness/1")
        .await
        .unwrap();
    assert!(ws.work().join("a.txt").exists());
    assert!(!ws.work().join("viejo.txt").exists());
}

#[tokio::test]
async fn unshield_restaura_git_aunque_el_agente_lo_sustituya() {
    let tmp = tempdir().unwrap();
    let repo = base_repo(tmp.path());
    let (ws, _) = create_workspace(tmp.path(), &repo).await;

    ws.shield().unwrap();
    assert!(!ws.work().join(".git").exists());
    let outside = tmp.path().join("outside");
    write_file(&outside, "marca.txt", "intacto\n");
    symlink(&outside, ws.work().join(".git")).unwrap();
    ws.unshield().unwrap();
    let git_file = ws.work().join(".git");
    let meta = fs::symlink_metadata(&git_file).unwrap();
    assert!(meta.file_type().is_file());
    let content = fs::read_to_string(&git_file).unwrap();
    assert!(content.starts_with("gitdir: "));
    assert!(content.contains(ws.root.join("git").to_string_lossy().as_ref()));
    assert_eq!(
        fs::read_to_string(outside.join("marca.txt")).unwrap(),
        "intacto\n"
    );
    git_ok(&ws.work(), &["status", "--porcelain"]);

    ws.shield().unwrap();
    write_file(&ws.work(), ".git/restos.txt", "x\n");
    ws.unshield().unwrap();
    assert!(fs::symlink_metadata(&git_file)
        .unwrap()
        .file_type()
        .is_file());
    git_ok(&ws.work(), &["status", "--porcelain"]);

    let outside_file = tmp.path().join("fuera.txt");
    fs::write(&outside_file, "no tocar\n").unwrap();
    fs::remove_file(&git_file).unwrap();
    symlink(&outside_file, &git_file).unwrap();
    ws.unshield().unwrap();
    assert!(fs::symlink_metadata(&git_file)
        .unwrap()
        .file_type()
        .is_file());
    assert_eq!(fs::read_to_string(&outside_file).unwrap(), "no tocar\n");
    ws.unshield().unwrap();
    git_ok(&ws.work(), &["status", "--porcelain"]);
}

#[tokio::test]
async fn shield_aparta_enlaces_env_y_config_y_unshield_restaura() {
    let tmp = tempdir().unwrap();
    let outside = tmp.path().join("outside");
    write_file(&outside, "secreto.txt", "afuera\n");
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "normal.txt", "normal\n");
    write_file(&repo, "sub/archivo.txt", "sub\n");
    write_file(&repo, ".env", "SECRETO=1\n");
    write_file(&repo, ".env.example", "EJEMPLO=1\n");
    write_file(&repo, "sub/.env", "SUB=1\n");
    write_file(&repo, "opencode.json", "{}\n");
    write_file(&repo, "opencode.jsonc", "{}\n");
    write_file(&repo, "nested/opencode.json", "{}\n");
    write_file(&repo, ".mcp.json", "{}\n");
    write_file(&repo, "nested/.opencode/config.json", "{}\n");
    write_file(&repo, "node_modules/opencode.json", "no mover\n");
    write_file(&repo, "node_modules/.env", "NM=1\n");
    symlink("normal.txt", repo.join("enlace-interno")).unwrap();
    symlink(outside.join("secreto.txt"), repo.join("enlace-fuera")).unwrap();
    symlink("noexiste", repo.join("enlace-roto")).unwrap();
    symlink(".env", repo.join("enlace-env")).unwrap();
    symlink("nested/.opencode/config.json", repo.join("enlace-opencode")).unwrap();
    symlink("enlace-fuera", repo.join("enlace-b")).unwrap();
    symlink("enlace-b", repo.join("enlace-a")).unwrap();
    symlink("sub/../.env", repo.join("enlace-dotdot")).unwrap();
    symlink(&outside, repo.join("enlace-dir-fuera")).unwrap();
    commit_all(&repo, "inicial");

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    ws.shield().unwrap();

    assert!(!work.join(".git").exists());
    assert!(work.join("normal.txt").exists());
    assert!(work.join("sub/archivo.txt").exists());
    assert_eq!(
        fs::read_to_string(work.join("node_modules/opencode.json")).unwrap(),
        "no mover\n"
    );
    for gone in [
        ".env",
        ".env.example",
        "sub/.env",
        "node_modules/.env",
        "opencode.json",
        "opencode.jsonc",
        "nested/opencode.json",
        ".mcp.json",
        "nested/.opencode",
        "enlace-fuera",
        "enlace-roto",
        "enlace-env",
        "enlace-opencode",
        "enlace-b",
        "enlace-a",
        "enlace-dotdot",
        "enlace-dir-fuera",
    ] {
        assert!(
            fs::symlink_metadata(work.join(gone)).is_err(),
            "{gone} debería estar apartado"
        );
    }
    assert!(fs::symlink_metadata(work.join("enlace-interno")).is_ok());
    assert_eq!(
        fs::read_link(work.join("enlace-interno")).unwrap(),
        PathBuf::from("normal.txt")
    );
    assert_eq!(
        fs::read_to_string(outside.join("secreto.txt")).unwrap(),
        "afuera\n"
    );

    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(ws.root.join("shield.json")).unwrap()).unwrap();
    let entries = json.as_array().unwrap();
    let find = |path: &str| {
        entries
            .iter()
            .find(|entry| entry["path"].as_str() == Some(path))
            .unwrap_or_else(|| panic!("falta {path} en shield.json"))
    };
    let moved_opencode = find("nested/.opencode");
    assert_eq!(moved_opencode["kind"].as_str(), Some("moved"));
    let stored = moved_opencode["stored"].as_str().unwrap();
    assert!(ws.root.join(stored).is_dir());
    assert!(entries
        .iter()
        .all(|entry| entry["path"].as_str() != Some("nested/.opencode/config.json")));
    assert!(entries
        .iter()
        .all(|entry| entry["path"].as_str() != Some("node_modules/opencode.json")));
    assert_eq!(find("node_modules/.env")["kind"].as_str(), Some("moved"));
    assert_eq!(find("enlace-fuera")["kind"].as_str(), Some("link"));
    assert!(find("enlace-fuera")["target"].as_str().is_some());
    assert!(entries.iter().all(|entry| match entry["kind"].as_str() {
        Some("moved") => ws.root.join(entry["stored"].as_str().unwrap()).exists(),
        Some("link") => entry["target"].as_str().is_some(),
        _ => false,
    }));

    ws.shield().unwrap();
    assert!(ws.root.join("shield.json").exists());
    assert!(!work.join(".git").exists());
    assert!(!work.join(".env").exists());
    ws.unshield().unwrap();

    assert!(fs::symlink_metadata(work.join(".git"))
        .unwrap()
        .file_type()
        .is_file());
    assert_eq!(
        fs::read_to_string(work.join(".env")).unwrap(),
        "SECRETO=1\n"
    );
    assert_eq!(
        fs::read_to_string(work.join(".env.example")).unwrap(),
        "EJEMPLO=1\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("sub/.env")).unwrap(),
        "SUB=1\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("node_modules/.env")).unwrap(),
        "NM=1\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("opencode.json")).unwrap(),
        "{}\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("nested/.opencode/config.json")).unwrap(),
        "{}\n"
    );
    assert_eq!(
        fs::read_link(work.join("enlace-fuera")).unwrap(),
        outside.join("secreto.txt")
    );
    assert_eq!(
        fs::read_link(work.join("enlace-roto")).unwrap(),
        PathBuf::from("noexiste")
    );
    assert_eq!(
        fs::read_link(work.join("enlace-env")).unwrap(),
        PathBuf::from(".env")
    );
    assert_eq!(
        fs::read_link(work.join("enlace-a")).unwrap(),
        PathBuf::from("enlace-b")
    );
    assert_eq!(
        fs::read_link(work.join("enlace-dotdot")).unwrap(),
        PathBuf::from("sub/../.env")
    );
    assert_eq!(
        fs::read_link(work.join("enlace-dir-fuera")).unwrap(),
        outside
    );
    assert!(!ws.root.join("shield.json").exists());
    assert!(!ws.root.join("hidden").exists());
    ws.unshield().unwrap();
    assert!(work.join(".env").exists());
}

#[tokio::test]
async fn unshield_tras_shield_interrumpido_en_cada_paso() {
    let tmp = tempdir().unwrap();
    let repo = base_repo(tmp.path());
    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();

    // shield.json escrito, nada movido todavía.
    fs::remove_file(work.join(".git")).unwrap();
    write_file(&work, "f1.txt", "uno\n");
    symlink("f1.txt", work.join("enlace")).unwrap();
    write_file(
        &ws.root,
        "shield.json",
        r#"[{"path":"f1.txt","kind":"moved","stored":"hidden/0"},{"path":"enlace","kind":"link","target":"f1.txt"}]"#,
    );
    ws.unshield().unwrap();
    assert_eq!(fs::read_to_string(work.join("f1.txt")).unwrap(), "uno\n");
    assert_eq!(
        fs::read_link(work.join("enlace")).unwrap(),
        PathBuf::from("f1.txt")
    );
    assert!(fs::symlink_metadata(work.join(".git"))
        .unwrap()
        .file_type()
        .is_file());
    assert!(!ws.root.join("shield.json").exists());

    // A mitad: f2 ya movido, f3 todavía en su sitio.
    write_file(&work, "f2.txt", "dos\n");
    write_file(&work, "f3.txt", "tres\n");
    write_file(&ws.root, "hidden/0", "dos\n");
    fs::remove_file(work.join("f2.txt")).unwrap();
    fs::remove_file(work.join(".git")).unwrap();
    write_file(
        &ws.root,
        "shield.json",
        r#"[{"path":"f2.txt","kind":"moved","stored":"hidden/0"},{"path":"f3.txt","kind":"moved","stored":"hidden/1"}]"#,
    );
    ws.unshield().unwrap();
    assert_eq!(fs::read_to_string(work.join("f2.txt")).unwrap(), "dos\n");
    assert_eq!(fs::read_to_string(work.join("f3.txt")).unwrap(), "tres\n");
    assert!(!ws.root.join("hidden").exists());
    assert!(!ws.root.join("shield.json").exists());
}

#[tokio::test]
async fn unshield_no_pierde_originales_ni_sigue_enlaces() {
    let tmp = tempdir().unwrap();
    let repo = base_repo(tmp.path());
    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    let outside = tmp.path().join("outside");
    write_file(&outside, "file.txt", "afuera\n");
    write_file(&outside, "target.txt", "fuera\n");
    write_file(&outside, "normal.txt", "afuera-normal\n");

    // Original en hidden/0; el agente convirtió docs en un enlace a outside.
    write_file(&ws.root, "hidden/0", "original docs\n");
    write_file(&ws.root, "hidden/1", "original secreto\n");
    write_file(
        &ws.root,
        "shield.json",
        r#"[{"path":"docs/file.txt","kind":"moved","stored":"hidden/0"},{"path":"secreto.txt","kind":"moved","stored":"hidden/1"},{"path":"enlace","kind":"link","target":"normal.txt"}]"#,
    );
    fs::remove_dir_all(work.join("docs")).unwrap();
    symlink(&outside, work.join("docs")).unwrap();
    symlink(outside.join("target.txt"), work.join("secreto.txt")).unwrap();
    write_file(&work, "enlace", "intruso\n");
    fs::remove_file(work.join(".git")).unwrap();

    ws.unshield().unwrap();
    assert!(!fs::symlink_metadata(work.join("docs"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_to_string(work.join("docs/file.txt")).unwrap(),
        "original docs\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("secreto.txt")).unwrap(),
        "original secreto\n"
    );
    assert_eq!(
        fs::read_link(work.join("enlace")).unwrap(),
        PathBuf::from("normal.txt")
    );
    assert_eq!(
        fs::read_to_string(outside.join("file.txt")).unwrap(),
        "afuera\n"
    );
    assert_eq!(
        fs::read_to_string(outside.join("target.txt")).unwrap(),
        "fuera\n"
    );

    // Estado parcial de unshield: un stored ya restaurado y otro pendiente.
    write_file(&work, "parcial-a.txt", "a\n");
    write_file(&ws.root, "hidden/1", "b\n");
    write_file(
        &ws.root,
        "shield.json",
        r#"[{"path":"parcial-a.txt","kind":"moved","stored":"hidden/0"},{"path":"parcial-b.txt","kind":"moved","stored":"hidden/1"}]"#,
    );
    ws.unshield().unwrap();
    assert_eq!(
        fs::read_to_string(work.join("parcial-a.txt")).unwrap(),
        "a\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("parcial-b.txt")).unwrap(),
        "b\n"
    );
    ws.unshield().unwrap();
    assert_eq!(
        fs::read_to_string(work.join("parcial-a.txt")).unwrap(),
        "a\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("parcial-b.txt")).unwrap(),
        "b\n"
    );
}

#[tokio::test]
async fn sanitize_edits_deshace_rutas_protegidas_y_enlaces() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "openspec/changes/cambio/spec.md", "original\n");
    write_file(&repo, "openspec/tasks.md", "tareas\n");
    write_file(&repo, "opencode.json", "config\n");
    write_file(&repo, ".opencode/plugin.js", "plugin\n");
    write_file(&repo, ".mcp.json", "mcp\n");
    write_file(&repo, "src/app.txt", "app\n");
    write_file(&repo, "src/otro.txt", "otro\n");
    write_file(&repo, ".gitignore", "openspec/ignorado.md\n");
    symlink("app.txt", repo.join("src/enlace")).unwrap();
    symlink("app.txt", repo.join("src/enlace2")).unwrap();
    commit_all(&repo, "inicial");
    let base = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    let outside = tmp.path().join("outside");
    write_file(&outside, "app.txt", "afuera\n");

    write_file(&work, "openspec/changes/cambio/spec.md", "cambiada\n");
    fs::remove_file(work.join("openspec/tasks.md")).unwrap();
    write_file(&work, "openspec/nuevo.md", "nuevo\n");
    write_file(&work, "openspec/carpeta/nuevo.md", "nuevo\n");
    write_file(&work, "openspec/ignorado.md", "ignorado\n");
    write_file(&work, "opencode.json", "hostil\n");
    fs::remove_file(work.join(".opencode/plugin.js")).unwrap();
    write_file(&work, ".opencode/nuevo.js", "hostil\n");
    write_file(&work, "sub/opencode.jsonc", "hostil\n");
    write_file(&work, "sub/.mcp.json", "hostil\n");
    write_file(&work, "sub/.opencode/x.js", "hostil\n");
    write_file(&work, "node_modules/opencode.json", "exento\n");
    write_file(&work, ".env", "SECRETO=no-tocar\n");
    write_file(&work, "src/nuevo.txt", "conservar\n");
    symlink(outside.join("app.txt"), work.join("src/enlace-nuevo")).unwrap();
    fs::remove_file(work.join("src/enlace")).unwrap();
    symlink(outside.join("app.txt"), work.join("src/enlace")).unwrap();
    fs::remove_file(work.join("src/enlace2")).unwrap();
    write_file(&work, "src/enlace2", "reemplazo\n");
    fs::remove_file(work.join("src/app.txt")).unwrap();
    symlink(outside.join("app.txt"), work.join("src/app.txt")).unwrap();

    let warnings = ws.sanitize_edits().await.unwrap();

    assert_eq!(
        fs::read_to_string(work.join("openspec/changes/cambio/spec.md")).unwrap(),
        "original\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("openspec/tasks.md")).unwrap(),
        "tareas\n"
    );
    assert!(!work.join("openspec/nuevo.md").exists());
    assert!(!work.join("openspec/carpeta/nuevo.md").exists());
    assert_eq!(
        fs::read_to_string(work.join("openspec/ignorado.md")).unwrap(),
        "ignorado\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("opencode.json")).unwrap(),
        "config\n"
    );
    assert_eq!(
        fs::read_to_string(work.join(".opencode/plugin.js")).unwrap(),
        "plugin\n"
    );
    assert!(!work.join(".opencode/nuevo.js").exists());
    assert!(!work.join("sub/opencode.jsonc").exists());
    assert!(!work.join("sub/.mcp.json").exists());
    assert!(!work.join("sub/.opencode").exists());
    assert_eq!(fs::read_to_string(work.join(".mcp.json")).unwrap(), "mcp\n");
    assert_eq!(
        fs::read_to_string(work.join("node_modules/opencode.json")).unwrap(),
        "exento\n"
    );
    assert_eq!(
        fs::read_to_string(work.join(".env")).unwrap(),
        "SECRETO=no-tocar\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("src/nuevo.txt")).unwrap(),
        "conservar\n"
    );
    assert!(fs::symlink_metadata(work.join("src/enlace-nuevo")).is_err());
    assert_eq!(
        fs::read_link(work.join("src/enlace")).unwrap(),
        PathBuf::from("app.txt")
    );
    assert_eq!(
        fs::read_link(work.join("src/enlace2")).unwrap(),
        PathBuf::from("app.txt")
    );
    assert!(!fs::symlink_metadata(work.join("src/app.txt"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_to_string(work.join("src/app.txt")).unwrap(),
        "app\n"
    );
    assert_eq!(
        fs::read_to_string(outside.join("app.txt")).unwrap(),
        "afuera\n"
    );
    let warning_paths: Vec<&str> = warnings
        .iter()
        .map(|warning| {
            warning
                .split_once(": ")
                .map_or(warning.as_str(), |(_, path)| path)
        })
        .collect();
    for expected in [
        "openspec/changes/cambio/spec.md",
        "openspec/tasks.md",
        "openspec/nuevo.md",
        "openspec/carpeta/nuevo.md",
        "opencode.json",
        ".opencode/plugin.js",
        ".opencode/nuevo.js",
        "sub/opencode.jsonc",
        "sub/.mcp.json",
        "src/enlace-nuevo",
        "src/enlace",
        "src/enlace2",
        "src/app.txt",
    ] {
        let count = warning_paths
            .iter()
            .filter(|path| **path == expected)
            .count();
        assert_eq!(count, 1, "aviso único para {expected}: {warnings:?}");
    }
    assert!(warning_paths.iter().all(|path| *path != ".env"));
    assert!(warning_paths.iter().all(|path| *path != "src/nuevo.txt"));
    assert!(warning_paths
        .iter()
        .all(|path| !path.starts_with("node_modules")));

    let changed = ws.changed_files().await.unwrap();
    let map: BTreeMap<String, ChangeStatus> = changed
        .into_iter()
        .map(|file| (file.path, file.status))
        .collect();
    assert_eq!(map.get("src/nuevo.txt"), Some(&ChangeStatus::Added));
    assert_eq!(map.get("src/app.txt"), None);
    assert_eq!(map.get("openspec/nuevo.md"), None);
    let _ = base;
}

#[tokio::test]
async fn un_archivo_seguido_e_ignorado_no_parece_borrado() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, ".gitignore", ".env\ngenerado.txt\n");
    write_file(&repo, ".env", "CLAVE=1\n");
    write_file(&repo, "generado.txt", "uno\n");
    commit_all(&repo, "inicial");
    git_ok(&repo, &["add", "-f", ".env", "generado.txt"]);
    commit_all(&repo, "seguidos e ignorados");

    let (ws, info) = create_workspace(tmp.path(), &repo).await;
    ws.shield().unwrap();
    ws.unshield().unwrap();
    assert!(work_files(&ws).await.is_empty());
    assert!(ws.diff(&info.base_commit).await.unwrap().files.is_empty());

    write_file(&ws.work(), "generado.txt", "dos\n");
    let changed = work_files(&ws).await;
    assert_eq!(changed.len(), 1);
    assert_eq!(changed.get("generado.txt"), Some(&ChangeStatus::Modified));
    ws.commit("cambio").await.unwrap();
    let diff = ws.diff(&info.base_commit).await.unwrap();
    assert_eq!(diff.files.len(), 1);
    assert!(diff.patch.contains("+dos"));

    fs::remove_file(ws.work().join("generado.txt")).unwrap();
    let removed = work_files(&ws).await;
    assert_eq!(removed.get("generado.txt"), Some(&ChangeStatus::Deleted));
}

#[tokio::test]
async fn changed_files_commit_diff_y_read_tracked_con_rutas_especiales() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    write_file(&repo, "borrar.txt", "borrar\n");
    write_file(&repo, "carpeta con espacios/ñandú.txt", "tilde\n");
    write_file(&repo, "raro [x]*.txt", "glob\n");
    write_file(&repo, "script.sh", "#!/bin/sh\nexit 0\n");
    fs::set_permissions(repo.join("script.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    symlink("a.txt", repo.join("enlace")).unwrap();
    commit_all(&repo, "inicial");
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    let (ws, info) = create_workspace(tmp.path(), &repo).await;
    assert_eq!(info.base_commit, initial);
    assert!(ws.changed_files().await.unwrap().is_empty());

    assert_eq!(
        ws.read_tracked("carpeta con espacios/ñandú.txt")
            .await
            .unwrap(),
        Some(b"tilde\n".to_vec())
    );
    assert_eq!(
        ws.read_tracked("raro [x]*.txt").await.unwrap(),
        Some(b"glob\n".to_vec())
    );
    assert_eq!(ws.read_tracked("raro*.txt").await.unwrap(), None);
    assert_eq!(ws.read_tracked("enlace").await.unwrap(), None);
    assert_eq!(ws.read_tracked("carpeta con espacios").await.unwrap(), None);
    assert_eq!(ws.read_tracked("noexiste.txt").await.unwrap(), None);
    assert_eq!(
        ws.read_tracked("script.sh").await.unwrap(),
        Some(b"#!/bin/sh\nexit 0\n".to_vec())
    );

    write_file(&ws.work(), "a.txt", "dos\n");
    fs::remove_file(ws.work().join("borrar.txt")).unwrap();
    fs::rename(
        ws.work().join("raro [x]*.txt"),
        ws.work().join("renombrado [y]*.txt"),
    )
    .unwrap();
    write_file(&ws.work(), "nuevo [z].txt", "nuevo\n");
    let map = work_files(&ws).await;
    assert_eq!(map.get("a.txt"), Some(&ChangeStatus::Modified));
    assert_eq!(map.get("borrar.txt"), Some(&ChangeStatus::Deleted));
    assert_eq!(map.get("renombrado [y]*.txt"), Some(&ChangeStatus::Renamed));
    assert!(!map.contains_key("raro [x]*.txt"));
    assert_eq!(map.get("nuevo [z].txt"), Some(&ChangeStatus::Added));
    assert_eq!(map.len(), 4);

    let tree_before = ws.head_tree().await.unwrap();
    assert_eq!(
        tree_before,
        git_ok(&ws.work(), &["rev-parse", "HEAD^{tree}"]).trim()
    );
    let new_commit = ws.commit("cambios").await.unwrap();
    assert_ne!(new_commit, initial);
    let tree_after = ws.head_tree().await.unwrap();
    assert_ne!(tree_after, tree_before);
    assert_eq!(
        ws.commit("vacío").await.unwrap(),
        new_commit,
        "sin cambios devuelve HEAD sin commit vacío"
    );
    assert_eq!(
        git_ok(&ws.work(), &["rev-list", "--count", "HEAD"]).trim(),
        "2"
    );
    assert!(ws.changed_files().await.unwrap().is_empty());
    assert_eq!(
        ws.read_tracked("renombrado [y]*.txt").await.unwrap(),
        Some(b"glob\n".to_vec())
    );
    assert_eq!(ws.read_tracked("raro [x]*.txt").await.unwrap(), None);

    let diff = ws.diff(&initial).await.unwrap();
    let diff_map: BTreeMap<String, ChangeStatus> = diff
        .files
        .into_iter()
        .map(|file| (file.path, file.status))
        .collect();
    assert_eq!(diff_map.get("a.txt"), Some(&ChangeStatus::Modified));
    assert_eq!(diff_map.get("borrar.txt"), Some(&ChangeStatus::Deleted));
    assert_eq!(
        diff_map.get("renombrado [y]*.txt"),
        Some(&ChangeStatus::Renamed)
    );
    assert_eq!(diff_map.get("nuevo [z].txt"), Some(&ChangeStatus::Added));
    assert_eq!(diff_map.len(), 4);
    assert!(diff.patch.contains("dos"));
    assert!(diff.patch.contains("nuevo"));
}

#[tokio::test]
async fn reset_y_discard_conservan_ignorados_y_quitan_repo_anidado() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, ".gitignore", "ignorado/\n");
    write_file(&repo, "a.txt", "original\n");
    write_file(&repo, "b.txt", "be\n");
    commit_all(&repo, "inicial");
    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();

    write_file(&work, "a.txt", "modificado\n");
    write_file(&work, "sin-seguimiento.txt", "nuevo\n");
    write_file(&work, "ignorado/archivo.txt", "ignorado\n");
    let nested = work.join("anidado");
    init_repo(&nested, "main");
    write_file(&nested, "dentro.txt", "dentro\n");
    let discarded = ws.reset("HEAD").await.unwrap();
    assert!(discarded.contains(&"a.txt".to_string()));
    assert!(discarded.contains(&"sin-seguimiento.txt".to_string()));
    assert!(discarded.contains(&"anidado".to_string()));
    assert_eq!(
        fs::read_to_string(work.join("a.txt")).unwrap(),
        "original\n"
    );
    assert!(!work.join("sin-seguimiento.txt").exists());
    assert!(!work.join("anidado").exists());
    assert_eq!(
        fs::read_to_string(work.join("ignorado/archivo.txt")).unwrap(),
        "ignorado\n"
    );

    write_file(&work, "a.txt", "etapa\n");
    ws.stage_all().await.unwrap();
    write_file(&work, "a.txt", "sin-etapa\n");
    write_file(&work, "sin-seguimiento.txt", "nuevo\n");
    write_file(&work, "ignorado/otro.txt", "sigue\n");
    let nested2 = work.join("anidado2");
    init_repo(&nested2, "main");
    write_file(&nested2, "dentro.txt", "dentro\n");
    ws.discard_unstaged().await.unwrap();
    assert_eq!(fs::read_to_string(work.join("a.txt")).unwrap(), "etapa\n");
    assert!(!work.join("sin-seguimiento.txt").exists());
    assert!(!work.join("anidado2").exists());
    assert_eq!(
        fs::read_to_string(work.join("ignorado/otro.txt")).unwrap(),
        "sigue\n"
    );

    let discarded = ws.reset("HEAD").await.unwrap();
    assert!(discarded.contains(&"a.txt".to_string()));
    assert_eq!(
        fs::read_to_string(work.join("a.txt")).unwrap(),
        "original\n"
    );
    assert!(work.join("ignorado/otro.txt").exists());
    let _ = git_ok(&work, &["status", "--porcelain"]);
}

#[tokio::test]
async fn entrega_rama_ocupada_y_reintento() {
    let tmp = tempdir().unwrap();
    let repo = base_repo(tmp.path());
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    write_file(&ws.work(), "a.txt", "entregado\n");
    let delivered = ws.commit("entrega").await.unwrap();

    git_ok(&repo, &["branch", "harness/1", &initial]);
    let before = snapshot_repo(&repo);
    let err = ws.deliver(&repo, "harness/1").await.unwrap_err();
    match err {
        WorkspaceError::BranchExists(name) => assert_eq!(name, "harness/1"),
        other => panic!("error inesperado: {other}"),
    }
    assert_eq!(snapshot_repo(&repo), before);
    assert_eq!(
        git_ok(&repo, &["rev-parse", "refs/heads/harness/1"])
            .trim()
            .to_string(),
        initial
    );

    git_ok(&repo, &["branch", "-D", "harness/1"]);
    ws.deliver(&repo, "harness/1").await.unwrap();
    assert_eq!(
        git_ok(&repo, &["rev-parse", "refs/heads/harness/1"])
            .trim()
            .to_string(),
        delivered
    );
    let after = snapshot_repo(&repo);
    ws.deliver(&repo, "harness/1").await.unwrap();
    assert_eq!(snapshot_repo(&repo), after);
}

#[tokio::test]
async fn ajustes_globales_hostiles_no_afectan_a_la_copia() {
    let tmp = tempdir().unwrap();
    let marker = tmp.path().join("external-called");
    let script = tmp.path().join("external.sh");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let config = tmp.path().join("gitconfig");
    let content = format!(
        "[status]\n\tshowUntrackedFiles = no\n[diff]\n\texternal = {}\n[commit]\n\tgpgsign = true\n",
        script.display()
    );
    fs::write(&config, &content).unwrap();
    fs::write(tmp.path().join(".gitconfig"), &content).unwrap();

    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .arg("hostile_global_config_child")
        .arg("--exact")
        .arg("--nocapture")
        .env("HARNESS_WORKSPACE_CHILD", "hostile")
        .env("HOME", tmp.path())
        .env("GIT_CONFIG_GLOBAL", &config)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "el hijo falló:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!marker.exists(), "git diff external no debió ejecutarse");
}

#[tokio::test]
async fn hostile_global_config_child() {
    if std::env::var("HARNESS_WORKSPACE_CHILD").ok().as_deref() != Some("hostile") {
        return;
    }
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    commit_all(&repo, "inicial");
    write_file(&repo, "sucio.txt", "sin commit\n");
    let before = snapshot_repo(&repo);

    let (ws, info) = create_workspace(tmp.path(), &repo).await;
    assert!(info.dirty, "status debe ver el archivo sin seguimiento");
    assert_eq!(snapshot_repo(&repo), before);

    write_file(&ws.work(), "a.txt", "modificado\n");
    write_file(&ws.work(), "nuevo.txt", "nuevo\n");
    let map = work_files(&ws).await;
    assert_eq!(map.get("a.txt"), Some(&ChangeStatus::Modified));
    assert_eq!(map.get("nuevo.txt"), Some(&ChangeStatus::Added));

    let diff = ws.diff("HEAD").await.unwrap();
    assert!(diff.patch.is_empty());
    assert_eq!(diff.commit, before.head);
    assert!(!tmp.path().join("external-called").exists());

    let committed = ws.commit("cambio").await.unwrap();
    assert_ne!(committed, before.head);
    assert!(ws.changed_files().await.unwrap().is_empty());
    let diff = ws.diff(&before.head).await.unwrap();
    assert_eq!(diff.commit, committed);
    assert!(diff.patch.contains("modificado"));
    assert!(diff.patch.contains("nuevo"));
    assert!(!tmp.path().join("external-called").exists());
}

#[tokio::test]
async fn identidad_por_defecto_si_origen_no_configura() {
    let tmp = tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .arg("default_identity_child")
        .arg("--exact")
        .arg("--nocapture")
        .env("HARNESS_WORKSPACE_CHILD", "identity")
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
async fn default_identity_child() {
    if std::env::var("HARNESS_WORKSPACE_CHILD").ok().as_deref() != Some("identity") {
        return;
    }
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    git_ok(&repo, &["init", "-q", "-b", "main"]);
    write_file(&repo, "a.txt", "uno\n");
    git_ok(&repo, &["add", "-A"]);
    git_ok(
        &repo,
        &[
            "-c",
            "user.name=Original",
            "-c",
            "user.email=orig@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "inicial",
        ],
    );
    assert!(!run_git(&repo, &["config", "--get", "user.name"])
        .status
        .success());

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    write_file(&ws.work(), "a.txt", "cambio\n");
    ws.commit("cambio").await.unwrap();
    let log = git_ok(&ws.work(), &["log", "-1", "--format=%an <%ae>|%cn <%ce>"]);
    assert_eq!(
        log.trim(),
        "Harness OpenSpec <harness@localhost>|Harness OpenSpec <harness@localhost>"
    );
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[tokio::test]
async fn create_no_borra_raiz_con_archivo_ajeno() {
    let tmp = tempdir().unwrap();
    let repo = base_repo(tmp.path());
    let before = snapshot_repo(&repo);
    let root = tmp.path().join("raiz-ajena");
    write_file(&root, "git/resto.txt", "viejo\n");
    write_file(&root, "work/tambien.txt", "tambien\n");
    write_file(&root, "ajeno.txt", "no tocar\n");

    let err = create_no_cancel(&root, &repo, "main", "harness/1")
        .await
        .unwrap_err();
    assert!(matches!(err, WorkspaceError::Io(_)));
    assert_eq!(
        fs::read_to_string(root.join("ajeno.txt")).unwrap(),
        "no tocar\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("git/resto.txt")).unwrap(),
        "viejo\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("work/tambien.txt")).unwrap(),
        "tambien\n"
    );
    assert_eq!(snapshot_repo(&repo), before);
}

#[tokio::test]
async fn sanitize_conserva_ignorados_y_resuelve_enlaces_y_anidados() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, ".gitignore", "ui/node_modules/\nignorado/\n");
    write_file(&repo, "dir/archivo.txt", "original\n");
    write_file(&repo, "src/app.txt", "app\n");
    commit_all(&repo, "inicial");

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    let outside = tmp.path().join("outside");
    write_file(&outside, "archivo.txt", "afuera\n");
    write_file(&outside, "app.txt", "afuera-app\n");

    fs::create_dir_all(work.join("ui/node_modules/.bin")).unwrap();
    write_file(&work, "ui/node_modules/vitest/v.mjs", "export {};\n");
    symlink("../vitest/v.mjs", work.join("ui/node_modules/.bin/vitest")).unwrap();
    write_file(&work, "ignorado/opencode.json", "config ignorada\n");
    symlink(outside.join("app.txt"), work.join("src/enlace-nuevo")).unwrap();

    fs::remove_dir_all(work.join("dir")).unwrap();
    symlink(&outside, work.join("dir")).unwrap();

    let nested_protected = work.join("openspec/anidado");
    init_repo(&nested_protected, "main");
    write_file(&nested_protected, "dentro.txt", "dentro\n");
    let nested_free = work.join("libre/anidado");
    init_repo(&nested_free, "main");
    write_file(&nested_free, "dentro.txt", "libre\n");

    let warnings = ws.sanitize_edits().await.unwrap();

    assert_eq!(
        fs::read_link(work.join("ui/node_modules/.bin/vitest")).unwrap(),
        PathBuf::from("../vitest/v.mjs")
    );
    assert_eq!(
        fs::read_to_string(work.join("ignorado/opencode.json")).unwrap(),
        "config ignorada\n"
    );
    assert!(fs::symlink_metadata(work.join("src/enlace-nuevo")).is_err());

    let dir_meta = fs::symlink_metadata(work.join("dir")).unwrap();
    assert!(dir_meta.file_type().is_dir());
    assert_eq!(
        fs::read_to_string(work.join("dir/archivo.txt")).unwrap(),
        "original\n"
    );
    assert_eq!(
        fs::read_to_string(outside.join("archivo.txt")).unwrap(),
        "afuera\n"
    );
    assert_eq!(
        fs::read_to_string(outside.join("app.txt")).unwrap(),
        "afuera-app\n"
    );

    assert!(!work.join("openspec/anidado").exists());
    assert_eq!(
        fs::read_to_string(work.join("libre/anidado/dentro.txt")).unwrap(),
        "libre\n"
    );

    let warning_paths: Vec<&str> = warnings
        .iter()
        .map(|warning| {
            warning
                .split_once(": ")
                .map_or(warning.as_str(), |(_, path)| path)
        })
        .collect();
    assert!(warning_paths.contains(&"src/enlace-nuevo"));
    assert!(warning_paths.contains(&"openspec/anidado"));
    assert!(warning_paths.contains(&"dir"));
}

#[tokio::test]
async fn nombres_protegidos_sin_distinguir_mayusculas() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "OpenSpec/cambio.md", "original\n");
    write_file(&repo, ".ENV", "SECRETO=1\n");
    write_file(&repo, "OpenCode.json", "config\n");
    write_file(&repo, ".OpenCode/plugin.js", "plugin\n");
    write_file(&repo, "sub/.Mcp.json", "mcp\n");
    commit_all(&repo, "inicial");

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    write_file(&work, "NODE_MODULES/OpenCode.json", "exento\n");
    write_file(&work, "NODE_MODULES/.ENV", "nm\n");

    ws.shield().unwrap();
    for gone in [
        ".ENV",
        "OpenCode.json",
        ".OpenCode",
        "sub/.Mcp.json",
        "NODE_MODULES/.ENV",
    ] {
        assert!(
            fs::symlink_metadata(work.join(gone)).is_err(),
            "{gone} debería estar apartado"
        );
    }
    assert_eq!(
        fs::read_to_string(work.join("NODE_MODULES/OpenCode.json")).unwrap(),
        "exento\n"
    );
    ws.unshield().unwrap();
    assert_eq!(
        fs::read_to_string(work.join(".ENV")).unwrap(),
        "SECRETO=1\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("OpenCode.json")).unwrap(),
        "config\n"
    );
    assert_eq!(
        fs::read_to_string(work.join(".OpenCode/plugin.js")).unwrap(),
        "plugin\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("sub/.Mcp.json")).unwrap(),
        "mcp\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("NODE_MODULES/.ENV")).unwrap(),
        "nm\n"
    );

    write_file(&work, "OpenSpec/cambio.md", "cambiada\n");
    write_file(&work, "OpenSpec/nuevo.md", "nuevo\n");
    write_file(&work, "OpenCode.json", "hostil\n");
    write_file(&work, "sub/.OpenCode/x.js", "hostil\n");
    let warnings = ws.sanitize_edits().await.unwrap();
    assert_eq!(
        fs::read_to_string(work.join("OpenSpec/cambio.md")).unwrap(),
        "original\n"
    );
    assert!(!work.join("OpenSpec/nuevo.md").exists());
    assert_eq!(
        fs::read_to_string(work.join("OpenCode.json")).unwrap(),
        "config\n"
    );
    assert!(!work.join("sub/.OpenCode/x.js").exists());
    assert_eq!(
        fs::read_to_string(work.join("NODE_MODULES/OpenCode.json")).unwrap(),
        "exento\n"
    );
    let warning_paths: Vec<&str> = warnings
        .iter()
        .map(|warning| {
            warning
                .split_once(": ")
                .map_or(warning.as_str(), |(_, path)| path)
        })
        .collect();
    for expected in [
        "OpenSpec/cambio.md",
        "OpenSpec/nuevo.md",
        "OpenCode.json",
        "sub/.OpenCode/x.js",
    ] {
        assert!(
            warning_paths.contains(&expected),
            "falta aviso para {expected}: {warnings:?}"
        );
    }
}

#[tokio::test]
async fn origen_no_hereda_git_env_hostil() {
    let tmp = tempdir().unwrap();
    let hostile = tmp.path().join("hostil");
    init_repo(&hostile, "main");
    write_file(&hostile, "a.txt", "hostil\n");
    commit_all(&hostile, "hostil");
    write_file(&hostile, "sucio-hostil.txt", "sucio\n");

    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .arg("git_env_hostil_child")
        .arg("--exact")
        .arg("--nocapture")
        .env("HARNESS_WORKSPACE_CHILD", "git-env")
        .env("HOME", tmp.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_DIR", hostile.join(".git"))
        .env("GIT_WORK_TREE", &hostile)
        .env("GIT_INDEX_FILE", hostile.join(".git/index"))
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
async fn git_env_hostil_child() {
    if std::env::var("HARNESS_WORKSPACE_CHILD").ok().as_deref() != Some("git-env") {
        return;
    }
    let hostile_path =
        PathBuf::from(std::env::var_os("GIT_WORK_TREE").expect("GIT_WORK_TREE hostil"));
    let hostile_before = snapshot_repo(&hostile_path);

    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "origen\n");
    commit_all(&repo, "origen");
    let before = snapshot_repo(&repo);

    let (ws, info) = create_no_cancel(tmp.path().join("workspace"), &repo, "main", "harness/1")
        .await
        .expect("crear copia");
    let create_ok = info.base_commit == before.head && !info.dirty;

    write_file(&ws.work(), "a.txt", "cambio\n");
    let committed = ws.commit("cambio").await.unwrap();
    let deliver_result = ws.deliver(&repo, "harness/1").await;

    let branch = run_git(&repo, &["rev-parse", "--verify", "refs/heads/harness/1"]);
    let source_branch_ok =
        branch.status.success() && String::from_utf8_lossy(&branch.stdout).trim() == committed;
    let after = snapshot_repo(&repo);
    let source_ok = after.head == before.head
        && after.branch == before.branch
        && after.config == before.config
        && after.index == before.index
        && after.status == before.status
        && after.files == before.files;
    let hostile_after = snapshot_repo(&hostile_path);

    assert!(create_ok, "create leyó el repositorio hostil: {info:?}");
    assert!(deliver_result.is_ok(), "deliver falló: {deliver_result:?}");
    assert!(
        source_branch_ok,
        "la rama no se creó en el origen: {}",
        String::from_utf8_lossy(&branch.stderr)
    );
    assert!(source_ok, "el origen cambió más de lo esperado");
    assert_eq!(
        hostile_after, hostile_before,
        "deliver tocó el repositorio hostil"
    );
}

#[tokio::test]
async fn entrega_fetch_respeta_configuracion_del_origen() {
    let tmp = tempdir().unwrap();
    let real_git = git_bin();
    let log = tmp.path().join("git-args.log");
    let wrapper_dir = tmp.path().join("bin");
    fs::create_dir_all(&wrapper_dir).unwrap();
    let wrapper = wrapper_dir.join("git");
    let script = format!(
        "#!/bin/sh\n{{\n  printf '@@@\\n'\n  for arg in \"$@\"; do\n    printf '%s\\n' \"$arg\"\n  done\n}} >> {}\nexec {} \"$@\"\n",
        shell_quote(&log.to_string_lossy()),
        shell_quote(&real_git.to_string_lossy())
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let mut path_dirs = vec![wrapper_dir];
    if let Some(existing) = std::env::var_os("PATH") {
        path_dirs.extend(std::env::split_paths(&existing));
    }
    let path = std::env::join_paths(path_dirs).unwrap();

    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .arg("fetch_config_child")
        .arg("--exact")
        .arg("--nocapture")
        .env("HARNESS_WORKSPACE_CHILD", "fetch-config")
        .env("HARNESS_GIT_LOG", &log)
        .env("HOME", tmp.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("PATH", path)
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
async fn fetch_config_child() {
    if std::env::var("HARNESS_WORKSPACE_CHILD").ok().as_deref() != Some("fetch-config") {
        return;
    }
    let log_path = PathBuf::from(std::env::var_os("HARNESS_GIT_LOG").expect("HARNESS_GIT_LOG"));
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    commit_all(&repo, "inicial");
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    git_ok(&repo, &["branch", "otra", initial.as_str()]);
    git_ok(
        &repo,
        &[
            "update-ref",
            "refs/remotes/origin/antigua",
            initial.as_str(),
        ],
    );
    git_ok(&repo, &["config", "fetch.prune", "true"]);
    git_ok(&repo, &["config", "fetch.recurseSubmodules", "true"]);
    let before_refs = git_ok(
        &repo,
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    let before = snapshot_repo(&repo);

    let (ws, _) = create_no_cancel(tmp.path().join("workspace"), &repo, "main", "harness/1")
        .await
        .unwrap();
    write_file(&ws.work(), "a.txt", "cambio\n");
    let committed = ws.commit("cambio").await.unwrap();
    ws.deliver(&repo, "harness/1").await.unwrap();

    let after_refs = git_ok(
        &repo,
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    let expected_new = format!("refs/heads/harness/1 {committed}");
    let mut after_lines: Vec<&str> = after_refs.lines().collect();
    assert!(
        after_lines.contains(&expected_new.as_str()),
        "falta la rama nueva: {after_refs}"
    );
    after_lines.retain(|line| *line != expected_new);
    let mut before_lines: Vec<&str> = before_refs.lines().collect();
    before_lines.sort();
    after_lines.sort();
    assert_eq!(
        after_lines, before_lines,
        "las demás ramas deben seguir intactas"
    );
    let after = snapshot_repo(&repo);
    assert_eq!(after.head, before.head);
    assert_eq!(after.branch, before.branch);
    assert_eq!(after.config, before.config);
    assert_eq!(after.index, before.index);
    assert_eq!(after.status, before.status);
    assert_eq!(after.files, before.files);

    let log = fs::read_to_string(&log_path).unwrap();
    let invocations: Vec<Vec<&str>> = log
        .split("@@@\n")
        .filter(|block| !block.trim().is_empty())
        .map(|block| block.lines().collect())
        .collect();
    let fetch = invocations
        .iter()
        .find(|args| args.contains(&"fetch"))
        .unwrap_or_else(|| panic!("no se registró git fetch: {log}"));
    for required in [
        "--no-prune",
        "--no-recurse-submodules",
        "--no-auto-maintenance",
    ] {
        assert!(
            fetch.contains(&required),
            "falta {required} en fetch: {fetch:?}"
        );
    }
    for config in ["gc.auto=0", "maintenance.auto=false"] {
        assert!(
            fetch.windows(2).any(|pair| pair == ["-c", config]),
            "falta -c {config} en fetch: {fetch:?}"
        );
    }
}

#[tokio::test]
async fn inspect_source_raiz_canonica_ramas_actual_y_sin_modificar() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    commit_all(&repo, "inicial");
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    git_ok(&repo, &["branch", "zeta", &initial]);
    git_ok(&repo, &["branch", "alfa", &initial]);
    let sub = repo.join("sub/carpeta");
    fs::create_dir_all(&sub).unwrap();
    write_file(&repo, "sub/carpeta/sin-seguir.txt", "untracked\n");
    write_file(&repo, "staged.txt", "staged\n");
    git_ok(&repo, &["add", "staged.txt"]);

    let before = snapshot_repo(&repo);
    let info = harness_workspace::inspect_source(&sub).await.unwrap();
    assert_eq!(info.root, fs::canonicalize(&repo).unwrap());
    assert_eq!(info.branches, vec!["alfa", "main", "zeta"]);
    assert_eq!(info.current.as_deref(), Some("main"));
    assert_eq!(snapshot_repo(&repo), before);
}

#[tokio::test]
async fn inspect_source_errores_y_head_suelto() {
    let tmp = tempdir().unwrap();
    let no_repo = tmp.path().join("no-repo");
    fs::create_dir_all(&no_repo).unwrap();
    let err = harness_workspace::inspect_source(&no_repo)
        .await
        .unwrap_err();
    assert!(matches!(err, WorkspaceError::NotARepository(_)), "{err}");

    let vacio = tmp.path().join("vacio");
    init_repo(&vacio, "main");
    let err = harness_workspace::inspect_source(&vacio).await.unwrap_err();
    assert!(matches!(err, WorkspaceError::NoCommits), "{err}");

    let repo = base_repo(tmp.path());
    let bare = tmp.path().join("bare.git");
    git_ok(
        tmp.path(),
        &[
            "clone",
            "--bare",
            "-q",
            repo.to_str().unwrap(),
            bare.to_str().unwrap(),
        ],
    );
    let err = harness_workspace::inspect_source(&bare).await.unwrap_err();
    assert!(matches!(err, WorkspaceError::NotARepository(_)), "{err}");

    let head = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    git_ok(&repo, &["checkout", "-q", "--detach", &head]);
    let index_before = fs::read(repo.join(".git/index")).unwrap();
    let head_file_before = fs::read(repo.join(".git/HEAD")).unwrap();
    let refs_before = git_ok(
        &repo,
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    let info = harness_workspace::inspect_source(&repo).await.unwrap();
    assert_eq!(info.current, None);
    assert_eq!(info.branches, vec!["main"]);
    assert_eq!(info.root, fs::canonicalize(&repo).unwrap());
    assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index_before);
    assert_eq!(fs::read(repo.join(".git/HEAD")).unwrap(), head_file_before);
    assert_eq!(
        git_ok(
            &repo,
            &["for-each-ref", "--format=%(refname) %(objectname)"]
        ),
        refs_before
    );
    let status = run_git(&repo, &["--no-optional-locks", "status", "--porcelain"]);
    assert!(status.status.success());
    assert!(status.stdout.is_empty());
}

#[tokio::test]
async fn inspect_source_admite_worktree_enlazado() {
    let tmp = tempdir().unwrap();
    let repo = base_repo(tmp.path());
    let wt = tmp.path().join("wt");
    git_ok(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "enlazada",
            wt.to_str().unwrap(),
            "main",
        ],
    );
    let sub = wt.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let before = snapshot_repo(&repo);
    let info = harness_workspace::inspect_source(&sub).await.unwrap();
    assert_eq!(info.root, fs::canonicalize(&wt).unwrap());
    assert!(info.branches.contains(&"enlazada".to_string()));
    assert_eq!(info.branches, vec!["enlazada", "main"]);
    assert_eq!(info.current.as_deref(), Some("enlazada"));
    assert_eq!(snapshot_repo(&repo), before);
    let status = run_git(&wt, &["--no-optional-locks", "status", "--porcelain"]);
    assert!(status.status.success());
    assert!(status.stdout.is_empty());
}

#[tokio::test]
async fn diff_compara_commits_ignora_la_carpeta_y_devuelve_el_commit() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    commit_all(&repo, "inicial");
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    let (ws, info) = create_workspace(tmp.path(), &repo).await;
    assert_eq!(info.base_commit, initial);
    write_file(&ws.work(), "a.txt", "dos\n");
    let head = ws.commit("dos").await.unwrap();

    write_file(&ws.work(), "a.txt", "tres sin commit\n");
    write_file(&ws.work(), "sucio.txt", "no va en el diff\n");
    let diff = ws.diff(&initial).await.unwrap();
    assert_eq!(diff.commit, head);
    assert!(diff.patch.contains("-uno"));
    assert!(diff.patch.contains("+dos"));
    assert!(!diff.patch.contains("sucio"));
    assert_eq!(diff.files.len(), 1);
    assert_eq!(diff.files[0].path, "a.txt");
    assert_eq!(diff.files[0].status, ChangeStatus::Modified);

    let empty = ws.diff("HEAD").await.unwrap();
    assert_eq!(empty.commit, head);
    assert!(empty.patch.is_empty());
    assert!(empty.files.is_empty());

    let changed = work_files(&ws).await;
    assert_eq!(changed.get("a.txt"), Some(&ChangeStatus::Modified));
    assert_eq!(changed.get("sucio.txt"), Some(&ChangeStatus::Added));
}

#[tokio::test]
async fn diff_y_changed_files_rellenan_renombrado_solo_anade_binario_y_modo() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, ".gitattributes", "*.js -diff\n");
    write_file(&repo, "test/viejo ñ [x].txt", "linea uno\nlinea dos\n");
    write_file(&repo, "src/solo_anade.js", "const a = 1;\n");
    write_file(&repo, "src/quita.js", "uno\ndos\n");
    write_file(&repo, "src/cambia_modo.js", "base\n");
    write_file(&repo, "bin.dat", "texto\n");
    write_file(&repo, "script.sh", "#!/bin/sh\necho hola\n");
    fs::set_permissions(repo.join("script.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    commit_all(&repo, "inicial");
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    fs::rename(
        work.join("test/viejo ñ [x].txt"),
        work.join("test/nuevo ñ [x].txt"),
    )
    .unwrap();
    write_file(&work, "src/solo_anade.js", "const a = 1;\nconst b = 2;\n");
    write_file(&work, "src/quita.js", "uno\ntres\n");
    write_file(&work, "src/cambia_modo.js", "base\nmas\n");
    fs::set_permissions(
        work.join("src/cambia_modo.js"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    fs::write(work.join("bin.dat"), b"texto\0binario\n").unwrap();
    fs::set_permissions(work.join("script.sh"), fs::Permissions::from_mode(0o644)).unwrap();
    write_file(&work, "nuevo.js", "console.log(1);\n");

    let expected_paths = [
        "bin.dat",
        "nuevo.js",
        "script.sh",
        "src/cambia_modo.js",
        "src/quita.js",
        "src/solo_anade.js",
        "test/nuevo ñ [x].txt",
    ];

    let check = |files: &[harness_workspace::ChangedFile]| {
        let map: BTreeMap<String, harness_workspace::ChangedFile> = files
            .iter()
            .map(|file| (file.path.clone(), file.clone()))
            .collect();
        assert_eq!(map.len(), expected_paths.len(), "{map:?}");
        for path in expected_paths {
            assert!(map.contains_key(path), "falta {path}: {map:?}");
        }
        let renamed = &map["test/nuevo ñ [x].txt"];
        assert_eq!(renamed.status, ChangeStatus::Renamed);
        assert_eq!(renamed.old_path.as_deref(), Some("test/viejo ñ [x].txt"));
        assert!(!renamed.only_additions);
        assert!(!renamed.binary);

        let solo = &map["src/solo_anade.js"];
        assert_eq!(solo.status, ChangeStatus::Modified);
        assert!(solo.only_additions, "{solo:?}");
        assert!(!solo.binary, "{solo:?}");
        assert_eq!(solo.old_path, None);

        let quita = &map["src/quita.js"];
        assert_eq!(quita.status, ChangeStatus::Modified);
        assert!(!quita.only_additions, "{quita:?}");

        let modo = &map["src/cambia_modo.js"];
        assert_eq!(modo.status, ChangeStatus::Modified);
        assert!(!modo.only_additions, "cambio de modo: {modo:?}");

        let script = &map["script.sh"];
        assert_eq!(script.status, ChangeStatus::Modified);
        assert!(!script.only_additions, "solo permisos: {script:?}");

        let binario = &map["bin.dat"];
        assert_eq!(binario.status, ChangeStatus::Modified);
        assert!(binario.binary, "{binario:?}");
        assert!(!binario.only_additions, "{binario:?}");

        let nuevo = &map["nuevo.js"];
        assert_eq!(nuevo.status, ChangeStatus::Added);
        assert!(!nuevo.only_additions, "{nuevo:?}");
    };

    let changed = ws.changed_files().await.unwrap();
    check(&changed);

    let head = ws.commit("cambios").await.unwrap();
    assert!(ws.changed_files().await.unwrap().is_empty());

    let diff = ws.diff(&initial).await.unwrap();
    assert_eq!(diff.commit, head);
    check(&diff.files);
    assert!(
        diff.patch.contains("test/nuevo ñ [x].txt"),
        "{}",
        diff.patch
    );
    assert!(!diff.patch.contains("\\303\\261"), "{}", diff.patch);
    assert!(diff.patch.contains("+const b = 2;"), "{}", diff.patch);
    assert!(diff.patch.contains("+mas"), "{}", diff.patch);
    assert!(diff.patch.contains("Binary files"), "{}", diff.patch);
}

#[tokio::test]
async fn gitattributes_anadido_en_el_cambio_no_oculta_js() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "src/app.js", "const a = 1;\n");
    commit_all(&repo, "inicial");
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    write_file(&ws.work(), ".gitattributes", "*.js -diff\n");
    write_file(&ws.work(), "src/app.js", "const a = 1;\nconst b = 2;\n");

    let changed = ws.changed_files().await.unwrap();
    let app = changed
        .iter()
        .find(|file| file.path == "src/app.js")
        .unwrap_or_else(|| panic!("no aparece src/app.js: {changed:?}"));
    assert!(!app.binary, "{app:?}");
    assert!(app.only_additions, "{app:?}");
    assert!(changed.iter().any(|file| file.path == ".gitattributes"));

    let head = ws.commit("cambio").await.unwrap();
    let diff = ws.diff(&initial).await.unwrap();
    assert_eq!(diff.commit, head);
    let app = diff
        .files
        .iter()
        .find(|file| file.path == "src/app.js")
        .unwrap_or_else(|| panic!("no aparece src/app.js: {diff:?}"));
    assert!(!app.binary, "{app:?}");
    assert!(app.only_additions, "{app:?}");
    assert!(diff.patch.contains("+const b = 2;"), "{}", diff.patch);
    assert!(!diff.patch.contains("Binary files"), "{}", diff.patch);
}

#[tokio::test]
async fn read_at_y_list_at_leen_archivos_normales_de_un_commit() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "docs/a.txt", "uno\n");
    write_file(&repo, "docs/borrar.txt", "se va\n");
    write_file(&repo, "docs/sub/ñ con espacio.txt", "tilde\n");
    write_file(&repo, "otros/fuera.txt", "fuera\n");
    symlink("a.txt", repo.join("docs/enlace")).unwrap();
    commit_all(&repo, "inicial");
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    write_file(&repo, "docs/a.txt", "dos\n");
    fs::remove_file(repo.join("docs/borrar.txt")).unwrap();
    write_file(&repo, "docs/nuevo.txt", "nuevo\n");
    commit_all(&repo, "segundo");
    let head = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    assert_eq!(
        ws.read_at(&initial, "docs/a.txt").await.unwrap(),
        Some(b"uno\n".to_vec())
    );
    assert_eq!(
        ws.read_at(&head, "docs/a.txt").await.unwrap(),
        Some(b"dos\n".to_vec())
    );
    assert_eq!(
        ws.read_at(&initial, "docs/borrar.txt").await.unwrap(),
        Some(b"se va\n".to_vec())
    );
    assert_eq!(ws.read_at(&head, "docs/borrar.txt").await.unwrap(), None);
    assert_eq!(
        ws.read_at(&initial, "docs/sub/ñ con espacio.txt")
            .await
            .unwrap(),
        Some(b"tilde\n".to_vec())
    );
    assert_eq!(ws.read_at(&initial, "docs/enlace").await.unwrap(), None);
    assert_eq!(ws.read_at(&initial, "docs").await.unwrap(), None);
    assert_eq!(ws.read_at(&initial, "noexiste.txt").await.unwrap(), None);
    assert!(matches!(
        ws.read_at("", "docs/a.txt").await,
        Err(WorkspaceError::Git(_))
    ));
    assert!(matches!(
        ws.list_at("-HEAD", "docs").await,
        Err(WorkspaceError::Git(_))
    ));

    assert_eq!(
        ws.list_at(&head, "docs").await.unwrap(),
        vec![
            "docs/a.txt".to_string(),
            "docs/nuevo.txt".to_string(),
            "docs/sub/ñ con espacio.txt".to_string(),
        ]
    );
    assert_eq!(
        ws.list_at(&head, "docs/").await.unwrap(),
        vec![
            "docs/a.txt".to_string(),
            "docs/nuevo.txt".to_string(),
            "docs/sub/ñ con espacio.txt".to_string(),
        ]
    );
    assert_eq!(
        ws.list_at(&initial, "docs").await.unwrap(),
        vec![
            "docs/a.txt".to_string(),
            "docs/borrar.txt".to_string(),
            "docs/sub/ñ con espacio.txt".to_string(),
        ]
    );
    assert!(ws.list_at(&head, "noexiste").await.unwrap().is_empty());
}

#[tokio::test]
async fn create_con_cancelacion_mata_el_clon_y_usa_proc_dir() {
    let tmp = tempdir().unwrap();
    let real_git = git_bin();
    let wrapper_dir = tmp.path().join("bin");
    fs::create_dir_all(&wrapper_dir).unwrap();
    let wrapper = wrapper_dir.join("git");
    let marker = tmp.path().join("clone-started");
    let script = format!(
        "#!/bin/sh\nfor arg in \"$@\"; do\n  if [ \"$arg\" = \"clone\" ]; then\n    printf '%s\\n' \"$$\" > \"$HARNESS_CLONE_MARKER\"\n    exec sleep 60\n  fi\ndone\nexec {} \"$@\"\n",
        shell_quote(&real_git.to_string_lossy())
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let mut path_dirs = vec![wrapper_dir];
    if let Some(existing) = std::env::var_os("PATH") {
        path_dirs.extend(std::env::split_paths(&existing));
    }
    let path = std::env::join_paths(path_dirs).unwrap();

    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .arg("create_cancelado_child")
        .arg("--exact")
        .arg("--nocapture")
        .env("HARNESS_WORKSPACE_CHILD", "clone-cancel")
        .env("HARNESS_CLONE_MARKER", &marker)
        .env("HOME", tmp.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("PATH", path)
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
async fn create_cancelado_child() {
    if std::env::var("HARNESS_WORKSPACE_CHILD").ok().as_deref() != Some("clone-cancel") {
        return;
    }
    let marker =
        PathBuf::from(std::env::var_os("HARNESS_CLONE_MARKER").expect("HARNESS_CLONE_MARKER"));
    let tmp = tempdir().unwrap();
    let repo = base_repo(tmp.path());
    let procs = tmp.path().join("procs");
    let root = tmp.path().join("workspace");
    let cancel = CancellationToken::new();
    let root_clone = root.clone();
    let repo_clone = repo.clone();
    let procs_clone = procs.clone();
    let cancel_clone = cancel.clone();
    let handle = tokio::spawn(async move {
        Workspace::create(
            root_clone,
            repo_clone,
            "main",
            "harness/1",
            &cancel_clone,
            Some(&procs_clone),
        )
        .await
    });

    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    // El archivo existe antes de que el script escriba en él.
    while fs::read_to_string(&marker).map_or(true, |text| text.trim().is_empty()) {
        assert!(
            tokio::time::Instant::now() < deadline,
            "el clon falso no llegó a arrancar"
        );
        tokio::task::yield_now().await;
    }
    while fs::read_dir(&procs)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(true)
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "el clon no se registró en proc_dir"
        );
        tokio::task::yield_now().await;
    }
    let pid = fs::read_to_string(&marker).unwrap().trim().to_string();
    assert!(!pid.is_empty());

    cancel.cancel();
    let result = handle.await.unwrap();
    assert!(
        matches!(result, Err(WorkspaceError::Cancelled)),
        "resultado inesperado: {result:?}"
    );
    let remaining: Vec<_> = fs::read_dir(&procs)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(remaining.is_empty(), "proc_dir quedó con {remaining:?}");
    let alive = Command::new("/bin/kill")
        .arg("-0")
        .arg(&pid)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(!alive.success(), "el proceso del clon {pid} sigue vivo");
}

#[tokio::test]
async fn staged_diff_indice_sin_cambios_y_cambios_con_rutas_especiales() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    write_file(&repo, "borrar.txt", "borrar\n");
    write_file(&repo, "raro [x]*.txt", "glob\n");
    fs::write(repo.join("bin.dat"), b"antes\x00\x01\x02").unwrap();
    write_file(&repo, "dir/archivo.txt", "dir\n");
    commit_all(&repo, "inicial");
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let empty = ws.staged_diff().await.unwrap();
    assert_eq!(empty.commit, initial);
    assert!(empty.patch.is_empty());
    assert!(empty.files.is_empty());

    let work = ws.work();
    write_file(&work, "a.txt", "dos\n");
    fs::remove_file(work.join("borrar.txt")).unwrap();
    fs::rename(work.join("raro [x]*.txt"), work.join("renombrado [y]*.txt")).unwrap();
    write_file(&work, "nuevo [z].txt", "nuevo\n");
    fs::write(work.join("bin.dat"), b"despues\x00\x09").unwrap();
    ws.stage_all().await.unwrap();

    let staged = ws.staged_diff().await.unwrap();
    assert_eq!(staged.commit, initial);
    let map: BTreeMap<String, ChangeStatus> = staged
        .files
        .iter()
        .map(|file| (file.path.clone(), file.status))
        .collect();
    assert_eq!(map.get("a.txt"), Some(&ChangeStatus::Modified));
    assert_eq!(map.get("borrar.txt"), Some(&ChangeStatus::Deleted));
    assert_eq!(map.get("renombrado [y]*.txt"), Some(&ChangeStatus::Renamed));
    assert_eq!(map.get("nuevo [z].txt"), Some(&ChangeStatus::Added));
    assert_eq!(map.get("bin.dat"), Some(&ChangeStatus::Modified));
    assert_eq!(map.len(), 5);
    assert!(staged.patch.contains("+dos"), "{}", staged.patch);
    assert!(staged.patch.contains("+nuevo"));
    let bin = staged
        .files
        .iter()
        .find(|file| file.path == "bin.dat")
        .unwrap();
    assert!(bin.binary);
    let renamed = staged
        .files
        .iter()
        .find(|file| file.path == "renombrado [y]*.txt")
        .unwrap();
    assert_eq!(renamed.old_path.as_deref(), Some("raro [x]*.txt"));

    assert_eq!(
        ws.read_staged("a.txt").await.unwrap(),
        Some(b"dos\n".to_vec())
    );
    assert_eq!(ws.read_staged("borrar.txt").await.unwrap(), None);
    assert_eq!(
        ws.read_staged("nuevo [z].txt").await.unwrap(),
        Some(b"nuevo\n".to_vec())
    );
    assert_eq!(
        ws.read_staged("renombrado [y]*.txt").await.unwrap(),
        Some(b"glob\n".to_vec())
    );
    assert_eq!(
        ws.read_staged("bin.dat").await.unwrap(),
        Some(b"despues\x00\x09".to_vec())
    );
    assert_eq!(ws.read_staged("noexiste.txt").await.unwrap(), None);
    assert_eq!(
        ws.read_staged("a.txt").await.unwrap(),
        Some(b"dos\n".to_vec()),
        "el índice conserva el contenido preparado"
    );

    // Restaurar a HEAD (inicial): texto, binario, borrado, renombrado y nuevo.
    assert!(!ws.staged_diff().await.unwrap().files.is_empty());

    ws.restore_paths(&[
        "a.txt".to_owned(),
        "bin.dat".to_owned(),
        "borrar.txt".to_owned(),
        "nuevo [z].txt".to_owned(),
        "renombrado [y]*.txt".to_owned(),
        "raro [x]*.txt".to_owned(),
    ])
    .await
    .unwrap();

    assert!(ws.staged_diff().await.unwrap().files.is_empty());
    assert_eq!(fs::read_to_string(work.join("a.txt")).unwrap(), "uno\n");
    assert_eq!(
        fs::read(work.join("bin.dat")).unwrap(),
        b"antes\x00\x01\x02"
    );
    assert_eq!(
        fs::read_to_string(work.join("borrar.txt")).unwrap(),
        "borrar\n"
    );
    assert!(!work.join("nuevo [z].txt").exists());
    assert!(!work.join("renombrado [y]*.txt").exists());
    assert_eq!(
        fs::read_to_string(work.join("raro [x]*.txt")).unwrap(),
        "glob\n"
    );

    // Rehacer los cambios y guardarlos para probar commit_diff y blob_at.
    write_file(&work, "a.txt", "dos\n");
    fs::remove_file(work.join("borrar.txt")).unwrap();
    fs::rename(work.join("raro [x]*.txt"), work.join("renombrado [y]*.txt")).unwrap();
    write_file(&work, "nuevo [z].txt", "nuevo\n");
    fs::write(work.join("bin.dat"), b"despues\x00\x09").unwrap();
    let committed = ws.commit("cambio").await.unwrap();
    assert_eq!(ws.staged_diff().await.unwrap().files.len(), 0);
    let diff = ws.commit_diff(&committed).await.unwrap();
    assert_eq!(diff.commit, committed);
    let commit_map: BTreeMap<String, ChangeStatus> = diff
        .files
        .iter()
        .map(|file| (file.path.clone(), file.status))
        .collect();
    assert_eq!(commit_map.get("a.txt"), Some(&ChangeStatus::Modified));
    assert_eq!(commit_map.get("borrar.txt"), Some(&ChangeStatus::Deleted));
    assert_eq!(
        commit_map.get("renombrado [y]*.txt"),
        Some(&ChangeStatus::Renamed)
    );
    assert_eq!(commit_map.get("nuevo [z].txt"), Some(&ChangeStatus::Added));
    assert_eq!(commit_map.get("bin.dat"), Some(&ChangeStatus::Modified));
    assert!(
        diff.patch.contains("Binary files") || diff.patch.contains("bin.dat"),
        "{}",
        diff.patch
    );
    let committed_bin = diff
        .files
        .iter()
        .find(|file| file.path == "bin.dat")
        .unwrap();
    assert!(committed_bin.binary);

    assert_ne!(
        ws.blob_at(&initial, "a.txt").await.unwrap(),
        ws.blob_at(&committed, "a.txt").await.unwrap()
    );
    assert_eq!(
        ws.blob_at(&initial, "dir/archivo.txt").await.unwrap(),
        ws.blob_at(&committed, "dir/archivo.txt").await.unwrap()
    );
    assert_eq!(ws.blob_at(&initial, "nuevo [z].txt").await.unwrap(), None);
    assert!(ws.blob_at(&committed, "bin.dat").await.unwrap().is_some());
}

#[tokio::test]
async fn restore_paths_no_sigue_enlaces_ni_sale_de_la_copia() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "dir/archivo.txt", "original\n");
    write_file(&repo, "suelto.txt", "suelto\n");
    commit_all(&repo, "inicial");

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    let outside = tmp.path().join("outside");
    write_file(&outside, "archivo.txt", "afuera\n");
    write_file(&outside, "otro.txt", "afuera-otro\n");

    // El agente sustituye la carpeta por un enlace a fuera y borra el archivo.
    fs::remove_dir_all(work.join("dir")).unwrap();
    symlink(&outside, work.join("dir")).unwrap();
    ws.stage_all().await.unwrap();
    ws.restore_paths(&["dir/archivo.txt".to_owned()])
        .await
        .unwrap();
    let meta = fs::symlink_metadata(work.join("dir")).unwrap();
    assert!(meta.file_type().is_dir() && !meta.file_type().is_symlink());
    assert_eq!(
        fs::read_to_string(work.join("dir/archivo.txt")).unwrap(),
        "original\n"
    );
    assert_eq!(
        fs::read_to_string(outside.join("archivo.txt")).unwrap(),
        "afuera\n"
    );

    // Ruta que intenta salir de la copia: error y nada tocado fuera.
    let error = ws
        .restore_paths(&["../outside/otro.txt".to_owned()])
        .await
        .unwrap_err();
    assert!(matches!(error, WorkspaceError::Git(_)), "{error}");
    assert_eq!(
        fs::read_to_string(outside.join("otro.txt")).unwrap(),
        "afuera-otro\n"
    );
    assert_eq!(
        fs::read_to_string(outside.join("archivo.txt")).unwrap(),
        "afuera\n"
    );
    let error = ws
        .restore_paths(&[outside.join("otro.txt").to_string_lossy().into_owned()])
        .await
        .unwrap_err();
    assert!(matches!(error, WorkspaceError::Git(_)), "{error}");

    // Restaurar una ruta que no existe en HEAD borra el archivo nuevo sin seguir enlaces.
    write_file(&work, "suelto.txt", "modificado\n");
    ws.stage_all().await.unwrap();
    ws.restore_paths(&["suelto.txt".to_owned()]).await.unwrap();
    assert_eq!(
        fs::read_to_string(work.join("suelto.txt")).unwrap(),
        "suelto\n"
    );
    let existing = work.join("enlace-nuevo");
    symlink(outside.join("otro.txt"), &existing).unwrap();
    // `enlace-nuevo` no está en HEAD: se elimina el enlace, no su destino.
    ws.restore_paths(&["enlace-nuevo".to_owned()])
        .await
        .unwrap();
    assert!(fs::symlink_metadata(&existing).is_err());
    assert_eq!(
        fs::read_to_string(outside.join("otro.txt")).unwrap(),
        "afuera-otro\n"
    );
}

#[tokio::test]
async fn diff_ignora_gitattributes_que_ocultan_o_convierten() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(
        &repo,
        ".gitattributes",
        "*.txt -diff\n*.latin text eol=crlf\n*.bin binary\n",
    );
    write_file(&repo, "a.txt", "uno\nlinea\n");
    write_file(&repo, "b.latin", "uno\nlinea\n");
    commit_all(&repo, "inicial");
    let initial = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    write_file(&ws.work(), "a.txt", "dos\nlinea\n");
    write_file(&ws.work(), "b.latin", "dos\nlinea\n");
    ws.stage_all().await.unwrap();

    let staged = ws.staged_diff().await.unwrap();
    let names: Vec<&str> = staged.files.iter().map(|f| f.path.as_str()).collect();
    assert!(names.contains(&"a.txt"), "{names:?}");
    assert!(names.contains(&"b.latin"), "{names:?}");
    assert!(staged.patch.contains("+dos"), "{}", staged.patch);
    assert!(staged.patch.contains("-uno"), "{}", staged.patch);
    assert!(
        !staged.patch.contains("Binary files"),
        "el diff no debe ocultar el cambio: {}",
        staged.patch
    );

    let committed = ws.commit("cambio").await.unwrap();
    let diff = ws.commit_diff(&committed).await.unwrap();
    assert!(diff.patch.contains("+dos"), "{}", diff.patch);
    assert!(diff.patch.contains("-uno"), "{}", diff.patch);
    assert!(diff
        .files
        .iter()
        .any(|file| file.path == "a.txt" && file.status == ChangeStatus::Modified));
    assert!(diff
        .files
        .iter()
        .any(|file| file.path == "b.latin" && file.status == ChangeStatus::Modified));

    let root = ws.commit_diff(&initial).await.unwrap();
    assert!(root.files.iter().any(|f| f.path == ".gitattributes"));
    assert!(root.patch.contains("+*.txt -diff"), "{}", root.patch);
}

#[tokio::test]
async fn commit_diff_sin_padre_y_blob_at_modo() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    write_file(&repo, "script.sh", "#!/bin/sh\nexit 0\n");
    fs::set_permissions(repo.join("script.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    commit_all(&repo, "inicial");
    let root = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let diff = ws.commit_diff(&root).await.unwrap();
    assert_eq!(diff.commit, root);
    assert_eq!(diff.files.len(), 2);
    assert!(diff
        .files
        .iter()
        .all(|file| file.status == ChangeStatus::Added));
    assert!(diff.patch.contains("+uno"));
    assert!(diff.patch.contains("+#!/bin/sh"));
    let before_mode = ws.blob_at(&root, "script.sh").await.unwrap().unwrap();
    let before_missing = ws.blob_at(&root, "noexiste.txt").await.unwrap();
    assert_eq!(before_missing, None);
    assert!(before_mode.starts_with("100755 "), "{before_mode}");
    assert!(before_mode.contains(' '));

    fs::set_permissions(
        ws.work().join("script.sh"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    write_file(&ws.work(), "a.txt", "dos\n");
    let changed = ws.commit("cambio").await.unwrap();
    let after_mode = ws.blob_at(&changed, "script.sh").await.unwrap().unwrap();
    assert!(after_mode.starts_with("100644 "), "{after_mode}");
    assert_ne!(before_mode, after_mode);
    let a_before = ws.blob_at(&root, "a.txt").await.unwrap().unwrap();
    let a_after = ws.blob_at(&changed, "a.txt").await.unwrap().unwrap();
    assert_eq!(a_before.split(' ').next(), a_after.split(' ').next());
    assert_ne!(a_before, a_after);

    let parent_diff = ws.commit_diff(&changed).await.unwrap();
    assert_eq!(parent_diff.files.len(), 2);
    assert!(parent_diff
        .files
        .iter()
        .all(|file| file.status == ChangeStatus::Modified));
}

fn nuevas_rutas_protegidas() -> Vec<String> {
    let mut paths = Vec::new();
    for prefix in ["", "sub/"] {
        for path in [
            ".codex/config.toml",
            ".copilot/config.json",
            ".agents/skill.md",
            ".github/hooks/hook.json",
            ".github/copilot/config.yml",
            ".github/extensions/ext.js",
            ".github/agents/a.md",
            ".github/skills/s/SKILL.md",
            ".github/mcp.json",
            ".claude/settings.json",
            ".claude/settings.local.json",
            ".claude/agents/a.md",
            ".claude/skills/s/SKILL.md",
            ".claude/hooks/h.json",
        ] {
            paths.push(prefix.to_owned() + path);
        }
    }
    paths
}

#[tokio::test]
async fn shield_protege_rutas_nuevas_en_raiz_subcarpeta_y_mayusculas_y_restaura_exacto() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "normal.txt", "normal\n");
    let protected = nuevas_rutas_protegidas();
    for path in &protected {
        write_file(&repo, path, &format!("original {path}\n"));
    }
    for path in [
        "Case/.Codex/x",
        "Case/.COPILOT/x",
        "Case/.Agents/x",
        "Case/.GitHub/Hooks/x",
        "Case/.GitHub/Copilot/x",
        "Case/.GitHub/Extensions/x",
        "Case/.GitHub/Agents/x",
        "Case/.GitHub/Skills/x",
        "Case/.GitHub/Mcp.json",
        "Case/.Claude/Settings.json",
        "Case/.Claude/Settings.Local.json",
        "Case/.Claude/Agents/a",
        "Case/.Claude/Skills/s",
        "Case/.Claude/Hooks/h",
    ] {
        write_file(&repo, path, &format!("mayus {path}\n"));
        write_file(&repo, &format!("sub/Mayus/{path}"), "mayus sub\n");
    }
    for path in [
        ".github/workflows/ci.yml",
        "sub/.github/workflows/ci.yml",
        ".claude/other/nota.txt",
        "sub/.claude/other/nota.txt",
        "node_modules/.codex/x",
        "node_modules/.copilot/x",
        "node_modules/.agents/x",
        "node_modules/.github/hooks/x",
        "node_modules/.github/mcp.json",
        "node_modules/.claude/settings.json",
    ] {
        write_file(&repo, path, &format!("permitido {path}\n"));
    }
    symlink(".github/hooks/hook.json", repo.join("enlace-hooks")).unwrap();
    symlink(".github/workflows/ci.yml", repo.join("enlace-workflow")).unwrap();
    commit_all(&repo, "inicial");

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    let mut before = BTreeMap::new();
    collect_files(&work, &work, Path::new(""), &mut before);
    ws.shield().unwrap();

    for path in &protected {
        assert!(
            fs::symlink_metadata(work.join(path)).is_err(),
            "{path} debería estar apartado"
        );
    }
    for path in [
        "Case/.Codex/x",
        "Case/.GitHub/Hooks/x",
        "Case/.Claude/Settings.json",
        "sub/Mayus/Case/.GitHub/Hooks/x",
    ] {
        assert!(
            fs::symlink_metadata(work.join(path)).is_err(),
            "{path} en mayúsculas debería estar apartado"
        );
    }
    for path in [
        "node_modules/.codex/x",
        "node_modules/.copilot/x",
        "node_modules/.agents/x",
        "node_modules/.github/hooks/x",
        "node_modules/.github/mcp.json",
        "node_modules/.claude/settings.json",
    ] {
        assert_eq!(
            fs::read_to_string(work.join(path)).unwrap(),
            format!("permitido {path}\n"),
            "{path} no debe apartarse dentro de node_modules"
        );
    }
    assert!(fs::read_to_string(work.join("Case/.GitHub/Hooks/x")).is_err());
    for path in [
        ".github/workflows/ci.yml",
        "sub/.github/workflows/ci.yml",
        ".claude/other/nota.txt",
        "sub/.claude/other/nota.txt",
    ] {
        assert_eq!(
            fs::read_to_string(work.join(path)).unwrap(),
            format!("permitido {path}\n")
        );
    }
    assert!(fs::symlink_metadata(work.join("enlace-hooks")).is_err());
    assert_eq!(
        fs::read_link(work.join("enlace-workflow")).unwrap(),
        PathBuf::from(".github/workflows/ci.yml")
    );

    ws.unshield().unwrap();
    let mut after = BTreeMap::new();
    collect_files(&work, &work, Path::new(""), &mut after);
    assert_eq!(after, before);

    ws.shield().unwrap();
    write_file(&work, ".github/workflows/ci.yml", "cambiado\n");
    write_file(&work, ".claude/other/nota.txt", "cambiado\n");
    write_file(&work, ".github/workflows/nuevo.yml", "nuevo\n");
    ws.unshield().unwrap();
    assert_eq!(
        fs::read_to_string(work.join(".github/workflows/ci.yml")).unwrap(),
        "cambiado\n"
    );
    assert_eq!(
        fs::read_to_string(work.join(".claude/other/nota.txt")).unwrap(),
        "cambiado\n"
    );
    assert_eq!(
        fs::read_to_string(work.join(".github/workflows/nuevo.yml")).unwrap(),
        "nuevo\n"
    );
    for path in &protected {
        assert_eq!(
            fs::read_to_string(work.join(path)).unwrap(),
            format!("original {path}\n"),
            "{path} debería restaurarse"
        );
    }
}

#[tokio::test]
async fn shield_retira_enlaces_github_y_claude_aunque_apunten_dentro_de_la_copia() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "a\n");
    write_file(&repo, "gh/hook.json", "hook\n");
    write_file(&repo, "claude-real/settings.json", "settings\n");
    symlink("gh", repo.join(".github")).unwrap();
    symlink("claude-real", repo.join(".claude")).unwrap();
    commit_all(&repo, "inicial");

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    write_file(&work, "sub/gh/hook.json", "sub hook\n");
    symlink("../gh", work.join("sub/.github")).unwrap();
    ws.shield().unwrap();
    for path in [".github", ".claude", "sub/.github"] {
        assert!(
            fs::symlink_metadata(work.join(path)).is_err(),
            "{path} debería retirarse"
        );
    }
    assert_eq!(
        fs::read_to_string(work.join("gh/hook.json")).unwrap(),
        "hook\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("claude-real/settings.json")).unwrap(),
        "settings\n"
    );
    ws.unshield().unwrap();
    assert_eq!(
        fs::read_link(work.join(".github")).unwrap(),
        PathBuf::from("gh")
    );
    assert_eq!(
        fs::read_link(work.join(".claude")).unwrap(),
        PathBuf::from("claude-real")
    );
    assert_eq!(
        fs::read_link(work.join("sub/.github")).unwrap(),
        PathBuf::from("../gh")
    );

    fs::create_dir_all(work.join("enlaces")).unwrap();
    symlink("../gh", work.join("enlaces/.github")).unwrap();
    symlink("../claude-real", work.join("enlaces/.claude")).unwrap();
    let warnings = ws.sanitize_edits().await.unwrap();
    assert!(fs::symlink_metadata(work.join("enlaces/.github")).is_err());
    assert!(fs::symlink_metadata(work.join("enlaces/.claude")).is_err());
    assert!(warnings
        .iter()
        .any(|warning| warning.contains("enlaces/.github")));
    assert!(warnings
        .iter()
        .any(|warning| warning.contains("enlaces/.claude")));
}

#[tokio::test]
async fn sanitize_protege_rutas_nuevas_y_no_toca_el_resto() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    for path in nuevas_rutas_protegidas() {
        write_file(&repo, &path, &format!("original {path}\n"));
    }
    for path in [
        ".github/workflows/ci.yml",
        "sub/.github/workflows/ci.yml",
        ".claude/other/nota.txt",
        "sub/.claude/other/nota.txt",
    ] {
        write_file(&repo, path, &format!("permitido {path}\n"));
    }
    commit_all(&repo, "inicial");

    let (ws, _) = create_workspace(tmp.path(), &repo).await;
    let work = ws.work();
    for path in [
        ".codex/config.toml",
        ".copilot/config.json",
        ".agents/skill.md",
        ".github/hooks/hook.json",
        ".github/copilot/config.yml",
        ".github/extensions/ext.js",
        ".github/agents/a.md",
        ".github/skills/s/SKILL.md",
        ".github/mcp.json",
        ".claude/settings.json",
        ".claude/settings.local.json",
        ".claude/agents/a.md",
        ".claude/skills/s/SKILL.md",
        ".claude/hooks/h.json",
        "sub/.codex/config.toml",
        "sub/.copilot/config.json",
        "sub/.agents/skill.md",
        "sub/.github/hooks/hook.json",
        "sub/.github/copilot/config.yml",
        "sub/.github/extensions/ext.js",
        "sub/.github/agents/a.md",
        "sub/.github/skills/s/SKILL.md",
        "sub/.github/mcp.json",
        "sub/.claude/settings.json",
        "sub/.claude/settings.local.json",
        "sub/.claude/agents/a.md",
        "sub/.claude/skills/s/SKILL.md",
        "sub/.claude/hooks/h.json",
    ] {
        write_file(&work, path, "hostil\n");
    }
    for path in [
        ".codex/nuevo.txt",
        ".copilot/nuevo.txt",
        ".agents/nuevo.txt",
        ".github/hooks/nuevo.txt",
        ".github/copilot/nuevo.txt",
        ".github/extensions/nuevo.txt",
        ".github/agents/nuevo.txt",
        ".github/skills/nuevo.txt",
        "Case/.GitHub/Hooks/x",
        "Case/.Claude/Settings.json",
    ] {
        write_file(&work, path, "hostil\n");
    }
    fs::remove_file(work.join(".github/hooks/hook.json")).unwrap();
    fs::remove_file(work.join("sub/.claude/settings.json")).unwrap();

    write_file(&work, ".github/workflows/ci.yml", "cambiado\n");
    write_file(&work, "sub/.github/workflows/ci.yml", "cambiado\n");
    write_file(&work, ".claude/other/nota.txt", "cambiado\n");
    write_file(&work, "sub/.claude/other/nota.txt", "cambiado\n");
    write_file(&work, ".github/workflows/nuevo.yml", "nuevo\n");
    write_file(&work, ".claude/other/nuevo.txt", "nuevo\n");
    write_file(&work, "node_modules/.codex/nuevo.txt", "exento\n");
    write_file(&work, "node_modules/.github/hooks/nuevo.txt", "exento\n");
    write_file(&work, "node_modules/.claude/settings.json", "exento\n");

    let warnings = ws.sanitize_edits().await.unwrap();
    for path in nuevas_rutas_protegidas() {
        assert_eq!(
            fs::read_to_string(work.join(&path)).unwrap(),
            format!("original {path}\n"),
            "{path} debería restaurarse"
        );
    }
    for path in [
        ".codex/nuevo.txt",
        ".copilot/nuevo.txt",
        ".agents/nuevo.txt",
        ".github/hooks/nuevo.txt",
        ".github/copilot/nuevo.txt",
        ".github/extensions/nuevo.txt",
        ".github/agents/nuevo.txt",
        ".github/skills/nuevo.txt",
        "Case/.GitHub/Hooks/x",
        "Case/.Claude/Settings.json",
    ] {
        assert!(
            fs::symlink_metadata(work.join(path)).is_err(),
            "{path} no debería existir"
        );
    }
    for path in [
        ".github/workflows/ci.yml",
        "sub/.github/workflows/ci.yml",
        ".claude/other/nota.txt",
        "sub/.claude/other/nota.txt",
        ".github/workflows/nuevo.yml",
        ".claude/other/nuevo.txt",
    ] {
        let content = fs::read_to_string(work.join(path)).unwrap();
        assert!(
            content == "cambiado\n" || content == "nuevo\n",
            "{path} no debía cambiar: {content:?}"
        );
    }
    for path in [
        "node_modules/.codex/nuevo.txt",
        "node_modules/.github/hooks/nuevo.txt",
        "node_modules/.claude/settings.json",
    ] {
        assert_eq!(fs::read_to_string(work.join(path)).unwrap(), "exento\n");
    }
    let warning_text = warnings.join("\n");
    assert!(warning_text.contains(".codex/nuevo.txt"));
    assert!(warning_text.contains(".github/hooks/hook.json"));
    assert!(warning_text.contains("sub/.claude/settings.json"));
}

#[tokio::test]
async fn branch_commit_sigue_a_la_rama_sin_tocar_el_origen() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = base_repo(tmp.path());
    let head = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    let branch = git_ok(&repo, &["symbolic-ref", "--short", "HEAD"])
        .trim()
        .to_owned();
    let before = snapshot_repo(&repo);
    assert_eq!(
        harness_workspace::branch_commit(&repo, &branch)
            .await
            .unwrap(),
        head
    );
    assert_eq!(snapshot_repo(&repo), before);

    write_file(&repo, "nuevo.txt", "más\n");
    commit_all(&repo, "avance");
    assert_ne!(
        harness_workspace::branch_commit(&repo, &branch)
            .await
            .unwrap(),
        head
    );
    assert!(matches!(
        harness_workspace::branch_commit(&repo, "no-existe").await,
        Err(harness_workspace::WorkspaceError::BranchNotFound(_))
    ));
}
