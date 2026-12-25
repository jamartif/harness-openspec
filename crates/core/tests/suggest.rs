use std::collections::{BTreeMap, BTreeSet};

use harness_core::{suggest, suggest_wants, Check, Suggestion};
use harness_workspace::SourceTree;
use serde_json::json;

#[derive(Default, Clone)]
struct Fixture {
    paths: BTreeSet<String>,
    files: BTreeMap<String, Vec<u8>>,
}

impl Fixture {
    fn file(mut self, path: &str, content: &str) -> Self {
        self.paths.insert(path.to_string());
        self.files
            .insert(path.to_string(), content.as_bytes().to_vec());
        self
    }

    fn bytes(mut self, path: &str, content: &[u8]) -> Self {
        self.paths.insert(path.to_string());
        self.files.insert(path.to_string(), content.to_vec());
        self
    }

    fn path_only(mut self, path: &str) -> Self {
        self.paths.insert(path.to_string());
        self
    }

    fn tree(&self) -> SourceTree {
        SourceTree {
            paths: self.paths.iter().cloned().collect(),
            files: self.files.clone(),
        }
    }

    fn suggest(&self) -> Suggestion {
        suggest(&self.tree())
    }
}

fn check(name: &str, command: &str) -> Check {
    Check {
        name: name.to_string(),
        command: command.to_string(),
        fix: None,
    }
}

fn package_with_scripts(scripts: serde_json::Value) -> String {
    json!({ "scripts": scripts }).to_string()
}

#[test]
fn wants_manifiestos_y_flujos() {
    for path in [
        "package.json",
        "Cargo.toml",
        "go.mod",
        "ui/package.json",
        "ui/Cargo.toml",
        "api/go.mod",
        ".github/workflows/ci.yml",
        ".github/workflows/ci.yaml",
    ] {
        assert!(suggest_wants(path), "{path} debería interesar");
    }
    for path in [
        "ui/src/package.json",
        "a/b/Cargo.toml",
        "package.json.bak",
        ".github/workflows/sub/ci.yml",
        ".github/workflows/ci.json",
        "ci.yml",
        "pnpm-workspace.yaml",
        "src/sub/go.mod",
        "Cargo.lock",
    ] {
        assert!(!suggest_wants(path), "{path} no debería interesar");
    }
}

#[test]
fn node_tabla_de_gestores() {
    let scripts = json!({
        "check": "eslint .",
        "typecheck": "tsc --noEmit",
        "lint": "eslint .",
        "test": "vitest run"
    });
    let package = package_with_scripts(scripts.clone());
    let cases: Vec<(Vec<&str>, String, Option<&str>, &str)> = vec![
        (
            vec!["pnpm-lock.yaml"],
            package.clone(),
            Some("pnpm install --frozen-lockfile"),
            "pnpm run",
        ),
        (
            vec!["bun.lock"],
            package.clone(),
            Some("bun install --frozen-lockfile"),
            "bun run",
        ),
        (
            vec!["bun.lockb"],
            package.clone(),
            Some("bun install --frozen-lockfile"),
            "bun run",
        ),
        (
            vec!["yarn.lock", ".yarnrc.yml"],
            package.clone(),
            Some("yarn install --immutable"),
            "yarn run",
        ),
        (
            vec!["yarn.lock"],
            package.clone(),
            Some("yarn install --frozen-lockfile"),
            "yarn run",
        ),
        (
            vec!["package-lock.json"],
            package.clone(),
            Some("npm ci"),
            "npm run",
        ),
        (
            vec![],
            json!({"scripts": scripts.clone(), "dependencies": {"vitest": "1"}}).to_string(),
            Some("npm install"),
            "npm run",
        ),
        (
            vec![],
            json!({"scripts": scripts.clone(), "devDependencies": {"vitest": "1"}}).to_string(),
            Some("npm install"),
            "npm run",
        ),
        (vec![], package.clone(), None, "npm run"),
    ];

    for (locks, package, expected_setup, runner) in cases {
        let mut fixture = Fixture::default().file("package.json", &package);
        for lock in locks {
            fixture = fixture.path_only(lock);
        }
        let suggestion = fixture.suggest();
        let setup: Vec<String> = expected_setup.into_iter().map(str::to_string).collect();
        assert_eq!(suggestion.setup, setup, "preparación para {package}");
        assert_eq!(
            suggestion.checks,
            vec![
                check("check", &format!("{runner} check")),
                check("typecheck", &format!("{runner} typecheck")),
                check("lint", &format!("{runner} lint")),
                check("test", &format!("{runner} test")),
            ],
            "comprobaciones para {package}"
        );
    }
}

#[test]
fn node_prioridad_entre_archivos_de_bloqueo() {
    let package = package_with_scripts(json!({"check": "eslint ."}));
    let base = Fixture::default()
        .file("package.json", &package)
        .path_only("package-lock.json")
        .path_only("yarn.lock")
        .path_only(".yarnrc.yml")
        .path_only("bun.lock")
        .path_only("pnpm-lock.yaml");
    let suggestion = base.suggest();
    assert_eq!(suggestion.setup, vec!["pnpm install --frozen-lockfile"]);
    assert_eq!(suggestion.checks, vec![check("check", "pnpm run check")]);

    let no_pnpm = Fixture::default()
        .file("package.json", &package)
        .path_only("package-lock.json")
        .path_only("yarn.lock")
        .path_only(".yarnrc.yml")
        .path_only("bun.lockb");
    let suggestion = no_pnpm.suggest();
    assert_eq!(suggestion.setup, vec!["bun install --frozen-lockfile"]);
    assert_eq!(suggestion.checks, vec![check("check", "bun run check")]);

    let yarn_immutable = Fixture::default()
        .file("package.json", &package)
        .path_only("package-lock.json")
        .path_only("yarn.lock")
        .path_only(".yarnrc.yml");
    let suggestion = yarn_immutable.suggest();
    assert_eq!(suggestion.setup, vec!["yarn install --immutable"]);
    assert_eq!(suggestion.checks, vec![check("check", "yarn run check")]);

    let yarn_frozen = Fixture::default()
        .file("package.json", &package)
        .path_only("package-lock.json")
        .path_only("yarn.lock");
    let suggestion = yarn_frozen.suggest();
    assert_eq!(suggestion.setup, vec!["yarn install --frozen-lockfile"]);
    assert_eq!(suggestion.checks, vec![check("check", "yarn run check")]);

    let npm_ci = Fixture::default()
        .file(
            "package.json",
            &json!({"scripts": {"check": "eslint ."}, "dependencies": {"x": "1"}}).to_string(),
        )
        .path_only("package-lock.json");
    let suggestion = npm_ci.suggest();
    assert_eq!(suggestion.setup, vec!["npm ci"]);
    assert_eq!(suggestion.checks, vec![check("check", "npm run check")]);

    let npm_install = Fixture::default().file(
        "package.json",
        &json!({"scripts": {"check": "eslint ."}, "dependencies": {"x": "1"}}).to_string(),
    );
    let suggestion = npm_install.suggest();
    assert_eq!(suggestion.setup, vec!["npm install"]);
    assert_eq!(suggestion.checks, vec![check("check", "npm run check")]);

    let sin_deps = Fixture::default().file("package.json", &package);
    let suggestion = sin_deps.suggest();
    assert!(suggestion.setup.is_empty());
    assert_eq!(suggestion.checks, vec![check("check", "npm run check")]);
}

#[test]
fn node_workspaces_y_pnpm_workspace_solo_cuentan_la_raiz() {
    let root = Fixture::default()
        .file(
            "package.json",
            &json!({
                "workspaces": ["ui"],
                "scripts": {"test": "vitest run"},
                "devDependencies": {"vitest": "1"}
            })
            .to_string(),
        )
        .path_only("package-lock.json")
        .file(
            "ui/package.json",
            &json!({"scripts": {"check": "eslint .", "test": "vitest"}}).to_string(),
        )
        .path_only("ui/package-lock.json");
    let suggestion = root.suggest();
    assert_eq!(suggestion.setup, vec!["npm ci"]);
    assert_eq!(suggestion.checks, vec![check("test", "npm run test")]);

    let workspaces_objeto = Fixture::default()
        .file(
            "package.json",
            &json!({"workspaces": {"packages": ["ui"]}}).to_string(),
        )
        .file(
            "ui/package.json",
            &json!({"scripts": {"check": "eslint ."}}).to_string(),
        );
    assert!(workspaces_objeto.suggest().checks.is_empty());

    let pnpm_workspace = Fixture::default()
        .path_only("pnpm-workspace.yaml")
        .file(
            "package.json",
            &json!({"scripts": {"check": "eslint ."}}).to_string(),
        )
        .file(
            "ui/package.json",
            &json!({"scripts": {"check": "eslint .", "test": "vitest"}}).to_string(),
        )
        .path_only("ui/pnpm-lock.yaml")
        .file("ui/go.mod", "module ui\n");
    let suggestion = pnpm_workspace.suggest();
    assert!(suggestion.setup.is_empty());
    assert_eq!(
        suggestion.checks,
        vec![
            check("check", "npm run check"),
            check("ui: vet", "cd ui && go vet ./..."),
            check("ui: tests", "cd ui && go test ./..."),
        ]
    );
}

#[test]
fn node_scripts_omitidos_y_permitidos() {
    let cases = [
        ("vitest run", true),
        ("vitest --watch=false", true),
        ("vitest --watchAll=false", true),
        ("vitest --run --reporter=dot", true),
        ("echo Error: no test specified", false),
        ("echo \"Error: no test specified\" && exit 1", false),
        ("vitest -w", false),
        ("vitest --watch", false),
        ("vitest --watchAll", false),
        ("vitest --watch true", false),
        ("eslint --fix .", false),
        ("prettier --write .", false),
    ];
    for (script, included) in cases {
        let fixture = Fixture::default().file(
            "package.json",
            &package_with_scripts(json!({"check": script})),
        );
        let suggestion = fixture.suggest();
        if included {
            assert_eq!(
                suggestion.checks,
                vec![check("check", "npm run check")],
                "script incluido: {script}"
            );
        } else {
            assert!(
                suggestion.checks.is_empty(),
                "script omitido: {script} -> {:?}",
                suggestion.checks
            );
        }
    }
}

#[test]
fn carpetas_omitidas_y_caracteres_raros() {
    let omitted = [
        "e2e",
        "example",
        "examples",
        "fixtures",
        "docs",
        "demo",
        ".oculta",
        "-guion",
        "con espacio",
        "punto;comando",
        "dolar$x",
        "tilde-ñ",
        "a:b",
        "back`tick`",
        "comilla'",
        "pipe|",
    ];
    let allowed = ["A.b_c", "_inicio", "ok-1", "z_2"];
    let mut fixture = Fixture::default();
    for folder in omitted.iter().chain(allowed.iter()) {
        fixture = fixture.file(&format!("{folder}/go.mod"), "module x\n");
    }
    let suggestion = fixture.suggest();
    let mut expected = Vec::new();
    for folder in allowed {
        expected.push(check(
            &format!("{folder}: vet"),
            &format!("cd {folder} && go vet ./..."),
        ));
        expected.push(check(
            &format!("{folder}: tests"),
            &format!("cd {folder} && go test ./..."),
        ));
    }
    assert_eq!(suggestion.checks, expected);
    assert!(suggestion.setup.is_empty());
}

#[test]
fn orden_por_carpeta_node_rust_go_y_carpetas_alfabeticas() {
    let mut fixture = Fixture::default();
    for folder in ["b", "a"] {
        fixture = fixture
            .file(
                &format!("{folder}/package.json"),
                &package_with_scripts(json!({"check": "eslint ."})),
            )
            .file(&format!("{folder}/Cargo.toml"), "[package]\nname = \"x\"\n")
            .file(&format!("{folder}/go.mod"), "module x\n");
    }
    let suggestion = fixture.suggest();
    let names: Vec<&str> = suggestion
        .checks
        .iter()
        .map(|check| check.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "a: check",
            "a: tests",
            "a: vet",
            "a: tests 2",
            "b: check",
            "b: tests",
            "b: vet",
            "b: tests 2",
        ]
    );
    assert_eq!(suggestion.setup, Vec::<String>::new());
}

#[test]
fn rust_raiz_con_y_sin_workspace() {
    let sin = Fixture::default().file(
        "Cargo.toml",
        "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
    );
    let suggestion = sin.suggest();
    assert!(suggestion.setup.is_empty());
    assert_eq!(suggestion.checks, vec![check("tests", "cargo test")]);

    let con = Fixture::default().file("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n");
    let suggestion = con.suggest();
    assert_eq!(
        suggestion.checks,
        vec![check("tests", "cargo test --workspace")]
    );
}

#[test]
fn rust_primer_nivel_exclude_y_sin_raiz() {
    let sin_workspace = Fixture::default()
        .file(
            "Cargo.toml",
            "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
        )
        .file("app/Cargo.toml", "[package]\nname = \"app\"\n");
    let suggestion = sin_workspace.suggest();
    assert_eq!(
        suggestion.checks,
        vec![
            check("tests", "cargo test"),
            check("app: tests", "cd app && cargo test"),
        ]
    );

    let workspace_sin_exclude = Fixture::default()
        .file("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n")
        .file("app/Cargo.toml", "[package]\nname = \"app\"\n");
    let suggestion = workspace_sin_exclude.suggest();
    assert_eq!(
        suggestion.checks,
        vec![check("tests", "cargo test --workspace")]
    );

    let workspace_con_exclude = Fixture::default()
        .file(
            "Cargo.toml",
            "[workspace]\nmembers = []\nexclude = [\"app\"]\n",
        )
        .file("app/Cargo.toml", "[package]\nname = \"app\"\n");
    let suggestion = workspace_con_exclude.suggest();
    assert_eq!(
        suggestion.checks,
        vec![
            check("tests", "cargo test --workspace"),
            check("app: tests", "cd app && cargo test"),
        ]
    );

    let sin_raiz = Fixture::default()
        .file("app/Cargo.toml", "[package]\nname = \"app\"\n")
        .file("ws/Cargo.toml", "[workspace]\nmembers = []\n");
    let suggestion = sin_raiz.suggest();
    assert_eq!(
        suggestion.checks,
        vec![
            check("app: tests", "cd app && cargo test"),
            check("ws: tests", "cd ws && cargo test --workspace"),
        ]
    );
}

#[test]
fn go_raiz_y_carpeta() {
    let raiz = Fixture::default().file("go.mod", "module x\n");
    let suggestion = raiz.suggest();
    assert_eq!(
        suggestion.checks,
        vec![
            check("vet", "go vet ./..."),
            check("tests", "go test ./..."),
        ]
    );

    let carpeta = Fixture::default().file("api/go.mod", "module api\n");
    let suggestion = carpeta.suggest();
    assert_eq!(
        suggestion.checks,
        vec![
            check("api: vet", "cd api && go vet ./..."),
            check("api: tests", "cd api && go test ./..."),
        ]
    );
}

fn workflow_fixture(content: &str) -> Fixture {
    Fixture::default()
        .file("Cargo.toml", "[workspace]\nmembers = []\n")
        .file(".github/workflows/ci.yml", content)
}

#[test]
fn rust_formato_y_clippy_desde_los_flujos() {
    let run = workflow_fixture(
        "jobs:\n  test:\n    steps:\n      - run: cargo fmt --all -- --check\n      - run: cargo clippy --locked --workspace --all-targets -- -D warnings\n",
    );
    assert_eq!(
        run.suggest().checks,
        vec![
            check("formato", "cargo fmt --all -- --check"),
            check(
                "clippy",
                "cargo clippy --locked --workspace --all-targets -- -D warnings"
            ),
            check("tests", "cargo test --workspace"),
        ]
    );

    let guion = workflow_fixture(
        "      - run: cargo fmt --all --check\n      - run: cargo clippy --all-targets\n",
    );
    assert_eq!(
        guion.suggest().checks,
        vec![
            check("formato", "cargo fmt --all --check"),
            check("clippy", "cargo clippy --all-targets"),
            check("tests", "cargo test --workspace"),
        ]
    );

    let bloque = workflow_fixture(
        "      - name: formato\n        run: |\n          cargo fmt --all --check\n      - name: clippy\n        run: |\n          cargo clippy --workspace --all-targets -- -D warnings\n",
    );
    assert_eq!(
        bloque.suggest().checks,
        vec![
            check("formato", "cargo fmt --all --check"),
            check(
                "clippy",
                "cargo clippy --workspace --all-targets -- -D warnings"
            ),
            check("tests", "cargo test --workspace"),
        ]
    );

    let descartadas = workflow_fixture(
        "      - run: cargo fmt --all --check ${{ matrix.rust }}\n      - run: cargo fmt --all --check && echo ok\n      - run: cargo clippy --all-targets ${FLAGS}\n",
    );
    assert_eq!(
        descartadas.suggest().checks,
        vec![check("tests", "cargo test --workspace")]
    );
}

#[test]
fn rust_formato_y_clippy_en_orden_alfabetico_de_archivo() {
    let fixture = Fixture::default()
        .file("Cargo.toml", "[workspace]\nmembers = []\n")
        .file(
            ".github/workflows/a.yaml",
            "      - run: cargo fmt --all -- --check\n",
        )
        .file(
            ".github/workflows/b.yml",
            "      - run: cargo clippy --locked --workspace --all-targets -- -D warnings\n      - run: cargo fmt --all\n",
        );
    assert_eq!(
        fixture.suggest().checks,
        vec![
            check("formato", "cargo fmt --all -- --check"),
            check(
                "clippy",
                "cargo clippy --locked --workspace --all-targets -- -D warnings"
            ),
            check("tests", "cargo test --workspace"),
        ]
    );

    let solo_malo = Fixture::default()
        .file("Cargo.toml", "[workspace]\nmembers = []\n")
        .file(
            ".github/workflows/ci.yml",
            "      - run: cargo clippy --all-targets -- -D warnings\n",
        );
    assert_eq!(
        solo_malo.suggest().checks,
        vec![
            check("clippy", "cargo clippy --all-targets -- -D warnings"),
            check("tests", "cargo test --workspace"),
        ]
    );
}

#[test]
fn manifiestos_ilegibles_o_no_utf8_se_ignoran() {
    let fixture = Fixture::default()
        .bytes("package.json", &[0xff, 0xfe])
        .file("Cargo.toml", "[workspace\nno valido")
        .bytes("go.mod", &[0xff, 0x00])
        .file(".github/workflows/ci.yml", "      - run: cargo fmt --all\n")
        .file(
            "app/package.json",
            &package_with_scripts(json!({"check": "eslint ."})),
        )
        .file("app/Cargo.toml", "[package]\nname = \"app\"\n")
        .file("app/go.mod", "module app\n")
        .file("roto/package.json", "{ \"scripts\": }")
        .file("roto/Cargo.toml", "[package]\nname = \"roto\"\n");
    let suggestion = fixture.suggest();
    assert_eq!(
        suggestion.checks,
        vec![
            check("app: check", "cd app && npm run check"),
            check("app: tests", "cd app && cargo test"),
            check("app: vet", "cd app && go vet ./..."),
            check("app: tests 2", "cd app && go test ./..."),
            check("roto: tests", "cd roto && cargo test"),
        ]
    );
    assert_eq!(suggestion.setup, Vec::<String>::new());
}

#[test]
fn nombres_repetidos_toman_el_primer_numero_libre() {
    let fixture = Fixture::default()
        .file("Cargo.toml", "[package]\nname = \"x\"\n")
        .file("go.mod", "module x\n")
        .file("app/Cargo.toml", "[package]\nname = \"app\"\n")
        .file("app/go.mod", "module app\n");
    let suggestion = fixture.suggest();
    assert_eq!(
        suggestion.checks,
        vec![
            check("tests", "cargo test"),
            check("vet", "go vet ./..."),
            check("tests 2", "go test ./..."),
            check("app: tests", "cd app && cargo test"),
            check("app: vet", "cd app && go vet ./..."),
            check("app: tests 2", "cd app && go test ./..."),
        ]
    );
}

#[test]
fn proyecto_tipo_ariadna() {
    let fixture = Fixture::default()
        .file(
            "Cargo.toml",
            "[workspace]\nmembers = [\"src-tauri\", \"crates/core\"]\n",
        )
        .file(
            "ui/package.json",
            &json!({
                "scripts": {
                    "dev": "vite dev",
                    "build": "vite build",
                    "check": "svelte-check",
                    "test": "vitest run"
                }
            })
            .to_string(),
        )
        .path_only("ui/package-lock.json")
        .file(
            "e2e/package.json",
            &json!({"scripts": {"test": "playwright test"}}).to_string(),
        )
        .path_only("e2e/package-lock.json");
    let suggestion = fixture.suggest();
    assert_eq!(suggestion.setup, vec!["cd ui && npm ci"]);
    assert_eq!(
        suggestion.checks,
        vec![
            check("tests", "cargo test --workspace"),
            check("ui: check", "cd ui && npm run check"),
            check("ui: test", "cd ui && npm run test"),
        ]
    );
}

#[test]
fn suggest_es_pura_y_determinista() {
    let fixture = Fixture::default()
        .file("Cargo.toml", "[workspace]\nmembers = []\n")
        .file(
            "ui/package.json",
            &package_with_scripts(json!({"check": "eslint .", "test": "vitest"})),
        )
        .path_only("ui/package-lock.json")
        .file("api/go.mod", "module api\n")
        .file(
            ".github/workflows/ci.yml",
            "      - run: cargo fmt --all -- --check\n",
        );
    let tree = fixture.tree();
    let first = suggest(&tree);
    let second = suggest(&tree);
    assert_eq!(first, second);
    assert_eq!(tree, fixture.tree());

    let mut reversed = tree.clone();
    reversed.paths.reverse();
    assert_eq!(suggest(&reversed), first);
}

#[test]
fn ordenes_que_corrigen_en_vez_de_comprobar_se_descartan() {
    let flujo = "run: cargo fmt --all\nrun: cargo clippy --fix\n\
                 run: cargo fmt -- --check\nrun: cargo clippy\n";
    let files = [
        ("Cargo.toml", "[workspace]\n"),
        (".github/workflows/ci.yml", flujo),
    ];
    let tree = harness_workspace::SourceTree {
        paths: files.iter().map(|(path, _)| path.to_string()).collect(),
        files: files
            .iter()
            .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
            .collect(),
    };
    let commands: Vec<String> = harness_core::suggest(&tree)
        .checks
        .into_iter()
        .map(|check| check.command)
        .collect();
    assert_eq!(
        commands,
        [
            "cargo fmt -- --check",
            "cargo clippy",
            "cargo test --workspace"
        ]
    );
}
