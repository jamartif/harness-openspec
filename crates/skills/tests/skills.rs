use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use harness_skills::{
    discover, read, OriginKind, SkillProblem, SkillRoots, SkillWarning, Snapshot,
};
use tempfile::TempDir;

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

fn skill(folder: &Path, name: &str, body: &str) {
    write(
        &folder.join("SKILL.md"),
        &format!("---\nname: {name}\ndescription: Descripción de {name}\n---\n{body}\n"),
    );
}

struct Env {
    _tmp: TempDir,
    roots: SkillRoots,
}

impl Env {
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        let own = tmp.path().join("datos/own-skills");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&own).unwrap();
        Self {
            roots: SkillRoots { home, repo, own },
            _tmp: tmp,
        }
    }
}

#[test]
fn descubre_cada_fila_de_la_tabla_en_orden_y_salta_ocultas_y_papelera() {
    let env = Env::new();
    let home = &env.roots.home;
    let repo = &env.roots.repo;

    skill(&env.roots.own.join("propia"), "Propia", "Hazlo.");
    skill(&env.roots.own.join(".oculta"), "Oculta", "No.");
    skill(&env.roots.own.join(".Trash-1000"), "Papelera", "No.");
    fs::create_dir_all(env.roots.own.join("sin-skill")).unwrap();

    for base in [
        ".claude/skills",
        ".agents/skills",
        ".codex/skills",
        ".github/skills",
        ".opencode/skills",
        ".opencode/skill",
    ] {
        let folder = base.trim_start_matches('.').replace('/', "-");
        skill(&repo.join(base).join(&folder), &folder, "Hazlo.");
    }

    skill(
        &home.join(".agents/skills/compartida"),
        "Compartida",
        "Hazlo.",
    );
    skill(&home.join(".claude/skills/claude"), "Claude", "Hazlo.");
    skill(
        &home.join(".claude/skills/synced/cuenta/sincronizada"),
        "Sincronizada",
        "Hazlo.",
    );

    let plugin_v1 = env._tmp.path().join("plugins/mi-plugin/v1");
    skill(
        &plugin_v1.join("skills/plugin-global"),
        "Plugin global",
        "Hazlo.",
    );
    let plugin_local = env._tmp.path().join("plugins/local");
    skill(
        &plugin_local.join("skills/plugin-local"),
        "Plugin local",
        "Hazlo.",
    );
    let otro_repo = env._tmp.path().join("otro-repo");
    fs::create_dir_all(&otro_repo).unwrap();
    let plugin_otro = env._tmp.path().join("plugins/otro");
    skill(
        &plugin_otro.join("skills/plugin-otro"),
        "Plugin otro",
        "Hazlo.",
    );
    let installed = format!(
        r#"{{
            "plugins": {{
                "mi-plugin@mercado": [
                    {{"scope": "user", "installPath": "{}"}}
                ],
                "local@mercado": [
                    {{"scope": "project", "installPath": "{}", "projectPath": "{}"}},
                    {{"scope": "project", "installPath": "{}", "projectPath": "{}"}}
                ]
            }}
        }}"#,
        plugin_v1.display(),
        plugin_local.display(),
        repo.display(),
        plugin_otro.display(),
        otro_repo.display()
    );
    write(
        &home.join(".claude/plugins/installed_plugins.json"),
        &installed,
    );

    skill(
        &home.join(".claude/plugins/synced/cuenta/sync-plugin/skills/sync"),
        "Sync",
        "Hazlo.",
    );
    skill(
        &home.join(".claude/plugins/synced/cuenta/con~tilde/skills/ignorada"),
        "Ignorada",
        "Hazlo.",
    );

    skill(&home.join(".codex/skills/codex"), "Codex", "Hazlo.");
    skill(&home.join(".copilot/skills/copilot"), "Copilot", "Hazlo.");
    skill(
        &home.join(".config/opencode/skills/opencode"),
        "OpenCode",
        "Hazlo.",
    );
    skill(
        &home.join(".config/opencode/skill/opencode2"),
        "OpenCode 2",
        "Hazlo.",
    );

    let list = discover(&env.roots);
    let ids: Vec<&str> = list.iter().map(|info| info.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "own:propia",
            "repo:.claude/skills/claude-skills",
            "repo:.agents/skills/agents-skills",
            "repo:.codex/skills/codex-skills",
            "repo:.github/skills/github-skills",
            "repo:.opencode/skills/opencode-skills",
            "repo:.opencode/skill/opencode-skill",
            "agents:compartida",
            "claude:claude",
            "claude-synced:sincronizada",
            "plugin:local@mercado:plugin-local",
            "plugin:mi-plugin@mercado:plugin-global",
            "plugin:sync-plugin:sync",
            "codex:codex",
            "copilot:copilot",
            "opencode:opencode",
            "opencode:opencode2",
        ]
    );
    let by_id = |id: &str| list.iter().find(|info| info.id == id).unwrap();
    assert_eq!(by_id("own:propia").origin.kind, OriginKind::Own);
    assert_eq!(by_id("own:propia").origin.label, "Tuya");
    assert_eq!(
        by_id("repo:.claude/skills/claude-skills").origin.kind,
        OriginKind::Repository
    );
    assert_eq!(
        by_id("repo:.claude/skills/claude-skills").origin.label,
        "Repositorio"
    );
    assert_eq!(by_id("agents:compartida").origin.kind, OriginKind::Shared);
    assert_eq!(by_id("agents:compartida").origin.label, "Compartida");
    assert_eq!(by_id("claude:claude").origin.label, "Claude");
    assert_eq!(
        by_id("claude-synced:sincronizada").origin.label,
        "Claude, sincronizada"
    );
    assert_eq!(
        by_id("plugin:mi-plugin@mercado:plugin-global").origin.label,
        "Plugin mi-plugin"
    );
    assert_eq!(
        by_id("plugin:local@mercado:plugin-local").origin.label,
        "Plugin local"
    );
    assert_eq!(
        by_id("plugin:sync-plugin:sync").origin.label,
        "Plugin sync-plugin"
    );
    assert_eq!(by_id("codex:codex").origin.label, "Codex");
    assert_eq!(by_id("copilot:copilot").origin.label, "GitHub Copilot");
    assert_eq!(by_id("opencode:opencode").origin.label, "OpenCode");
    assert!(list.iter().all(|info| info.problem.is_none()));
}

#[test]
fn enlaces_duplicados_y_enlace_del_repositorio_hacia_fuera() {
    let env = Env::new();
    let home = &env.roots.home;
    let target = env._tmp.path().join("fuera/compartida");
    skill(&target, "Compartida", "Hazlo.");
    fs::create_dir_all(home.join(".agents/skills")).unwrap();
    fs::create_dir_all(home.join(".claude/skills")).unwrap();
    symlink(&target, home.join(".agents/skills/dup")).unwrap();
    symlink(&target, home.join(".claude/skills/dup")).unwrap();

    let fuera_repo = env._tmp.path().join("fuera/repo-skill");
    skill(&fuera_repo, "Fuera", "Hazlo.");
    let repo_skills = env.roots.repo.join(".claude/skills");
    fs::create_dir_all(&repo_skills).unwrap();
    symlink(&fuera_repo, repo_skills.join("fuera")).unwrap();

    let dentro = env._tmp.path().join("dentro");
    skill(&dentro, "Dentro", "Hazlo.");
    let real_dentro = env.roots.repo.join("carpeta-real");
    skill(&real_dentro, "Dentro", "Hazlo.");
    symlink(&real_dentro, repo_skills.join("dentro")).unwrap();

    let list = discover(&env.roots);
    let ids: Vec<&str> = list.iter().map(|info| info.id.as_str()).collect();
    assert_eq!(ids, vec!["repo:.claude/skills/dentro", "agents:dup"]);
}

#[test]
fn plugins_con_json_roto_o_proyecto_ajeno_se_ignoran() {
    let env = Env::new();
    let home = &env.roots.home;
    skill(&home.join(".codex/skills/codex"), "Codex", "Hazlo.");
    write(
        &home.join(".claude/plugins/installed_plugins.json"),
        "{roto",
    );

    let list = discover(&env.roots);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "codex:codex");

    let plugin = env._tmp.path().join("plugins/p");
    skill(&plugin.join("skills/s"), "S", "Hazlo.");
    let otro = env._tmp.path().join("otro");
    fs::create_dir_all(&otro).unwrap();
    let json = format!(
        r#"{{"plugins": {{"p@m": [{{"scope": "project", "installPath": "{}", "projectPath": "{}"}}]}}}}"#,
        plugin.display(),
        otro.display()
    );
    write(&home.join(".claude/plugins/installed_plugins.json"), &json);
    let list = discover(&env.roots);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "codex:codex");
}

#[test]
fn plugin_cambia_de_version_y_conserva_el_mismo_id() {
    let env = Env::new();
    let home = &env.roots.home;
    let v1 = env._tmp.path().join("plugins/p/v1");
    let v2 = env._tmp.path().join("plugins/p/v2");
    skill(&v1.join("skills/s"), "S", "Versión uno.");
    skill(&v2.join("skills/s"), "S", "Versión dos.");
    let installed = home.join(".claude/plugins/installed_plugins.json");
    let make = |path: &Path| {
        format!(
            r#"{{"plugins": {{"p@m": [{{"scope": "user", "installPath": "{}"}}]}}}}"#,
            path.display()
        )
    };
    write(&installed, &make(&v1));
    let first = discover(&env.roots);
    assert_eq!(first.len(), 1);
    let id = first[0].id.clone();
    assert_eq!(id, "plugin:p@m:s");
    let hash1 = first[0].hash.clone();

    write(&installed, &make(&v2));
    let second = discover(&env.roots);
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].id, id);
    assert_eq!(second[0].location, v2.join("skills/s").to_string_lossy());
    assert_ne!(second[0].hash, hash1);
    let (_, snapshot) = read(&env.roots, &id).unwrap();
    assert_eq!(snapshot.instructions, "Versión dos.");
}

#[test]
fn cabeceras_tolerantes_y_sin_cerrar() {
    let env = Env::new();
    let own = &env.roots.own;
    write(
        &own.join("comillas/SKILL.md"),
        "\u{feff}---\r\nname: \"Mi skill\"\r\ndescription: 'Una guía'\r\n---\r\nHazlo.\r\n",
    );
    write(
        &own.join("bloques/SKILL.md"),
        "---\nname: Bloques\ndescription: >\n  Una guía\n  útil\nallowed-tools:\n  - bash\n---\nHazlo.\n",
    );
    write(
        &own.join("literal/SKILL.md"),
        "---\nname: Literal\ndescription: |\n  Línea uno\n  Línea dos\n---\nHazlo.\n",
    );
    write(
        &own.join("continuacion/SKILL.md"),
        "---\nname: Mi\n  skill\ndescription: Texto\n  seguido\n---\nHazlo.\n",
    );
    write(
        &own.join("abierta/SKILL.md"),
        "---\nname: No\nEsto no es cabecera.\n",
    );

    let list = discover(&env.roots);
    let info = |id: &str| list.iter().find(|info| info.id == id).unwrap().clone();
    assert_eq!(info("own:comillas").name, "Mi skill");
    assert_eq!(info("own:comillas").description, "Una guía");
    assert_eq!(
        read(&env.roots, "own:comillas").unwrap().1.instructions,
        "Hazlo."
    );

    assert_eq!(info("own:bloques").description, "Una guía útil");
    assert!(info("own:bloques").warnings.contains(&SkillWarning::Tools));

    assert_eq!(info("own:literal").description, "Línea uno\nLínea dos");
    assert_eq!(info("own:continuacion").name, "Mi skill");
    assert_eq!(info("own:continuacion").description, "Texto seguido");

    let abierta = info("own:abierta");
    assert_eq!(abierta.name, "abierta");
    assert_eq!(abierta.description, "");
    let (_, snapshot) = read(&env.roots, "own:abierta").unwrap();
    assert!(snapshot.instructions.contains("---\nname: No"));
    assert!(abierta.problem.is_none());
}

#[test]
fn limites_justos_y_superados() {
    let env = Env::new();
    let own = &env.roots.own;
    let header = "---\nname: Limite\n---\n";
    let exact_body = "a".repeat(64 * 1024 - header.len());
    write(
        &own.join("justa/SKILL.md"),
        &format!("{header}{exact_body}"),
    );
    write(
        &own.join("superada/SKILL.md"),
        &format!("{header}{exact_body}a"),
    );
    let list = discover(&env.roots);
    let justa = list.iter().find(|info| info.id == "own:justa").unwrap();
    assert!(justa.problem.is_none());
    assert_eq!(justa.instructions_chars, exact_body.chars().count());
    let superada = list.iter().find(|info| info.id == "own:superada").unwrap();
    assert_eq!(superada.problem, Some(SkillProblem::TooLarge));

    let doc_text = "b".repeat(200 * 1024);
    write(
        &own.join("docs-justos/SKILL.md"),
        "---\nname: D\n---\nHazlo.\n",
    );
    write(&own.join("docs-justos/grande.txt"), &doc_text);
    write(
        &own.join("docs-superados/SKILL.md"),
        "---\nname: D\n---\nHazlo.\n",
    );
    write(
        &own.join("docs-superados/grande.txt"),
        &format!("{doc_text}b"),
    );
    let list = discover(&env.roots);
    let justos = list
        .iter()
        .find(|info| info.id == "own:docs-justos")
        .unwrap();
    assert!(!justos.documents_too_large);
    assert_eq!(justos.documents_chars, 200 * 1024);
    assert_eq!(justos.documents, vec!["grande.txt"]);
    let (_, snapshot) = read(&env.roots, "own:docs-justos").unwrap();
    assert_eq!(snapshot.documents.len(), 1);
    let superados = list
        .iter()
        .find(|info| info.id == "own:docs-superados")
        .unwrap();
    assert!(superados.documents_too_large);
    let (_, snapshot) = read(&env.roots, "own:docs-superados").unwrap();
    assert!(snapshot.documents.is_empty());

    let name = "é".repeat(120);
    let description = "á".repeat(2100);
    write(
        &own.join("larga/SKILL.md"),
        &format!("---\nname: {name}\ndescription: {description}\n---\nHazlo.\n"),
    );
    let larga = discover(&env.roots)
        .into_iter()
        .find(|info| info.id == "own:larga")
        .unwrap();
    assert_eq!(larga.name.chars().count(), 100);
    assert_eq!(larga.description.chars().count(), 2000);
}

#[test]
fn omite_lo_no_entregable_respeta_niveles_y_tope_de_entradas() {
    let env = Env::new();
    let base = env.roots.own.join("archivos");
    write(&base.join("SKILL.md"), "---\nname: A\n---\nHazlo.\n");
    write(&base.join("guia.md"), "Guía.");
    write(&base.join("LICENSE"), "licencia");
    write(&base.join("LICENSE.md"), "licencia");
    write(&base.join("script.sh"), "echo hola");
    write(&base.join(".oculto.md"), "no");
    write(&base.join("node_modules/x.md"), "no");
    write_bytes(&base.join("roto.md"), &[0xff, 0xfe]);
    let fuera = env._tmp.path().join("fuera.md");
    write(&fuera, "fuera");
    symlink(&fuera, base.join("enlace.md")).unwrap();
    write(&base.join("a/b/c/d.md"), "nivel 4");
    write(&base.join("a/b/c/d/e.md"), "nivel 5");

    let list = discover(&env.roots);
    let info = list.iter().find(|item| item.id == "own:archivos").unwrap();
    assert_eq!(info.documents, vec!["a/b/c/d.md", "guia.md"]);
    assert!(info.warnings.contains(&SkillWarning::Files));
    let (_, snapshot) = read(&env.roots, "own:archivos").unwrap();
    let paths: Vec<&str> = snapshot
        .documents
        .iter()
        .map(|document| document.path.as_str())
        .collect();
    assert_eq!(paths, vec!["a/b/c/d.md", "guia.md"]);
    assert!(info.omitted.contains(&"script.sh".to_owned()));
    assert!(info.omitted.contains(&"enlace.md".to_owned()));
    assert!(info.omitted.contains(&"roto.md".to_owned()));
    assert!(info.omitted.contains(&".oculto.md".to_owned()));
    assert!(info.omitted.contains(&"node_modules".to_owned()));
    assert!(!info.omitted.iter().any(|path| path.contains("LICENSE")));
    assert!(!info.omitted.iter().any(|path| path.ends_with("d/e.md")));

    let muchos = env.roots.own.join("muchos");
    write(&muchos.join("SKILL.md"), "---\nname: M\n---\nHazlo.\n");
    for index in 0..60 {
        write(&muchos.join(format!("archivo-{index:02}.png")), "x");
    }
    let info = discover(&env.roots)
        .into_iter()
        .find(|item| item.id == "own:muchos")
        .unwrap();
    assert_eq!(info.omitted.len(), 50);
    assert_eq!(info.omitted_count, 60);

    let tope = env.roots.own.join("tope");
    write(&tope.join("SKILL.md"), "---\nname: T\n---\nHazlo.\n");
    for index in 0..2005 {
        write(&tope.join(format!("doc-{index:04}.txt")), "");
    }
    let (_, snapshot) = read(&env.roots, "own:tope").unwrap();
    assert_eq!(snapshot.documents.len(), 2000);
}

#[test]
fn avisos_de_comandos_herramientas_y_archivos() {
    let env = Env::new();
    let own = &env.roots.own;
    for (index, language) in ["bash", "sh", "zsh", "shell", "console"].iter().enumerate() {
        write(
            &own.join(format!("cmd-{index}/SKILL.md")),
            &format!("---\nname: C\n---\nHazlo.\n```{language}\nls\n```\n"),
        );
    }
    write(
        &own.join("sin-cmd/SKILL.md"),
        "---\nname: S\n---\nHazlo.\n```rust\nfn main() {}\n```\n",
    );
    for key in ["allowed-tools", "tools", "mcp"] {
        write(
            &own.join(format!("{key}/SKILL.md")),
            &format!("---\nname: T\n{key}: algo\n---\nHazlo.\n"),
        );
    }
    write(&own.join("archivo/SKILL.md"), "---\nname: A\n---\nHazlo.\n");
    write(&own.join("archivo/imagen.png"), "png");

    let list = discover(&env.roots);
    for index in 0..5 {
        let info = list
            .iter()
            .find(|info| info.id == format!("own:cmd-{index}"))
            .unwrap();
        assert_eq!(info.warnings, vec![SkillWarning::Commands]);
    }
    let sin = list.iter().find(|info| info.id == "own:sin-cmd").unwrap();
    assert!(sin.warnings.is_empty());
    for key in ["allowed-tools", "tools", "mcp"] {
        let info = list
            .iter()
            .find(|info| info.id == format!("own:{key}"))
            .unwrap();
        assert_eq!(info.warnings, vec![SkillWarning::Tools]);
    }
    let archivo = list.iter().find(|info| info.id == "own:archivo").unwrap();
    assert_eq!(archivo.warnings, vec![SkillWarning::Files]);
}

#[test]
fn hash_estable_y_cambia_con_el_contenido_o_un_documento() {
    let env = Env::new();
    let folder = env.roots.own.join("h");
    write(
        &folder.join("SKILL.md"),
        "---\nname: H\ndescription: D\n---\nHazlo.\n",
    );
    write(&folder.join("doc.md"), "Texto del documento.");
    let first = discover(&env.roots).remove(0);
    let second = discover(&env.roots).remove(0);
    assert_eq!(first.hash.len(), 64);
    assert!(first.hash.chars().all(|ch| ch.is_ascii_hexdigit()));
    assert_eq!(first.hash, second.hash);
    let (info, snapshot) = read(&env.roots, "own:h").unwrap();
    assert_eq!(info.hash, first.hash);
    assert_eq!(snapshot.hash(), first.hash);

    write(&folder.join("doc.md"), "Otro texto.");
    let changed = discover(&env.roots).remove(0);
    assert_ne!(changed.hash, first.hash);

    let expected_snapshot = Snapshot {
        name: "H".to_owned(),
        description: "D".to_owned(),
        instructions: "Hazlo.".to_owned(),
        documents: vec![harness_skills::SkillDocument {
            path: "doc.md".to_owned(),
            text: "Otro texto.".to_owned(),
        }],
    };
    assert_eq!(changed.hash, expected_snapshot.hash());
}

#[test]
fn documento_no_utf8_es_omitido_y_carpetas_raras_no_panican() {
    let env = Env::new();
    let folder = env.roots.own.join("rara");
    write(&folder.join("SKILL.md"), "---\nname: R\n---\nHazlo.\n");
    write_bytes(&folder.join("binario.txt"), &[0xff, 0x00]);
    let info = discover(&env.roots).remove(0);
    assert_eq!(info.omitted, vec!["binario.txt"]);
    assert!(info.documents.is_empty());
    assert_eq!(info.problem, None);

    let raras = SkillRoots {
        home: env._tmp.path().join("no-existe"),
        repo: env._tmp.path().join("no-existe-tampoco"),
        own: env.roots.own.join("SKILL.md"),
    };
    assert!(discover(&raras).is_empty());

    fs::create_dir_all(env.roots.own.join("carpeta-skill.md")).unwrap();
    write(&env.roots.own.join("otra/SKILL.md/archivo"), "no es skill");
    let _ = discover(&env.roots);
    assert!(read(&env.roots, "../own:h").is_err());
    assert!(read(&env.roots, "own:no-existe").is_err());
}
