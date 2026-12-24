use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Carpetas donde buscar los ejecutables de los agentes, en orden de preferencia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDirs {
    dirs: Vec<PathBuf>,
}

impl SearchDirs {
    /// Construye la lista directamente, sin filtrar ni reordenar.
    pub fn new(dirs: Vec<PathBuf>) -> Self {
        Self { dirs }
    }

    /// Construye la lista del sistema en el orden de la especificación y sin duplicados.
    pub fn from_parts(path: Option<&OsStr>, home: Option<&Path>) -> Self {
        let mut dirs = Vec::new();
        if let Some(path) = path {
            for dir in env::split_paths(path) {
                push_unique(&mut dirs, dir);
            }
        }
        if let Some(home) = home {
            push_unique(&mut dirs, home.join(".local/bin"));
        }
        push_unique(&mut dirs, PathBuf::from("/opt/homebrew/bin"));
        push_unique(&mut dirs, PathBuf::from("/usr/local/bin"));
        if let Some(home) = home {
            push_unique(&mut dirs, home.join(".opencode/bin"));
            push_unique(&mut dirs, home.join(".cargo/bin"));
        }
        Self { dirs }
    }

    /// Usa el `PATH` y el `HOME` reales del proceso.
    pub fn from_system() -> Self {
        let path = env::var_os("PATH");
        let home = env::var_os("HOME").map(PathBuf::from);
        Self::from_parts(path.as_deref(), home.as_deref())
    }

    /// Carpetas de búsqueda en orden.
    pub fn as_slice(&self) -> &[PathBuf] {
        &self.dirs
    }
}

fn push_unique(dirs: &mut Vec<PathBuf>, dir: PathBuf) {
    if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
        dirs.push(dir);
    }
}

/// Devuelve la primera ruta que sea un archivo normal con permiso de ejecución.
pub fn locate(program: &str, dirs: &SearchDirs) -> Option<PathBuf> {
    dirs.dirs
        .iter()
        .map(|dir| dir.join(program))
        .find(|candidate| is_executable_file(candidate))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    fn write_file(path: &Path, mode: u32) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn from_parts_preserva_el_orden() {
        let dirs = SearchDirs::from_parts(
            Some(OsStr::new("/usr/bin:/bin")),
            Some(Path::new("/Users/prueba")),
        );
        assert_eq!(
            dirs.as_slice(),
            [
                PathBuf::from("/usr/bin"),
                PathBuf::from("/bin"),
                PathBuf::from("/Users/prueba/.local/bin"),
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/usr/local/bin"),
                PathBuf::from("/Users/prueba/.opencode/bin"),
                PathBuf::from("/Users/prueba/.cargo/bin"),
            ]
        );
    }

    #[test]
    fn from_parts_elimina_duplicados() {
        let dirs = SearchDirs::from_parts(
            Some(OsStr::new(
                "/Users/prueba/.local/bin:/usr/bin:/usr/bin:/usr/local/bin:",
            )),
            Some(Path::new("/Users/prueba")),
        );
        assert_eq!(
            dirs.as_slice(),
            [
                PathBuf::from("/Users/prueba/.local/bin"),
                PathBuf::from("/usr/bin"),
                PathBuf::from("/usr/local/bin"),
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/Users/prueba/.opencode/bin"),
                PathBuf::from("/Users/prueba/.cargo/bin"),
            ]
        );
    }

    #[test]
    fn app_abierta_desde_el_finder_encuentra_claude_en_local_bin() {
        let temp = tempdir().unwrap();
        let home = temp.path();
        let claude = home.join(".local/bin/claude");
        write_file(&claude, 0o755);

        let dirs = SearchDirs::from_parts(Some(OsStr::new("/usr/bin:/bin")), Some(home));
        assert_eq!(locate("claude", &dirs), Some(claude));
    }

    #[test]
    fn ignora_archivo_no_ejecutable() {
        let temp = tempdir().unwrap();
        write_file(&temp.path().join("herramienta-sin-permiso"), 0o644);

        let dirs = SearchDirs::new(vec![temp.path().to_path_buf()]);
        assert_eq!(locate("herramienta-sin-permiso", &dirs), None);
    }

    #[test]
    fn ignora_carpeta_con_el_mismo_nombre() {
        let first = tempdir().unwrap();
        let second = tempdir().unwrap();
        fs::create_dir(first.path().join("herramienta")).unwrap();
        let executable = second.path().join("herramienta");
        write_file(&executable, 0o755);

        let only_dir = SearchDirs::new(vec![first.path().to_path_buf()]);
        assert_eq!(locate("herramienta", &only_dir), None);

        let dirs = SearchDirs::new(vec![
            first.path().to_path_buf(),
            second.path().to_path_buf(),
        ]);
        assert_eq!(locate("herramienta", &dirs), Some(executable));
    }

    #[test]
    fn sigue_enlaces_simbolicos() {
        let temp = tempdir().unwrap();
        let bin = temp.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let target = temp.path().join("real");
        write_file(&target, 0o755);
        let link = bin.join("enlazado");
        symlink(&target, &link).unwrap();

        let dirs = SearchDirs::new(vec![bin]);
        assert_eq!(locate("enlazado", &dirs), Some(link));
    }

    #[test]
    fn devuelve_none_si_el_programa_no_existe() {
        let temp = tempdir().unwrap();
        let dirs = SearchDirs::new(vec![temp.path().to_path_buf()]);
        assert_eq!(locate("programa-que-no-existe-xyz", &dirs), None);
    }
}
