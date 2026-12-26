use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use harness_workspace::{create_repo_folder, NewRepoError};
use tempfile::tempdir;

const GITIGNORE: &str = ".DS_Store\n.env\n.env.*\n!.env.example\nnode_modules/\ndist/\nbuild/\ntarget/\n.venv/\n__pycache__/\n*.pyc\ncoverage/\n";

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

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[tokio::test]
async fn creacion_de_repositorio_local_aislada() {
    if std::env::var("HARNESS_NEW_REPO_CHILD").is_ok() {
        return;
    }
    let tmp = tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .arg("new_repo_child")
        .arg("--exact")
        .arg("--nocapture")
        .env("HARNESS_NEW_REPO_CHILD", "1")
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

fn assert_created_repo(repo: &Path, name: &str, author: &str) {
    let readme = format!("# {name}\n");
    assert_eq!(fs::read_to_string(repo.join("README.md")).unwrap(), readme);
    assert_eq!(
        fs::read_to_string(repo.join(".gitignore")).unwrap(),
        GITIGNORE
    );
    assert_eq!(
        git_ok(repo, &["symbolic-ref", "--short", "HEAD"]).trim(),
        "main"
    );
    assert_eq!(git_ok(repo, &["rev-list", "--count", "HEAD"]).trim(), "1");
    assert_eq!(
        git_ok(repo, &["log", "-1", "--format=%s"]).trim(),
        "Crear el proyecto"
    );
    assert_eq!(
        git_ok(repo, &["log", "-1", "--format=%an <%ae>"]).trim(),
        author
    );
    assert_eq!(
        git_ok(repo, &["ls-tree", "-r", "--name-only", "HEAD"])
            .lines()
            .collect::<Vec<_>>(),
        vec![".gitignore", "README.md"]
    );
    assert_eq!(git_ok(repo, &["show", "HEAD:README.md"]), readme);
    assert_eq!(git_ok(repo, &["show", "HEAD:.gitignore"]), GITIGNORE);
    let status = git_ok(
        repo,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--untracked-files=all",
        ],
    );
    assert_eq!(status, "");
}

#[tokio::test]
async fn new_repo_child() {
    if std::env::var("HARNESS_NEW_REPO_CHILD").is_err() {
        return;
    }
    let tmp = tempdir().unwrap();

    // Repositorio nuevo, sin configuración de git: autor de reserva.
    let parent = tmp.path().join("padres");
    fs::create_dir(&parent).unwrap();
    let expected_parent = fs::canonicalize(&parent).unwrap();
    let created = create_repo_folder(&parent, "mi-proyecto").await.unwrap();
    assert_eq!(created, expected_parent.join("mi-proyecto"));
    assert_created_repo(
        &created,
        "mi-proyecto",
        "Harness OpenSpec <harness@localhost>",
    );
    let mut names: Vec<String> = fs::read_dir(&created)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, [".git", ".gitignore", "README.md"]);

    // Nombre recortado.
    let trimmed = create_repo_folder(&parent, "  con-espacios  ")
        .await
        .unwrap();
    assert_eq!(trimmed, expected_parent.join("con-espacios"));
    assert_created_repo(
        &trimmed,
        "con-espacios",
        "Harness OpenSpec <harness@localhost>",
    );

    // Carpeta existente vacía.
    let empty = parent.join("vacia");
    fs::create_dir(&empty).unwrap();
    let created = create_repo_folder(&parent, "vacia").await.unwrap();
    assert_eq!(created, expected_parent.join("vacia"));
    assert_created_repo(&created, "vacia", "Harness OpenSpec <harness@localhost>");

    // Carpeta existente solo con .DS_Store.
    let with_ds = parent.join("con-ds");
    fs::create_dir(&with_ds).unwrap();
    fs::write(with_ds.join(".DS_Store"), b"ds").unwrap();
    let created = create_repo_folder(&parent, "con-ds").await.unwrap();
    assert_eq!(created, expected_parent.join("con-ds"));
    assert_created_repo(&created, "con-ds", "Harness OpenSpec <harness@localhost>");
    assert_eq!(fs::read(with_ds.join(".DS_Store")).unwrap(), b"ds");

    // Configuración global con identidad, firma activada y hook de plantilla.
    let plugin_hook_marker = tmp.path().join("hook-plantilla-ejecutado");
    let template = tmp.path().join("plantilla");
    fs::create_dir_all(template.join("hooks")).unwrap();
    let hook = template.join("hooks").join("pre-commit");
    fs::write(
        &hook,
        format!(
            "#!/bin/sh\necho x > {}\nexit 1\n",
            shell_quote(&plugin_hook_marker.to_string_lossy())
        ),
    )
    .unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let gpg_marker = tmp.path().join("gpg-ejecutado");
    let gpg = tmp.path().join("gpg-falso");
    fs::write(
        &gpg,
        format!(
            "#!/bin/sh\necho x > {}\nexit 1\n",
            shell_quote(&gpg_marker.to_string_lossy())
        ),
    )
    .unwrap();
    fs::set_permissions(&gpg, fs::Permissions::from_mode(0o755)).unwrap();
    let config = tmp.path().join("gitconfig");
    fs::write(
        &config,
        format!(
            "[user]\n\tname = Prueba Configurada\n\temail = configurada@example.com\n[commit]\n\tgpgsign = true\n[gpg]\n\tprogram = \"{}\"\n[init]\n\ttemplateDir = \"{}\"\n",
            gpg.display(),
            template.display()
        ),
    )
    .unwrap();
    std::env::set_var("GIT_CONFIG_GLOBAL", &config);
    let configured = create_repo_folder(&parent, "configurado").await.unwrap();
    assert_created_repo(
        &configured,
        "configurado",
        "Prueba Configurada <configurada@example.com>",
    );
    assert!(
        !plugin_hook_marker.exists(),
        "no debe ejecutarse el hook de plantilla"
    );
    assert!(!gpg_marker.exists(), "no debe pedirse firma");
    std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");

    // Nombres no válidos.
    let invalid_parent = tmp.path().join("invalidos");
    fs::create_dir(&invalid_parent).unwrap();
    let long = "a".repeat(101);
    for (index, name) in [
        "",
        "   ",
        long.as_str(),
        "a/b",
        "a\\b",
        "a:b",
        "a\nb",
        "a\tb",
        ".oculto",
        "-guion",
    ]
    .iter()
    .enumerate()
    {
        let err = create_repo_folder(&invalid_parent, name).await.unwrap_err();
        assert!(
            matches!(err, NewRepoError::InvalidName),
            "{name:?} ({index}): {err:?}"
        );
    }
    assert_eq!(fs::read_dir(&invalid_parent).unwrap().count(), 0);

    // Carpeta con contenido: no se toca.
    let busy_parent = tmp.path().join("ocupado");
    fs::create_dir(&busy_parent).unwrap();
    let busy = busy_parent.join("lleno");
    fs::create_dir(&busy).unwrap();
    fs::write(busy.join("nota.txt"), "no tocar\n").unwrap();
    fs::create_dir(busy.join("sub")).unwrap();
    let err = create_repo_folder(&busy_parent, "lleno").await.unwrap_err();
    match err {
        NewRepoError::NotEmpty(path) => {
            assert_eq!(path, fs::canonicalize(&busy_parent).unwrap().join("lleno"));
        }
        other => panic!("error inesperado: {other:?}"),
    }
    assert_eq!(
        fs::read_to_string(busy.join("nota.txt")).unwrap(),
        "no tocar\n"
    );
    assert!(!busy.join("README.md").exists());
    assert!(!busy.join(".git").exists());

    // Archivo y enlace simbólico en el nombre elegido: no se tocan.
    let file_parent = tmp.path().join("con-archivo");
    fs::create_dir(&file_parent).unwrap();
    fs::write(file_parent.join("elegido"), "archivo\n").unwrap();
    let err = create_repo_folder(&file_parent, "elegido")
        .await
        .unwrap_err();
    assert!(matches!(err, NewRepoError::NotEmpty(_)));
    assert_eq!(
        fs::read_to_string(file_parent.join("elegido")).unwrap(),
        "archivo\n"
    );

    let real = tmp.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("dentro.txt"), "sigue\n").unwrap();
    let link_parent = tmp.path().join("con-enlace");
    fs::create_dir(&link_parent).unwrap();
    symlink(&real, link_parent.join("enlace")).unwrap();
    let err = create_repo_folder(&link_parent, "enlace")
        .await
        .unwrap_err();
    match err {
        NewRepoError::NotEmpty(path) => {
            assert_eq!(path, fs::canonicalize(&link_parent).unwrap().join("enlace"));
        }
        other => panic!("error inesperado: {other:?}"),
    }
    assert!(fs::symlink_metadata(link_parent.join("enlace"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_to_string(real.join("dentro.txt")).unwrap(),
        "sigue\n"
    );

    // Dentro de otro repositorio.
    let repo = tmp.path().join("origen");
    fs::create_dir(&repo).unwrap();
    git_ok(&repo, &["init", "-q"]);
    let repo_root = fs::canonicalize(&repo).unwrap();
    let err = create_repo_folder(&repo, "nuevo").await.unwrap_err();
    match err {
        NewRepoError::InsideRepository(root) => assert_eq!(root, repo_root),
        other => panic!("error inesperado: {other:?}"),
    }
    let sub = repo.join("sub");
    fs::create_dir(&sub).unwrap();
    let err = create_repo_folder(&sub, "nuevo").await.unwrap_err();
    match err {
        NewRepoError::InsideRepository(root) => assert_eq!(root, repo_root),
        other => panic!("error inesperado: {other:?}"),
    }
    assert!(!repo.join("nuevo").exists());
    assert!(!sub.join("nuevo").exists());

    // Padre inexistente o que no es carpeta.
    let missing = tmp.path().join("no-existe");
    assert!(matches!(
        create_repo_folder(&missing, "x").await.unwrap_err(),
        NewRepoError::ParentMissing
    ));
    let not_dir = tmp.path().join("archivo");
    fs::write(&not_dir, "no es carpeta\n").unwrap();
    assert!(matches!(
        create_repo_folder(&not_dir, "x").await.unwrap_err(),
        NewRepoError::ParentMissing
    ));

    // Limpieza si falla el commit.
    let wrapper_dir = tmp.path().join("bin-roto");
    fs::create_dir(&wrapper_dir).unwrap();
    let real_git = git_bin();
    let wrapper = wrapper_dir.join("git");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nfor arg in \"$@\"; do\n  if [ \"$arg\" = \"commit\" ]; then\n    printf '%s\\n' 'fallo simulado' >&2\n    exit 1\n  fi\ndone\nexec {} \"$@\"\n",
            shell_quote(&real_git.to_string_lossy())
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let cleanup_parent = tmp.path().join("limpieza");
    fs::create_dir(&cleanup_parent).unwrap();
    let preexisting = cleanup_parent.join("previa");
    fs::create_dir(&preexisting).unwrap();
    fs::write(preexisting.join(".DS_Store"), b"ds").unwrap();
    let original_path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![wrapper_dir];
    dirs.extend(std::env::split_paths(&original_path));
    std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());
    let new_err = create_repo_folder(&cleanup_parent, "nueva").await;
    let existing_err = create_repo_folder(&cleanup_parent, "previa").await;
    std::env::set_var("PATH", original_path);
    assert!(matches!(new_err, Err(NewRepoError::Git(_))));
    assert!(matches!(existing_err, Err(NewRepoError::Git(_))));
    assert!(
        !cleanup_parent.join("nueva").exists(),
        "la carpeta creada por la función debe borrarse entera"
    );
    let remaining: Vec<String> = fs::read_dir(&preexisting)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(remaining, [".DS_Store"]);
}
