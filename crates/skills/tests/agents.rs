use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use harness_skills::{discover_agents, OriginKind, SkillProblem, SkillRoots, SkillWarning};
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

fn markdown(path: &Path, name: &str, description: &str, body: &str) {
    write(
        path,
        &format!("---\nname: {name}\ndescription: {description}\n---\n{body}\n"),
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
fn descubre_cada_fila_de_la_tabla_en_orden_y_por_origen() {
    let env = Env::new();
    let home = &env.roots.home;
    let repo = &env.roots.repo;

    markdown(
        &repo.join(".claude/agents/claude.md"),
        "Claude repo",
        "Descripción",
        "Hazlo.",
    );
    markdown(
        &repo.join(".claude/agents/sub/anidado.md"),
        "Anidado",
        "Descripción",
        "Hazlo.",
    );
    write(
        &repo.join(".claude/agents/README.md"),
        "---\nname: No\n---\nNo.\n",
    );
    markdown(
        &repo.join(".github/agents/github.agent.md"),
        "GitHub",
        "Descripción",
        "Hazlo.",
    );
    markdown(
        &repo.join(".opencode/agents/opencode.md"),
        "OpenCode repo",
        "Descripción",
        "Hazlo.",
    );
    markdown(
        &repo.join(".opencode/agent/opencode2.md"),
        "OpenCode repo 2",
        "Descripción",
        "Hazlo.",
    );
    write(
        &repo.join(".codex/agents/codex.toml"),
        "name = \"Codex repo\"\ndescription = \"Desde TOML\"\ndeveloper_instructions = \"Hazlo.\"\n",
    );

    markdown(
        &home.join(".claude/agents/claude.md"),
        "Claude",
        "Descripción",
        "Hazlo.",
    );
    let plugin_v1 = env._tmp.path().join("plugins/mi-plugin/v1");
    markdown(
        &plugin_v1.join("agents/plugin-global.md"),
        "Plugin global",
        "Descripción",
        "Hazlo.",
    );
    let installed = format!(
        r#"{{
            "plugins": {{
                "mi-plugin@mercado": [
                    {{"scope": "user", "installPath": "{}"}}
                ]
            }}
        }}"#,
        plugin_v1.display()
    );
    write(
        &home.join(".claude/plugins/installed_plugins.json"),
        &installed,
    );
    markdown(
        &home.join(".claude/plugins/synced/cuenta/sync-plugin/agents/sync.md"),
        "Sync",
        "Descripción",
        "Hazlo.",
    );
    markdown(
        &home.join(".claude/plugins/synced/cuenta/con~tilde/agents/ignorada.md"),
        "Ignorada",
        "Descripción",
        "Hazlo.",
    );
    write(
        &home.join(".codex/agents/codex.toml"),
        "name = \"Codex\"\ndescription = \"Código\"\ndeveloper_instructions = \"Hazlo.\"\n",
    );
    markdown(
        &home.join(".copilot/agents/copilot.md"),
        "Copilot",
        "Descripción",
        "Hazlo.",
    );
    markdown(
        &home.join(".config/opencode/agents/opencode.md"),
        "OpenCode",
        "Descripción",
        "Hazlo.",
    );
    markdown(
        &home.join(".config/opencode/agent/opencode2.md"),
        "OpenCode 2",
        "Descripción",
        "Hazlo.",
    );
    write(
        &env.roots.own.join("ignorada.md"),
        "---\nname: Propia\n---\nNo.\n",
    );

    let list = discover_agents(&env.roots);
    let ids: Vec<&str> = list.iter().map(|agent| agent.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "repo:.claude/agents/claude.md",
            "repo:.claude/agents/sub/anidado.md",
            "repo:.github/agents/github.agent.md",
            "repo:.opencode/agents/opencode.md",
            "repo:.opencode/agent/opencode2.md",
            "repo:.codex/agents/codex.toml",
            "claude:claude.md",
            "plugin:mi-plugin@mercado:plugin-global.md",
            "plugin:sync-plugin:sync.md",
            "codex:codex.toml",
            "copilot:copilot.md",
            "opencode:opencode.md",
            "opencode:opencode2.md",
        ]
    );
    let by_id = |id: &str| list.iter().find(|agent| agent.id == id).unwrap();
    assert_eq!(
        by_id("repo:.claude/agents/claude.md").origin.kind,
        OriginKind::Repository
    );
    assert_eq!(
        by_id("repo:.claude/agents/claude.md").origin.label,
        "Repositorio"
    );
    assert_eq!(by_id("claude:claude.md").origin.label, "Claude");
    assert_eq!(
        by_id("plugin:mi-plugin@mercado:plugin-global.md")
            .origin
            .label,
        "Plugin mi-plugin"
    );
    assert_eq!(by_id("codex:codex.toml").origin.label, "Codex");
    assert_eq!(by_id("copilot:copilot.md").origin.label, "GitHub Copilot");
    assert_eq!(by_id("opencode:opencode.md").origin.label, "OpenCode");
    assert_eq!(by_id("codex:codex.toml").description, "Código");
    assert_eq!(by_id("codex:codex.toml").instructions, "Hazlo.");
    assert!(list.iter().all(|agent| agent.problem.is_none()));
}

#[test]
fn enlaces_duplicados_y_enlace_del_repositorio_hacia_fuera() {
    let env = Env::new();
    let home = &env.roots.home;
    let target = env._tmp.path().join("fuera/compartido.md");
    markdown(&target, "Compartido", "Descripción", "Hazlo.");
    fs::create_dir_all(home.join(".claude/agents")).unwrap();
    fs::create_dir_all(home.join(".copilot/agents")).unwrap();
    symlink(&target, home.join(".claude/agents/dup.md")).unwrap();
    symlink(&target, home.join(".copilot/agents/dup.md")).unwrap();

    let fuera = env._tmp.path().join("fuera/repo.md");
    markdown(&fuera, "Fuera", "Descripción", "Hazlo.");
    let repo_agents = env.roots.repo.join(".claude/agents");
    fs::create_dir_all(&repo_agents).unwrap();
    symlink(&fuera, repo_agents.join("fuera.md")).unwrap();

    let real = env.roots.repo.join("real");
    markdown(&real.join("dentro.md"), "Dentro", "Descripción", "Hazlo.");
    symlink(&real, repo_agents.join("carpeta")).unwrap();
    symlink(real.join("dentro.md"), repo_agents.join("dentro.md")).unwrap();

    let list = discover_agents(&env.roots);
    let ids: Vec<&str> = list.iter().map(|agent| agent.id.as_str()).collect();
    assert_eq!(ids, vec!["repo:.claude/agents/dentro.md", "claude:dup.md"]);
}

#[test]
fn ignora_ocultos_limita_niveles_y_tope_total() {
    let env = Env::new();
    let base = env.roots.repo.join(".claude/agents");
    markdown(&base.join(".oculta/oculto.md"), "Oculto", "", "No.");
    markdown(&base.join("a/b/c/d.md"), "Nivel 4", "", "Sí.");
    markdown(&base.join("a/b/c/d/e.md"), "Nivel 5", "", "No.");

    let list = discover_agents(&env.roots);
    let ids: Vec<&str> = list.iter().map(|agent| agent.id.as_str()).collect();
    assert_eq!(ids, vec!["repo:.claude/agents/a/b/c/d.md"]);

    let many = env.roots.home.join(".copilot/agents");
    for index in 0..205 {
        markdown(
            &many.join(format!("agente-{index:03}.md")),
            &format!("Agente {index}"),
            "",
            "Hazlo.",
        );
    }
    let list = discover_agents(&env.roots);
    assert_eq!(list.len(), 200);
}

#[test]
fn cabecera_tolerante_y_nombre_descripcion_recortados() {
    let env = Env::new();
    let base = env.roots.repo.join(".claude/agents");
    write(
        &base.join("sin-nombre.md"),
        "---\ndescription: >\n  Una guía\n  útil\n---\nHazlo.\n",
    );
    let name = "n".repeat(80);
    let description = "d".repeat(2100);
    write(
        &base.join("larga.md"),
        &format!("---\nname: >\n  {name}\n  turno\ndescription: {description}\n---\nHazlo.\n"),
    );

    let list = discover_agents(&env.roots);
    let sin = list
        .iter()
        .find(|agent| agent.id == "repo:.claude/agents/sin-nombre.md")
        .unwrap();
    assert_eq!(sin.name, "sin-nombre");
    assert_eq!(sin.description, "Una guía útil");
    let larga = list
        .iter()
        .find(|agent| agent.id == "repo:.claude/agents/larga.md")
        .unwrap();
    assert_eq!(larga.name.chars().count(), 60);
    assert!(!larga.name.contains('\n'));
    assert_eq!(larga.description.chars().count(), 2000);
}

#[test]
fn problemas_y_avisos_de_markdown_y_toml() {
    let env = Env::new();
    let claude = env.roots.home.join(".claude/agents");
    let limit = "---\nname: L\n---\n";
    let exact_body = "a".repeat(19_999);
    write(&claude.join("justa.md"), &format!("{limit}{exact_body}"));
    write(
        &claude.join("grande.md"),
        &format!("{limit}{}", "😀".repeat(17_000)),
    );
    write(&claude.join("vacia.md"), "---\nname: Vacía\n---\n   \n");
    write_bytes(&claude.join("roto.md"), &[0xff, 0xfe]);
    write(
        &claude.join("largo.md"),
        &format!("---\nname: Largo\n---\n{}\n", "x".repeat(20_001)),
    );
    write(
        &claude.join("herramientas.md"),
        "---\nname: H\nallowed-tools:\n  - bash\n---\nHazlo.\n",
    );
    write(
        &claude.join("comandos.md"),
        "---\nname: C\n---\nHazlo.\n```bash\nls\n```\n",
    );
    write(
        &claude.join("ambos.md"),
        "---\nname: A\ntools: leer\n---\nHazlo.\n```sh\nls\n```\n",
    );
    let codex = env.roots.home.join(".codex/agents");
    write(&codex.join("roto.toml"), "name = \"Roto\"\n[");
    write(
        &codex.join("servidores.toml"),
        "name = \"S\"\ndescription = \"D\"\ndeveloper_instructions = \"Hazlo.\"\nmcp_servers = []\n",
    );
    write(
        &codex.join("vacio.toml"),
        "name = \"Vacío\"\ndescription = \"D\"\n",
    );

    let list = discover_agents(&env.roots);
    let by_id = |id: &str| list.iter().find(|agent| agent.id == id).unwrap();
    assert!(by_id("claude:justa.md").problem.is_none());
    assert_eq!(
        by_id("claude:justa.md").instructions.chars().count(),
        exact_body.chars().count()
    );
    assert_eq!(
        by_id("claude:grande.md").problem,
        Some(SkillProblem::TooLarge)
    );
    assert!(by_id("claude:grande.md").instructions.is_empty());
    assert_eq!(by_id("claude:vacia.md").problem, Some(SkillProblem::Empty));
    assert!(by_id("claude:vacia.md").instructions.is_empty());
    assert_eq!(
        by_id("claude:roto.md").problem,
        Some(SkillProblem::Unreadable)
    );
    assert_eq!(
        by_id("claude:largo.md").problem,
        Some(SkillProblem::TooLarge)
    );
    assert!(by_id("claude:largo.md").instructions.is_empty());
    assert_eq!(
        by_id("claude:herramientas.md").warnings,
        vec![SkillWarning::Tools]
    );
    assert_eq!(
        by_id("claude:comandos.md").warnings,
        vec![SkillWarning::Commands]
    );
    let ambos = by_id("claude:ambos.md");
    assert!(ambos.warnings.contains(&SkillWarning::Tools));
    assert!(ambos.warnings.contains(&SkillWarning::Commands));
    assert_eq!(
        by_id("codex:roto.toml").problem,
        Some(SkillProblem::Unreadable)
    );
    assert_eq!(
        by_id("codex:servidores.toml").warnings,
        vec![SkillWarning::Tools]
    );
    assert_eq!(by_id("codex:servidores.toml").instructions, "Hazlo.");
    assert_eq!(by_id("codex:vacio.toml").problem, Some(SkillProblem::Empty));
    assert_eq!(by_id("codex:vacio.toml").name, "Vacío");
}

#[test]
fn carpetas_que_faltan_o_raras_no_panican() {
    let env = Env::new();
    let raras = SkillRoots {
        home: env._tmp.path().join("no-existe"),
        repo: env._tmp.path().join("no-existe-tampoco"),
        own: env.roots.own.clone(),
    };
    assert!(discover_agents(&raras).is_empty());

    fs::create_dir_all(env.roots.home.join(".claude/agents/carpeta.md")).unwrap();
    write(
        &env.roots.home.join(".claude/agents/archivo/otro.md"),
        "---\nname: Otro\n---\nHazlo.\n",
    );
    let _ = discover_agents(&env.roots);
}
