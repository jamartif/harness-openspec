//! Programa de terminal para probar el motor del flujo ligero.
//!
//! Ejecuta una petición con agentes reales, muestra los eventos según ocurren,
//! enseña la propuesta o el resultado y pide órdenes por la entrada estándar.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use harness_agents::{CliAgentRunner, ModelChoice, SearchDirs};
use harness_core::{
    ApprovalView, Check, CoreError, Decision, Depth, Engine, EventKind, Finding, Models, NewRun,
    Phase, ProjectConfig, Review, ReviewKind, Role, Run, RunKind, Scope, ScopeChoice,
    ScopeDecision, Scoping, Store,
};
use harness_workspace::{ChangeStatus, ChangedFile};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio_util::sync::CancellationToken;

const AYUDA: &str = "\
Uso:
  run <repo> <rama> <petición> [--bug] [--full] [--setup CMD]... [--check NOMBRE=CMD]...
      [--docs CARPETA]... [--data DIR] [--drafter cli:modelo]
      [--reviewer cli:modelo] [--implementer cli:modelo]
      [--escalation cli:modelo] [--token-limit N]
  run --resume <id> --data DIR [--drafter cli:modelo]
      [--reviewer cli:modelo] [--implementer cli:modelo]
      [--escalation cli:modelo]

Ejecuta el flujo ligero de OpenSpec sobre <repo>, partiendo de <rama>, y deja
la rama entregada como harness/<id>. No cambia la rama activa del repositorio.

Opciones:
  --bug                   La petición describe un bug que hay que reproducir.
  --full                  Revisión completa: alcance antes de redactar y cuatro
                          revisores. No se aplica a un bug.
  --setup CMD             Comando de preparación; se puede repetir.
  --check NOMBRE=CMD      Comprobación del proyecto; se puede repetir.
  --docs CARPETA          Carpeta de documentos del proyecto; se puede repetir.
  --data DIR              Carpeta de datos. Por omisión:
                          ~/Library/Application Support/harness-openspec-cli
  --drafter cli:modelo[#esfuerzo]    Agente que redacta la propuesta.
  --reviewer cli:modelo[#esfuerzo]   Agente que revisa la propuesta y el diff.
  --implementer cli:modelo[#esfuerzo] Agente que implementa las tareas.
  --escalation cli:modelo[#esfuerzo] Modelo de refuerzo: un tercer intento tras dos fallos.
  --token-limit N         Parar al llegar a N tokens; r permite seguir.
                          Las CLI admitidas son claude, codex, copilot y opencode.
  --resume <id>           Reanuda una ejecución guardada; requiere --data.
  -h, --help              Muestra esta ayuda.

Órdenes durante la ejecución:
  a                       Aprobar el alcance, la propuesta o el resultado mostrado.
  c <comentario>          Pedir otro alcance o cambios en la propuesta o en el código.
  e <comentario>          Pedir cambios en lo especificado (solo al ver el resultado).
  r                       Reintentar (solo cuando necesita ayuda).
  p [comentario]          Corregir la propuesta (cuando necesita ayuda).
  d                       Descartar (solo cuando necesita ayuda; pide confirmación).
  q                       Salir sin aprobar ni descartar.

Aviso: las comprobaciones ejecutan código escrito por el agente con los
permisos del usuario, sin sandbox. Los agentes gastan cuota de tus cuentas.

Códigos de salida:
  0  entregado, descartado o salida con q
  1  error
  2  argumentos incorrectos
  130 interrumpido con SIGINT o SIGTERM
";

#[derive(Default)]
struct Overrides {
    drafter: Option<ModelChoice>,
    reviewer: Option<ModelChoice>,
    implementer: Option<ModelChoice>,
    escalation: Option<ModelChoice>,
}

impl Overrides {
    fn any(&self) -> bool {
        self.drafter.is_some()
            || self.reviewer.is_some()
            || self.implementer.is_some()
            || self.escalation.is_some()
    }

    fn apply(&self, models: &mut Models) {
        if let Some(choice) = &self.drafter {
            models.drafter = choice.clone();
        }
        if let Some(choice) = &self.reviewer {
            models.reviewer = choice.clone();
        }
        if let Some(choice) = &self.implementer {
            models.implementer = choice.clone();
        }
        if let Some(choice) = &self.escalation {
            models.escalation = Some(choice.clone());
        }
    }
}

struct Parsed {
    resume: Option<String>,
    positionals: Vec<String>,
    setup: Vec<String>,
    checks: Vec<Check>,
    data: Option<PathBuf>,
    docs: Vec<PathBuf>,
    overrides: Overrides,
    bug: bool,
    full: bool,
    token_limit: Option<u64>,
}

enum Purpose {
    New {
        repo: PathBuf,
        branch: String,
        request: String,
        kind: RunKind,
    },
    Resume {
        id: String,
    },
}

struct Prepared {
    purpose: Purpose,
    data_dir: PathBuf,
    setup: Vec<String>,
    checks: Vec<Check>,
    docs: Vec<PathBuf>,
    overrides: Overrides,
    token_limit: Option<u64>,
    depth: Depth,
}

enum SessionError {
    Signal,
    Runtime(String),
}

#[tokio::main]
async fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{AYUDA}");
        return ExitCode::SUCCESS;
    }

    let parsed = match parse_args(raw) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("Error: {message}");
            eprintln!("Usa --help para ver la ayuda.");
            return ExitCode::from(2);
        }
    };

    let prepared = match prepare(parsed) {
        Ok(prepared) => prepared,
        Err(message) => {
            eprintln!("Error: {message}");
            eprintln!("Usa --help para ver la ayuda.");
            return ExitCode::from(2);
        }
    };

    println!(
        "AVISO: las comprobaciones ejecutan código escrito por el agente con los permisos del usuario, sin sandbox."
    );

    let store = Store::new(&prepared.data_dir);
    let dirs = SearchDirs::from_system();
    let runner = Arc::new(CliAgentRunner::new(dirs.clone()));
    let engine = Engine::new(store.clone(), runner, dirs);

    let code = match run(prepared, &store, &engine).await {
        Ok(code) => code,
        Err(message) => {
            eprintln!("Error: {}", clean(&message));
            1
        }
    };
    io::stdout().flush().ok();
    // Al volver de `main`, Tokio esperaría a la lectura pendiente del teclado.
    std::process::exit(i32::from(code))
}

fn parse_args(args: Vec<String>) -> Result<Parsed, String> {
    let mut resume = None;
    let mut positionals = Vec::new();
    let mut setup = Vec::new();
    let mut checks = Vec::new();
    let mut data = None;
    let mut docs = Vec::new();
    let mut overrides = Overrides::default();
    let mut bug = false;
    let mut full = false;
    let mut token_limit = None;
    let mut options_done = false;
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].clone();
        index += 1;
        if options_done {
            positionals.push(arg);
            continue;
        }
        if arg == "--" {
            options_done = true;
            continue;
        }
        match arg.as_str() {
            "--resume" => {
                if resume.is_some() {
                    return Err("--resume solo se puede indicar una vez".to_owned());
                }
                resume = Some(take_value(&args, &mut index, "--resume")?);
            }
            "--data" => {
                data = Some(PathBuf::from(take_value(&args, &mut index, "--data")?));
            }
            "--docs" => {
                let folder = take_value(&args, &mut index, "--docs")?;
                if folder.trim().is_empty() {
                    return Err("--docs requiere una carpeta no vacía".to_owned());
                }
                docs.push(PathBuf::from(folder));
            }
            "--bug" => {
                bug = true;
            }
            "--full" => {
                full = true;
            }
            "--escalation" => {
                overrides.escalation = Some(parse_model(&take_value(
                    &args,
                    &mut index,
                    "--escalation",
                )?)?);
            }
            "--token-limit" => {
                let value = take_value(&args, &mut index, "--token-limit")?;
                let limit = value
                    .parse::<u64>()
                    .ok()
                    .filter(|limit| *limit > 0)
                    .ok_or_else(|| {
                        format!("--token-limit espera un número, no «{}»", clean(&value))
                    })?;
                token_limit = Some(limit);
            }
            "--setup" => {
                let command = take_value(&args, &mut index, "--setup")?;
                if command.trim().is_empty() {
                    return Err("--setup requiere un comando no vacío".to_owned());
                }
                setup.push(command);
            }
            "--check" => {
                let value = take_value(&args, &mut index, "--check")?;
                let Some((name, command)) = value.split_once('=') else {
                    return Err(format!("--check espera NOMBRE=CMD, no «{}»", clean(&value)));
                };
                let name = name.trim();
                let command = command.trim();
                if name.is_empty() {
                    return Err("el nombre de --check no puede estar vacío".to_owned());
                }
                if command.is_empty() {
                    return Err(format!(
                        "la comprobación «{}» no tiene comando",
                        clean(name)
                    ));
                }
                checks.push(Check {
                    name: name.to_owned(),
                    command: command.to_owned(),
                    fix: None,
                });
            }
            "--drafter" => {
                overrides.drafter =
                    Some(parse_model(&take_value(&args, &mut index, "--drafter")?)?);
            }
            "--reviewer" => {
                overrides.reviewer =
                    Some(parse_model(&take_value(&args, &mut index, "--reviewer")?)?);
            }
            "--implementer" => {
                overrides.implementer = Some(parse_model(&take_value(
                    &args,
                    &mut index,
                    "--implementer",
                )?)?);
            }
            other if other.starts_with('-') => {
                return Err(format!("opción desconocida: {}", clean(other)));
            }
            _ => positionals.push(arg),
        }
    }

    if resume.is_some() {
        if !positionals.is_empty() {
            return Err("--resume no admite repositorio, rama ni petición".to_owned());
        }
        if data.is_none() {
            return Err("--resume requiere --data DIR".to_owned());
        }
        if !setup.is_empty() {
            return Err("--setup no se puede usar con --resume".to_owned());
        }
        if !checks.is_empty() {
            return Err("--check no se puede usar con --resume".to_owned());
        }
        if !docs.is_empty() {
            return Err("--docs no se puede usar con --resume".to_owned());
        }
        if bug {
            return Err("--bug no se puede usar con --resume".to_owned());
        }
        if full {
            return Err("--full no se puede usar con --resume".to_owned());
        }
        if token_limit.is_some() {
            return Err("--token-limit no se puede usar con --resume".to_owned());
        }
    } else {
        if positionals.len() != 3 {
            return Err(
                "faltan argumentos: se esperan <repo> <rama> <petición> o --resume <id> --data DIR"
                    .to_owned(),
            );
        }
        if positionals[0].trim().is_empty() {
            return Err("el repositorio no puede estar vacío".to_owned());
        }
        if positionals[1].trim().is_empty() {
            return Err("la rama no puede estar vacía".to_owned());
        }
        if positionals[2].trim().is_empty() {
            return Err("la petición no puede estar vacía".to_owned());
        }
    }

    Ok(Parsed {
        resume,
        positionals,
        setup,
        checks,
        data,
        docs,
        overrides,
        bug,
        full,
        token_limit,
    })
}

fn take_value(args: &[String], index: &mut usize, option: &str) -> Result<String, String> {
    let Some(value) = args.get(*index) else {
        return Err(format!("falta el valor para {option}"));
    };
    if value.starts_with("--") {
        return Err(format!("falta el valor para {option}"));
    }
    *index += 1;
    Ok(value.clone())
}

fn parse_model(text: &str) -> Result<ModelChoice, String> {
    let choice: ModelChoice = text
        .parse()
        .map_err(|err: String| format!("modelo no válido «{}»: {err}", clean(text)))?;
    if choice.model.trim().is_empty() {
        return Err("el modelo no puede estar vacío".to_owned());
    }
    Ok(choice)
}

fn prepare(parsed: Parsed) -> Result<Prepared, String> {
    let data_dir = match parsed.data {
        Some(path) => absolute_path(&path),
        None => default_data_dir()?,
    };

    let purpose = if let Some(id) = parsed.resume {
        Purpose::Resume { id }
    } else {
        let repo_input = Path::new(&parsed.positionals[0]);
        let repo = canonical_for_compare(repo_input);
        let data_compared = canonical_for_compare(&data_dir);
        if data_compared.starts_with(&repo) {
            return Err(format!(
                "--data no puede estar dentro del repositorio: {}",
                clean(&data_dir.display().to_string())
            ));
        }
        Purpose::New {
            repo,
            branch: parsed.positionals[1].clone(),
            request: parsed.positionals[2].clone(),
            kind: if parsed.bug {
                RunKind::Bug
            } else {
                RunKind::Change
            },
        }
    };

    let docs = parsed
        .docs
        .iter()
        .map(|folder| canonical_for_compare(folder))
        .collect();
    Ok(Prepared {
        purpose,
        data_dir,
        setup: parsed.setup,
        checks: parsed.checks,
        docs,
        overrides: parsed.overrides,
        token_limit: parsed.token_limit,
        depth: if parsed.full {
            Depth::Full
        } else {
            Depth::Quick
        },
    })
}

fn default_data_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| "no se encontró la variable HOME para la carpeta de datos".to_owned())?;
    Ok(home.join("Library/Application Support/harness-openspec-cli"))
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

fn lexical_absolute(path: &Path) -> PathBuf {
    let mut out = if path.is_absolute() {
        PathBuf::from("/")
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
    };
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

fn canonical_for_compare(path: &Path) -> PathBuf {
    let absolute = lexical_absolute(path);
    if let Ok(canonical) = fs::canonicalize(&absolute) {
        return canonical;
    }
    let mut current = absolute.clone();
    let mut suffix = Vec::new();
    loop {
        let Some(parent) = current.parent().map(Path::to_path_buf) else {
            return absolute;
        };
        if let Some(name) = current.file_name() {
            suffix.push(name.to_os_string());
        }
        if let Ok(canonical) = fs::canonicalize(&parent) {
            let mut result = canonical;
            for part in suffix.iter().rev() {
                result.push(part);
            }
            return result;
        }
        if parent == current {
            return absolute;
        }
        current = parent;
    }
}

async fn run(prepared: Prepared, store: &Store, engine: &Engine) -> Result<u8, String> {
    let cancel = CancellationToken::new();
    install_signal_handler(cancel.clone())
        .map_err(|err| format!("no se pudo instalar el control de señales: {err}"))?;

    let (id, initial_run, pending_models) = match prepared.purpose {
        Purpose::Resume { id } => {
            let run = store
                .load(&id)
                .map_err(|err| format!("no se pudo cargar la ejecución {id}: {err}"))?;
            print_identity(&prepared.data_dir, &id);
            let pending = if prepared.overrides.any() {
                let mut models = run.models.clone();
                prepared.overrides.apply(&mut models);
                if run.phase != Phase::NeedsHelp {
                    println!(
                        "Aviso: los modelos indicados solo se aplicarán si la ejecución pide ayuda y se reintenta."
                    );
                }
                Some(models)
            } else {
                None
            };
            (id, run, pending)
        }
        Purpose::New {
            repo,
            branch,
            request,
            kind,
        } => {
            let mut models = Models::default();
            prepared.overrides.apply(&mut models);
            let run = engine
                .start(NewRun {
                    request,
                    project: ProjectConfig {
                        repo,
                        base_branch: branch,
                        setup: prepared.setup,
                        checks: prepared.checks,
                        check_timeout_secs: harness_core::DEFAULT_CHECK_TIMEOUT_SECS,
                        documents: prepared.docs,
                        document_exclusions: Vec::new(),
                        token_limit: prepared.token_limit,
                    },
                    models,
                    kind,
                    depth: prepared.depth,
                    skills: Vec::new(),
                    agents: Vec::new(),
                    corrects: None,
                })
                .map_err(|err| format!("no se pudo iniciar la ejecución: {err}"))?;
            print_identity(&prepared.data_dir, &run.id);
            (run.id.clone(), run, None)
        }
    };

    let mut cursor = store.events(&id).map(|events| events.len()).unwrap_or(0);
    let mut input = BufReader::new(tokio::io::stdin());
    let result = session_loop(
        &id,
        initial_run,
        pending_models,
        &mut cursor,
        &mut input,
        store,
        engine,
        &cancel,
    )
    .await;

    match &result {
        Err(SessionError::Signal) => {
            println!("\nInterrumpido por una señal. La ejecución queda guardada.");
            print_resume_command(&prepared.data_dir, &id);
        }
        Err(SessionError::Runtime(message)) => {
            eprintln!("Error: {}", clean(message));
        }
        Ok(_) => {}
    }

    if let Ok(run) = store.load(&id) {
        print_usage(&run);
    }
    io::stdout().flush().ok();

    match result {
        Ok(code) => Ok(code),
        Err(SessionError::Signal) => Ok(130),
        Err(SessionError::Runtime(_)) => Ok(1),
    }
}

fn install_signal_handler(cancel: CancellationToken) -> io::Result<()> {
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = interrupt.recv() => cancel.cancel(),
                _ = terminate.recv() => cancel.cancel(),
            }
        }
    });
    Ok(())
}

fn print_identity(data_dir: &Path, id: &str) {
    println!("Ejecución: {id}");
    println!("Carpeta de datos: {}", data_dir.display());
    print_resume_command(data_dir, id);
}

fn print_resume_command(data_dir: &Path, id: &str) {
    let executable = std::env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "run".to_owned());
    println!(
        "Para reanudar: {} --resume {} --data {}",
        shell_quote(&executable),
        shell_quote(id),
        shell_quote(&data_dir.to_string_lossy())
    );
}

fn shell_quote(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "-_./:@%+=,".contains(ch))
    {
        return text.to_owned();
    }
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_control() && ch != '\n' && ch != '\t' {
                '?'
            } else {
                ch
            }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
async fn session_loop(
    id: &str,
    mut run: Run,
    mut pending_models: Option<Models>,
    cursor: &mut usize,
    input: &mut BufReader<tokio::io::Stdin>,
    store: &Store,
    engine: &Engine,
    cancel: &CancellationToken,
) -> Result<u8, SessionError> {
    if cancel.is_cancelled() {
        return Err(SessionError::Signal);
    }
    loop {
        if cancel.is_cancelled() {
            return Err(SessionError::Signal);
        }
        match run.phase.clone() {
            Phase::Preparing
            | Phase::Scoping
            | Phase::Drafting
            | Phase::ReviewingSpec
            | Phase::Implementing { .. }
            | Phase::ReviewingDiff
            | Phase::Delivering => {
                run = match advance_with_events(engine, store, id, cancel, cursor).await {
                    Ok(run) => run,
                    Err(CoreError::Cancelled) => return Err(SessionError::Signal),
                    Err(err) => return Err(SessionError::Runtime(err.to_string())),
                };
                if cancel.is_cancelled() {
                    return Err(SessionError::Signal);
                }
            }
            Phase::AwaitingScope => {
                let Some(scoping) = &run.scoping else {
                    return Err(SessionError::Runtime(
                        "la ejecución no tiene alcance que mostrar".to_owned(),
                    ));
                };
                show_scope(scoping);

                let answer = prompt(
                    input,
                    cancel,
                    "Orden [a = aprobar la recomendada, c <comentario> = pedir otro, q = salir]: ",
                )
                .await?;
                let line = match answer {
                    Answer::Line(line) => line.trim().to_owned(),
                    Answer::Eof => return Ok(0),
                    Answer::Cancelled => return Err(SessionError::Signal),
                };
                let choice = if line == "q" {
                    return Ok(0);
                } else if line == "a" {
                    ScopeChoice::Approve {
                        revision: scoping.revision,
                        decision: ScopeDecision {
                            alternative: scoping.proposal.recommended,
                            answers: vec![String::new(); scoping.proposal.questions.len()],
                            comment: String::new(),
                        },
                    }
                } else if let Some(comment) = comment_after(&line, 'c') {
                    if comment.is_empty() {
                        println!("El comentario no puede estar vacío.");
                        continue;
                    }
                    ScopeChoice::RequestChanges {
                        revision: scoping.revision,
                        comment,
                    }
                } else {
                    println!("Orden no reconocida; repite la orden.");
                    continue;
                };
                run = engine
                    .decide_scope(id, choice)
                    .await
                    .map_err(|err| SessionError::Runtime(err.to_string()))?;
                print_new_events(store, id, cursor);
            }
            Phase::AwaitingSpec => {
                let view = engine
                    .approval_view(id)
                    .await
                    .map_err(|err| SessionError::Runtime(err.to_string()))?;
                if cancel.is_cancelled() {
                    return Err(SessionError::Signal);
                }
                show_spec(&view);

                let answer = prompt(
                    input,
                    cancel,
                    "Orden [a = aprobar, c <comentario> = pedir cambios, q = salir]: ",
                )
                .await?;
                let line = match answer {
                    Answer::Line(line) => line.trim().to_owned(),
                    Answer::Eof => return Ok(0),
                    Answer::Cancelled => return Err(SessionError::Signal),
                };
                if line == "q" {
                    return Ok(0);
                } else if line == "a" {
                    match engine
                        .decide(id, Decision::Approve { tree: view.tree })
                        .await
                    {
                        Ok(updated) => {
                            run = updated;
                            print_new_events(store, id, cursor);
                        }
                        Err(CoreError::StaleApproval) => {
                            println!(
                                "La propuesta cambió desde que se mostró; se vuelve a mostrar."
                            );
                        }
                        Err(err) => return Err(SessionError::Runtime(err.to_string())),
                    }
                } else if let Some(comment) = comment_after(&line, 'c') {
                    if comment.is_empty() {
                        println!("El comentario no puede estar vacío.");
                        continue;
                    }
                    match engine
                        .decide(
                            id,
                            Decision::RequestChanges {
                                tree: view.tree,
                                comment,
                                scope: Scope::Spec,
                                skip_review: false,
                            },
                        )
                        .await
                    {
                        Ok(updated) => {
                            run = updated;
                            print_new_events(store, id, cursor);
                        }
                        Err(CoreError::StaleApproval) => {
                            println!(
                                "La propuesta cambió desde que se mostró; se vuelve a mostrar."
                            );
                        }
                        Err(err) => return Err(SessionError::Runtime(err.to_string())),
                    }
                } else {
                    println!("Orden no reconocida; repite la orden.");
                }
            }
            Phase::AwaitingResult => {
                let view = engine
                    .approval_view(id)
                    .await
                    .map_err(|err| SessionError::Runtime(err.to_string()))?;
                if cancel.is_cancelled() {
                    return Err(SessionError::Signal);
                }
                show_result(&view);

                let answer = prompt(
                    input,
                    cancel,
                    "Orden [a = aprobar, c <comentario> = corregir código, e <comentario> = cambiar lo especificado, q = salir]: ",
                )
                .await?;
                let line = match answer {
                    Answer::Line(line) => line.trim().to_owned(),
                    Answer::Eof => return Ok(0),
                    Answer::Cancelled => return Err(SessionError::Signal),
                };
                if line == "q" {
                    return Ok(0);
                } else if line == "a" {
                    match engine
                        .decide(id, Decision::Approve { tree: view.tree })
                        .await
                    {
                        Ok(updated) => {
                            run = updated;
                            print_new_events(store, id, cursor);
                        }
                        Err(CoreError::StaleApproval) => {
                            println!(
                                "El resultado cambió desde que se mostró; se vuelve a mostrar."
                            );
                        }
                        Err(err) => return Err(SessionError::Runtime(err.to_string())),
                    }
                } else if let Some((scope, comment)) = comment_after(&line, 'c')
                    .map(|comment| (Scope::Code, comment))
                    .or_else(|| comment_after(&line, 'e').map(|comment| (Scope::Spec, comment)))
                {
                    if comment.is_empty() {
                        println!("El comentario no puede estar vacío.");
                        continue;
                    }
                    match engine
                        .decide(
                            id,
                            Decision::RequestChanges {
                                tree: view.tree,
                                comment,
                                scope,
                                skip_review: false,
                            },
                        )
                        .await
                    {
                        Ok(updated) => {
                            run = updated;
                            print_new_events(store, id, cursor);
                        }
                        Err(CoreError::StaleApproval) => {
                            println!(
                                "El resultado cambió desde que se mostró; se vuelve a mostrar."
                            );
                        }
                        Err(err) => return Err(SessionError::Runtime(err.to_string())),
                    }
                } else {
                    println!("Orden no reconocida; repite la orden.");
                }
            }
            Phase::NeedsHelp => {
                if cancel.is_cancelled() {
                    return Err(SessionError::Signal);
                }
                println!("\n===== NECESITA AYUDA =====");
                if let Some(help) = &run.help {
                    println!("Motivo: {}", clean(&help.reason));
                    println!("Detalle:\n{}", clean(&help.detail));
                } else {
                    println!("La ejecución pidió ayuda sin detalle.");
                }
                let token_limit = run.help.as_ref().is_some_and(|help| help.token_limit);
                let can_revise = !token_limit
                    && run.help.as_ref().is_some_and(|help| {
                        matches!(help.resume_phase, Phase::Implementing { .. })
                    });
                let question = if token_limit {
                    "Orden [r = seguir, d = descartar, q = salir]: "
                } else if can_revise {
                    "Orden [r = reintentar, p [comentario] = corregir la propuesta, d = descartar, q = salir]: "
                } else {
                    "Orden [r = reintentar, d = descartar, q = salir]: "
                };
                let answer = prompt(input, cancel, question).await?;
                let line = match answer {
                    Answer::Line(line) => line.trim().to_owned(),
                    Answer::Eof => return Ok(0),
                    Answer::Cancelled => return Err(SessionError::Signal),
                };
                if line == "q" {
                    return Ok(0);
                } else if line == "r" {
                    let models = pending_models.take();
                    match engine.retry(id, models, None, None).await {
                        Ok(updated) => {
                            run = updated;
                            print_new_events(store, id, cursor);
                        }
                        Err(err) => return Err(SessionError::Runtime(err.to_string())),
                    }
                } else if let Some(comment) = comment_after(&line, 'p') {
                    if !can_revise {
                        println!("La ejecución no admite corregir la propuesta en esta fase.");
                        continue;
                    }
                    match engine.revise(id, &comment).await {
                        Ok(updated) => {
                            run = updated;
                            print_new_events(store, id, cursor);
                        }
                        Err(CoreError::WrongPhase) => {
                            println!("La ejecución no admite corregir la propuesta en esta fase.");
                        }
                        Err(err) => return Err(SessionError::Runtime(err.to_string())),
                    }
                } else if line == "d" {
                    let question = format!(
                        "Escribe el id {} para confirmar el descarte (otra cosa lo cancela): ",
                        id
                    );
                    let answer = prompt(input, cancel, &question).await?;
                    match answer {
                        Answer::Line(confirmation) if confirmation.trim() == id => {
                            match engine.discard(id).await {
                                Ok(_) => {
                                    print_new_events(store, id, cursor);
                                    println!("Ejecución descartada.");
                                    return Ok(0);
                                }
                                Err(err) => {
                                    return Err(SessionError::Runtime(err.to_string()));
                                }
                            }
                        }
                        Answer::Line(_) => {
                            println!("El id no coincide; no se descarta.");
                        }
                        Answer::Eof => return Ok(0),
                        Answer::Cancelled => return Err(SessionError::Signal),
                    }
                } else {
                    println!("Orden no reconocida; repite la orden.");
                }
            }
            Phase::Delivered => {
                show_delivery(&run);
                return Ok(0);
            }
            Phase::Discarded => {
                println!("La ejecución está descartada.");
                return Ok(0);
            }
        }
    }
}

fn show_scope(scoping: &Scoping) {
    let proposal = &scoping.proposal;
    println!("\n===== ALCANCE =====");
    println!("Para qué: {}", clean(&proposal.goal));
    println!("Qué incluye:");
    for item in &proposal.included {
        println!("  - {}", clean(item));
    }
    if !proposal.excluded.is_empty() {
        println!("Qué deja fuera:");
        for item in &proposal.excluded {
            println!("  - {}", clean(item));
        }
    }
    println!("Cómo hacerlo:");
    for (index, alternative) in proposal.alternatives.iter().enumerate() {
        let recommended = if index == proposal.recommended {
            " (recomendada)"
        } else {
            ""
        };
        println!(
            "  - {}{recommended}: {} {}",
            clean(&alternative.name),
            clean(&alternative.description),
            clean(&alternative.tradeoffs)
        );
    }
    for question in &proposal.questions {
        println!("Duda: {}", clean(&question.question));
        println!("  Si no respondes: {}", clean(&question.assumption));
    }
}

fn comment_after(line: &str, command: char) -> Option<String> {
    let rest = line.strip_prefix(command)?;
    if rest.is_empty() {
        return Some(String::new());
    }
    if rest.chars().next().is_some_and(char::is_whitespace) {
        return Some(rest.trim().to_owned());
    }
    None
}

enum Answer {
    Line(String),
    Eof,
    Cancelled,
}

async fn prompt(
    input: &mut BufReader<tokio::io::Stdin>,
    cancel: &CancellationToken,
    question: &str,
) -> Result<Answer, SessionError> {
    print!("{}", clean(question));
    io::stdout().flush().ok();
    if cancel.is_cancelled() {
        return Ok(Answer::Cancelled);
    }
    let mut line = String::new();
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Ok(Answer::Cancelled),
        result = input.read_line(&mut line) => match result {
            Ok(0) => Ok(Answer::Eof),
            Ok(_) => Ok(Answer::Line(line)),
            Err(err) => Err(SessionError::Runtime(format!("no se pudo leer la entrada: {err}"))),
        },
    }
}

async fn advance_with_events(
    engine: &Engine,
    store: &Store,
    id: &str,
    cancel: &CancellationToken,
    cursor: &mut usize,
) -> Result<Run, CoreError> {
    let on_change = |_: &Run| {};
    let mut advance = Box::pin(engine.advance(id, cancel, &on_change));
    let mut ticker = tokio::time::interval(Duration::from_millis(75));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            result = &mut advance => {
                print_new_events(store, id, cursor);
                return result;
            }
            _ = ticker.tick() => {
                print_new_events(store, id, cursor);
            }
        }
    }
}

fn print_new_events(store: &Store, id: &str, cursor: &mut usize) {
    match store.events(id) {
        Ok(events) => {
            if *cursor > events.len() {
                *cursor = events.len();
            }
            for event in events.iter().skip(*cursor) {
                let kind = match event.kind {
                    EventKind::Info => "info",
                    EventKind::Warning => "warning",
                    EventKind::Error => "error",
                };
                println!("[{}] {}: {}", clean(&event.at), kind, clean(&event.message));
            }
            *cursor = events.len();
            io::stdout().flush().ok();
        }
        Err(err) => {
            eprintln!(
                "Aviso: no se pudieron leer los eventos: {}",
                clean(&err.to_string())
            );
        }
    }
}

fn show_spec(view: &ApprovalView) {
    let run = &view.run;
    let Some(change) = &run.change else {
        println!("\n===== PROPUESTA PARA APROBAR =====");
        println!("La ejecución no tiene propuesta guardada.");
        return;
    };
    println!("\n===== PROPUESTA PARA APROBAR =====");
    println!("Título: {}", clean(&change.title));
    println!("Cambio: {}", clean(&change.id));
    if change.open_questions.is_empty() {
        println!("Dudas abiertas: ninguna");
    } else {
        println!("Dudas abiertas:");
        for question in &change.open_questions {
            println!("  - {}", clean(question));
        }
    }

    println!("Tareas ({}):", change.tasks.len());
    for (index, task) in change.tasks.iter().enumerate() {
        println!("  {}. {}", index + 1, clean(&task.title));
        if !task.files.is_empty() {
            let files: Vec<String> = task.files.iter().map(|path| clean(path)).collect();
            println!("     Archivos: {}", files.join(", "));
        }
        println!("     Instrucciones:");
        for line in clean(&task.instructions).lines() {
            println!("       {line}");
        }
    }

    show_reviews("Revisión de la propuesta", &run.spec_reviews);

    println!("Archivos de la propuesta en la copia:");
    if view.documents.is_empty() {
        println!("  (no se encontraron archivos de la propuesta)");
    }
    for document in &view.documents {
        println!(
            "--- openspec/changes/{}/{} ---",
            clean(&change.id),
            clean(&document.path)
        );
        print!("{}", clean(&document.content));
        if !document.content.ends_with('\n') {
            println!();
        }
    }
    println!("===== FIN DE LA PROPUESTA =====\n");
    io::stdout().flush().ok();
}

fn show_result(view: &ApprovalView) {
    let run = &view.run;
    println!("\n===== RESULTADO PARA APROBAR =====");
    if let Some(result) = &run.result {
        println!("Archivos cambiados:");
        if result.files.is_empty() {
            println!("  (ninguno)");
        }
        for file in &result.files {
            print_changed_file("  - ", file);
        }

        if result.modified_tests.is_empty() {
            println!("TESTS EXISTENTES MODIFICADOS: ninguno");
        } else {
            println!();
            println!("!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!");
            println!("!!! TESTS EXISTENTES MODIFICADOS: revisa estos cambios antes de aprobar !!!");
            for path in &result.modified_tests {
                println!("!!!   - {}", clean(path));
            }
            println!("!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!");
            println!();
        }

        if result.extended_tests.is_empty() {
            println!("Tests existentes ampliados con líneas añadidas: ninguno");
        } else {
            println!("Tests existentes ampliados con líneas añadidas (no son modificaciones):");
            for path in &result.extended_tests {
                println!("  - {}", clean(path));
            }
        }

        println!("Comprobaciones:");
        if result.checks.is_empty() {
            println!("  (ninguna)");
        }
        for check in &result.checks {
            let state = if check.passed { "correcta" } else { "FALLIDA" };
            let before = if check.failed_before {
                " (ya fallaba antes de la ejecución)"
            } else {
                ""
            };
            println!(
                "  - {}: {} ({} ms){}",
                clean(&check.name),
                state,
                check.duration_ms,
                before
            );
            if !check.passed && !check.output_tail.trim().is_empty() {
                println!("    Salida:\n{}", clean(&check.output_tail));
            }
        }
    } else {
        println!("La ejecución no tiene resumen de resultado.");
    }

    show_reviews("Revisión del diff", &run.diff_reviews);

    match &view.patch {
        Some(patch) => {
            let base = run.base_commit.as_deref().unwrap_or("la rama de partida");
            println!("Diff completo respecto a {}:", clean(base));
            if patch.is_empty() {
                println!("(sin cambios)");
            } else {
                print!("{}", clean(patch));
                if !patch.ends_with('\n') {
                    println!();
                }
            }
        }
        None => println!("Sin diff disponible para este resultado."),
    }
    println!("===== FIN DEL RESULTADO =====\n");
    io::stdout().flush().ok();
}

fn print_changed_file(prefix: &str, file: &ChangedFile) {
    let status = match file.status {
        ChangeStatus::Added => "añadido",
        ChangeStatus::Modified => "modificado",
        ChangeStatus::Deleted => "eliminado",
        ChangeStatus::Renamed => "renombrado",
    };
    println!("{prefix}{} ({status})", clean(&file.path));
}

fn show_reviews(title: &str, reviews: &[Review]) {
    println!("{title}:");
    if reviews.is_empty() {
        println!("  (sin revisiones)");
        return;
    }
    let last_round = reviews.iter().map(|review| review.round).max().unwrap_or(0);
    let latest: Vec<&Review> = reviews
        .iter()
        .filter(|review| review.round == last_round)
        .collect();
    println!("  Última ronda: {last_round}");
    for review in &latest {
        let kind = match review.kind {
            ReviewKind::Comprehension => "comprensión",
            ReviewKind::Design => "diseño",
            ReviewKind::Diff => "diff",
            ReviewKind::Simplicity => "simplicidad",
            ReviewKind::Readiness => "preparación",
            ReviewKind::Custom => "agente",
        };
        println!("  - {kind}: {}", clean(&review.summary));
    }
    let mut findings: Vec<&Finding> = latest
        .iter()
        .flat_map(|review| review.findings.iter())
        .collect();
    findings.sort_by_key(|finding| !finding.blocking);
    if findings.is_empty() {
        println!("  Hallazgos: ninguno");
    } else {
        println!("  Hallazgos (bloqueantes primero):");
        for finding in findings {
            let label = if finding.blocking {
                "BLOQUEANTE"
            } else {
                "menor"
            };
            println!("    [{label}] Cita: {}", clean(&finding.quote));
            println!("      Problema: {}", clean(&finding.problem));
            println!("      Sugerencia: {}", clean(&finding.suggestion));
        }
    }
}

fn show_delivery(run: &Run) {
    let branch = format!("harness/{}", run.id);
    let repo = shell_quote(&run.project.repo.to_string_lossy());
    let base = shell_quote(&run.project.base_branch);
    let branch_quoted = shell_quote(&branch);
    println!("\n===== ENTREGA COMPLETADA =====");
    println!("Rama entregada: {}", clean(&branch));
    println!("La rama activa y los archivos del repositorio no han cambiado.");
    println!("Para verla:");
    println!("  git -C {repo} switch {branch_quoted}");
    println!("Para compararla con la rama base:");
    println!("  git -C {repo} log --oneline {base}..{branch_quoted}");
    println!("  git -C {repo} diff {base}...{branch_quoted}");
    println!("================================\n");
}

fn print_usage(run: &Run) {
    println!("Resumen de uso:");
    if run.calls.is_empty() {
        println!("  (sin llamadas a agentes)");
        return;
    }
    for call in &run.calls {
        let role = match call.role {
            Role::Drafter => "redactor",
            Role::Reviewer => "revisor",
            Role::Implementer => "implementador",
        };
        let tokens = match (call.usage.input_tokens, call.usage.output_tokens) {
            (None, None) => "desconocido".to_owned(),
            (input, output) => format!(
                "entrada {}, salida {}",
                input
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "desconocido".to_owned()),
                output
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "desconocido".to_owned())
            ),
        };
        let cost = match call.usage.cost_usd {
            Some(value) => format!("{value:.4} USD"),
            None => "desconocido".to_owned(),
        };
        let state = if call.ok { "ok" } else { "fallida" };
        let effort = match &call.choice.effort {
            Some(effort) => format!(", esfuerzo {}", clean(effort)),
            None => String::new(),
        };
        println!(
            "  - función: {role} | CLI: {} | modelo: {}{effort} | duración: {} ms | tokens: {tokens} | coste: {cost} | estado: {state}",
            call.choice.cli,
            clean(&call.choice.model),
            call.duration_ms
        );
    }
}
