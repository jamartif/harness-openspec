use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use harness_workspace::{source_files, WorkspaceError};
use tempfile::tempdir;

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

fn git_command(dir: &Path, args: &[&OsStr]) -> Command {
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
    let args: Vec<&OsStr> = args.iter().copied().map(OsStr::new).collect();
    git_command(dir, &args).output().expect("ejecutar git")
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

fn write_file(base: &Path, rel: &str, content: impl AsRef<[u8]>) {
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

fn collect_files(dir: &Path, rel: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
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
            collect_files(&entry.path(), &rel_path, out);
        } else {
            out.insert(
                rel_path.to_string_lossy().into_owned(),
                fs::read(entry.path()).unwrap(),
            );
        }
    }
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
    collect_files(repo, Path::new(""), &mut files);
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

#[tokio::test]
async fn lee_el_commit_de_la_rama_y_no_toca_el_origen() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "package.json", br#"{"scripts":{"test":"vitest"}}"#);
    write_file(&repo, "notas.txt", "notas\n");
    commit_all(&repo, "inicial");
    git_ok(&repo, &["switch", "-q", "-c", "otra"]);
    write_file(&repo, "package.json", br#"{"scripts":{"test":"jest"}}"#);
    commit_all(&repo, "otra rama");
    git_ok(&repo, &["switch", "-q", "main"]);

    // Cambios sin commit en la carpeta: no deben influir.
    write_file(&repo, "package.json", br#"{"scripts":{"test":"local"}}"#);
    write_file(&repo, "sin-commit.txt", "local\n");
    let before = snapshot_repo(&repo);

    let main_tree = source_files(&repo, "main", &|path| path == "package.json")
        .await
        .unwrap();
    assert_eq!(
        main_tree.files.get("package.json").map(Vec::as_slice),
        Some(br#"{"scripts":{"test":"vitest"}}"#.as_slice())
    );
    assert!(main_tree.paths.contains(&"package.json".to_string()));
    assert!(main_tree.paths.contains(&"notas.txt".to_string()));
    assert!(!main_tree.files.contains_key("notas.txt"));
    assert_eq!(snapshot_repo(&repo), before);

    let otra_tree = source_files(&repo, "otra", &|path| path == "package.json")
        .await
        .unwrap();
    assert_eq!(
        otra_tree.files.get("package.json").map(Vec::as_slice),
        Some(br#"{"scripts":{"test":"jest"}}"#.as_slice())
    );
    assert_eq!(snapshot_repo(&repo), before);
}

#[tokio::test]
async fn rama_inexistente_y_repositorio_invalido() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "a.txt", "uno\n");
    commit_all(&repo, "inicial");
    let before = snapshot_repo(&repo);

    for branch in ["noexiste", "-main", ""] {
        let err = source_files(&repo, branch, &|_| true).await.unwrap_err();
        match err {
            WorkspaceError::BranchNotFound(name) => assert_eq!(name, branch),
            other => panic!("error inesperado: {other}"),
        }
    }
    assert_eq!(snapshot_repo(&repo), before);

    let no_repo = tmp.path().join("no-repo");
    fs::create_dir_all(&no_repo).unwrap();
    let err = source_files(&no_repo, "main", &|_| true).await.unwrap_err();
    assert!(matches!(err, WorkspaceError::NotARepository(_)));
}

#[tokio::test]
async fn ignora_enlaces_submodulos_y_archivos_grandes_sin_error() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "package.json", b"{}");
    write_file(&repo, "enlace-destino.json", b"{}");
    symlink("package.json", repo.join("enlace.json")).unwrap();
    write_file(&repo, "pequeno.json", b"pequeno");
    write_file(&repo, "justo.json", vec![b'x'; 1024 * 1024]);
    write_file(&repo, "grande.json", vec![b'x'; 1024 * 1024 + 1]);

    let sub = repo.join("submodulo");
    init_repo(&sub, "main");
    write_file(&sub, "dentro.txt", "dentro\n");
    commit_all(&sub, "sub");
    git_ok(&repo, &["add", "submodulo"]);
    commit_all(&repo, "con todo");
    let before = snapshot_repo(&repo);

    let tree = source_files(&repo, "main", &|path| path.ends_with(".json"))
        .await
        .unwrap();
    assert_eq!(snapshot_repo(&repo), before);

    assert!(tree.files.contains_key("package.json"));
    assert!(tree.files.contains_key("pequeno.json"));
    assert!(tree.files.contains_key("justo.json"));
    assert!(!tree.files.contains_key("enlace.json"));
    assert!(tree.files.contains_key("enlace-destino.json"));
    assert!(!tree.files.contains_key("grande.json"));
    assert!(!tree.files.contains_key("submodulo"));
    assert!(!tree.files.contains_key("submodulo/dentro.txt"));
    assert!(!tree.paths.iter().any(|path| path == "enlace.json"));
    assert!(!tree.paths.iter().any(|path| path.starts_with("submodulo")));
}

#[tokio::test]
async fn rutas_no_utf8_no_provocan_panico() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_repo(&repo, "main");
    write_file(&repo, "package.json", b"{}");
    commit_all(&repo, "inicial");

    let content = tmp.path().join("contenido.txt");
    fs::write(&content, b"contenido\n").unwrap();
    let oid = git_ok(&repo, &["hash-object", "-w", content.to_str().unwrap()])
        .trim()
        .to_string();
    let mut spec = b"100644,".to_vec();
    spec.extend_from_slice(oid.as_bytes());
    spec.push(b',');
    spec.extend_from_slice(b"raro-\xff.txt");
    let spec = OsString::from_vec(spec);
    let args = [
        OsStr::new("update-index"),
        OsStr::new("--add"),
        OsStr::new("--cacheinfo"),
        spec.as_os_str(),
    ];
    let output = git_command(&repo, &args).output().unwrap();
    assert!(
        output.status.success(),
        "update-index falló: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    git_ok(&repo, &["commit", "-q", "-m", "ruta no utf8"]);
    let before = snapshot_repo(&repo);

    let tree = source_files(&repo, "main", &|path| {
        path == "package.json" || path.contains("raro-")
    })
    .await
    .unwrap();
    assert_eq!(snapshot_repo(&repo), before);
    assert!(tree.files.contains_key("package.json"));
    assert!(tree
        .paths
        .iter()
        .any(|path| path.contains("raro-") && path.ends_with(".txt")));
}
