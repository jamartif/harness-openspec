//! Fase de revisión del diff implementado.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use futures::future::join_all;
use harness_agents::ModelChoice;
use harness_skills::Snapshot;
use harness_workspace::{ChangeStatus, Workspace};
use tokio_util::sync::CancellationToken;

use crate::findings::{is_env_file, merge_findings, validate_findings};
use crate::model::{
    AgentKind, EventKind, Finding, Phase, Review, ReviewKind, ReviewStage, Role, Run, Task,
};
use crate::prompts::{review as review_prompt, review_agent_diff};

use super::implement::build_result;
use super::review_common::{
    collect_change_files, collect_code_files, prepare_folder, run_reviewer, validation_files,
    write_review_file,
};
use super::skills;
use super::{files_outside_openspec, restore_copy, ws_help, Engine, PhaseError, PhaseResult};

fn unescape_git_path(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(digit @ '0'..='7') => {
                let mut digits = String::new();
                digits.push(digit);
                for _ in 0..2 {
                    if let Some(next) = chars.clone().next() {
                        if ('0'..='7').contains(&next) {
                            chars.next();
                            digits.push(next);
                        } else {
                            break;
                        }
                    }
                }
                if let Ok(byte) = u8::from_str_radix(&digits, 8) {
                    out.push(byte as char);
                } else {
                    out.push_str(&digits);
                }
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

fn git_path(raw: &str) -> String {
    let trimmed = raw.trim_end();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        unescape_git_path(&trimmed[1..trimmed.len() - 1])
    } else {
        trimmed.to_owned()
    }
}

fn split_git_header(rest: &str) -> Option<(&str, &str)> {
    if rest.starts_with('"') {
        let mut escaped = false;
        let mut end = None;
        for (index, ch) in rest.char_indices().skip(1) {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                end = Some(index);
                break;
            }
        }
        let end = end?;
        let first = &rest[..=end];
        let remainder = rest[end + 1..].trim_start();
        if remainder.is_empty() {
            return None;
        }
        let second = if remainder.starts_with('"') {
            let mut escaped = false;
            let mut second_end = None;
            for (index, ch) in remainder.char_indices().skip(1) {
                if escaped {
                    escaped = false;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    second_end = Some(index);
                    break;
                }
            }
            &remainder[..=second_end?]
        } else {
            remainder
        };
        return Some((first, second));
    }
    let index = rest.find(" b/")?;
    Some((&rest[..index], &rest[index + 1..]))
}

fn add_prefixed_path(out: &mut Vec<String>, raw: &str, prefix: &str) {
    let value = git_path(raw);
    if value == "/dev/null" {
        return;
    }
    if let Some(stripped) = value.strip_prefix(prefix) {
        out.push(stripped.to_owned());
    } else {
        out.push(value);
    }
}

fn section_paths(section: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in section.lines() {
        let line = line.trim_end_matches('\r');
        // Desde aquí es contenido: una línea borrada «-- x» parecería una cabecera.
        if line.starts_with("@@ ") {
            break;
        }
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some((first, second)) = split_git_header(rest) {
                add_prefixed_path(&mut out, first, "a/");
                let value = git_path(second);
                if let Some(stripped) = value.strip_prefix("b/") {
                    out.push(stripped.to_owned());
                } else if value != "/dev/null" {
                    out.push(value);
                }
            }
        } else if let Some(rest) = line.strip_prefix("--- ") {
            add_prefixed_path(&mut out, rest, "a/");
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            let value = git_path(rest);
            if value != "/dev/null" {
                if let Some(stripped) = value.strip_prefix("b/") {
                    out.push(stripped.to_owned());
                } else {
                    out.push(value);
                }
            }
        } else if let Some(rest) = line.strip_prefix("rename from ") {
            out.push(git_path(rest));
        } else if let Some(rest) = line.strip_prefix("rename to ") {
            out.push(git_path(rest));
        }
    }
    out
}

pub(super) fn strip_env_sections(patch: &str) -> String {
    let mut kept = String::new();
    let mut current = String::new();
    let flush = |section: &mut String, kept: &mut String| {
        if section.is_empty() {
            return;
        }
        let env = section_paths(section).iter().any(|path| is_env_file(path));
        if !env {
            kept.push_str(section);
        }
        section.clear();
    };
    for line in patch.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            flush(&mut current, &mut kept);
        }
        current.push_str(line);
    }
    flush(&mut current, &mut kept);
    kept
}

fn correction_instructions(blockers: &[Finding]) -> String {
    let mut text = String::new();
    for finding in blockers {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&format!(
            "Cita: «{}»\nProblema: {}\nSugerencia: {}",
            finding.quote, finding.problem, finding.suggestion
        ));
    }
    text
}

struct DiffJob {
    label: String,
    agent_id: Option<String>,
    agent_name: Option<String>,
    folder: PathBuf,
    prompt: String,
    choice: ModelChoice,
    skill_names: Vec<String>,
}

pub(super) async fn reviewing_diff(
    engine: &Engine,
    run: &mut Run,
    cancel: &CancellationToken,
    _procs: &Path,
    snapshots: &BTreeMap<String, Snapshot>,
) -> PhaseResult<()> {
    let Some(head) = run.head.clone() else {
        return Err(PhaseError::help(
            "Falta el commit de la implementación",
            "la ejecución no tiene head guardado",
        ));
    };
    let Some(base) = run.base_commit.clone() else {
        return Err(PhaseError::help(
            "Falta el commit de partida",
            "la ejecución no tiene base_commit guardado",
        ));
    };
    let Some(change_id) = run.change.as_ref().map(|change| change.id.clone()) else {
        return Err(PhaseError::help(
            "Falta el cambio redactado",
            "la ejecución no tiene propuesta que revisar",
        ));
    };

    let workspace_dir = engine
        .store
        .workspace_dir(&run.id)
        .map_err(PhaseError::Store)?;
    let ws = Workspace::open(workspace_dir);
    restore_copy(engine, &run.id, &ws, &head).await?;

    let round = run
        .diff_reviews
        .iter()
        .map(|review| review.round)
        .max()
        .unwrap_or(0)
        .saturating_add(1);

    let change_entries = collect_change_files(engine, &run.id, &ws, &base, &change_id).await?;
    let diff = ws
        .diff(&base)
        .await
        .map_err(|err| ws_help("No se pudo leer el cambio desde git", err))?;
    let candidates: Vec<String> = diff
        .files
        .iter()
        .filter(|file| file.status != ChangeStatus::Deleted && !is_env_file(&file.path))
        .map(|file| file.path.clone())
        .collect();
    let code_entries = collect_code_files(engine, &run.id, &ws, &candidates).await?;
    let patch = strip_env_sections(&diff.patch);
    let reproduction_patch = match &run.reproduction {
        Some(reproduction) => {
            let reproduction_diff = ws
                .commit_diff(&reproduction.commit)
                .await
                .map_err(|err| ws_help("No se pudo leer el commit de la reproducción", err))?;
            Some(strip_env_sections(&reproduction_diff.patch))
        }
        None => None,
    };

    let reviews_root = engine
        .store
        .reviews_dir(&run.id)
        .map_err(PhaseError::Store)?;
    let write_folder = |folder: &Path| -> PhaseResult<()> {
        prepare_folder(folder)?;
        for (rel, bytes) in &change_entries {
            write_review_file(folder, rel, bytes)?;
        }
        for (rel, bytes) in &code_entries {
            write_review_file(folder, &Path::new("codigo").join(rel), bytes)?;
        }
        write_review_file(folder, Path::new("cambios.diff"), patch.as_bytes())?;
        if let Some(reproduction_patch) = &reproduction_patch {
            write_review_file(
                folder,
                Path::new("reproduccion.diff"),
                reproduction_patch.as_bytes(),
            )?;
        }
        Ok(())
    };

    let mut validation = validation_files(&change_entries, None);
    validation.push(("cambios.diff".to_owned(), patch.clone()));
    if let Some(reproduction_patch) = &reproduction_patch {
        validation.push(("reproduccion.diff".to_owned(), reproduction_patch.clone()));
    }
    validation.extend(validation_files(&code_entries, Some("codigo")));

    let prompt = review_prompt(ReviewKind::Diff).map_err(|err| {
        PhaseError::help("No se pudo preparar el prompt del revisor", err.to_string())
    })?;
    let (prompt, skill_names) = {
        let selected = skills::for_role(run, snapshots, Role::Reviewer)?;
        (
            skills::apply(prompt, &selected)?,
            skills::event_names(&selected),
        )
    };
    let folder = reviews_root.join(format!("{round}-diff"));
    write_folder(&folder)?;
    let mut jobs = vec![DiffJob {
        label: "Revisor de diff".to_owned(),
        agent_id: None,
        agent_name: None,
        folder,
        prompt,
        choice: run.models.reviewer.clone(),
        skill_names,
    }];
    for (index, agent) in run
        .agents
        .iter()
        .filter(|agent| {
            agent.kind == AgentKind::Reviewer && agent.stages.contains(&ReviewStage::Diff)
        })
        .enumerate()
    {
        let base = review_agent_diff().map_err(|err| {
            PhaseError::help("No se pudo preparar el prompt del revisor", err.to_string())
        })?;
        let (prompt, skill_names) = skills::apply_agent(base, run, snapshots, agent)?;
        let folder = reviews_root.join(format!("{round}-diff-agente-{}", index + 1));
        write_folder(&folder)?;
        let choice = agent
            .choice
            .clone()
            .unwrap_or_else(|| run.models.reviewer.clone());
        jobs.push(DiffJob {
            label: format!("Agente «{}»", agent.name),
            agent_id: Some(agent.id.clone()),
            agent_name: Some(agent.name.clone()),
            folder,
            prompt,
            choice,
            skill_names,
        });
    }

    let runs = join_all(jobs.iter().map(|job| {
        run_reviewer(
            engine,
            &run.id,
            &job.label,
            job.agent_name.as_deref(),
            &job.folder,
            &job.prompt,
            job.choice.clone(),
            &job.skill_names,
            cancel,
        )
    }))
    .await;

    let mut store_error = None;
    let mut cancelled = false;
    let mut help_error: Option<PhaseError> = None;
    let mut reviews = Vec::with_capacity(jobs.len());
    for (job, finished) in jobs.iter().zip(runs) {
        // Se guardan antes las llamadas de todos para que cuenten sus tokens.
        run.calls.extend(finished.records);
        match finished.outcome {
            Ok(output) => {
                let findings = validate_findings(&output, &validation);
                reviews.push(Review {
                    kind: if job.agent_id.is_some() {
                        ReviewKind::Custom
                    } else {
                        ReviewKind::Diff
                    },
                    agent: job.agent_id.clone(),
                    round,
                    summary: output.summary,
                    findings,
                });
            }
            Err(PhaseError::Cancelled) => cancelled = true,
            Err(PhaseError::Store(err)) => {
                if store_error.is_none() {
                    store_error = Some(err);
                }
            }
            Err(err) => {
                if help_error.is_none() {
                    help_error = Some(err);
                }
            }
        }
    }
    if let Some(err) = store_error {
        return Err(PhaseError::Store(err));
    }
    if cancelled {
        return Err(PhaseError::Cancelled);
    }
    if let Some(err) = help_error {
        return Err(err);
    }

    let keys: Vec<String> = reviews
        .iter()
        .map(|review| {
            format!(
                "{:?}:{}",
                review.kind,
                review.agent.as_deref().unwrap_or("")
            )
        })
        .collect();
    let blockers: Vec<Finding> = merge_findings(
        keys.iter()
            .map(String::as_str)
            .zip(reviews.iter().map(|review| review.findings.as_slice())),
    )
    .into_iter()
    .filter(|finding| finding.blocking)
    .collect();
    let blocking = !blockers.is_empty();
    run.diff_reviews.extend(reviews);

    if blocking && !run.diff_fixed {
        let files = files_outside_openspec(&diff.files);
        let Some(change) = run.change.as_mut() else {
            return Err(PhaseError::help(
                "Falta el cambio redactado",
                "la ejecución no tiene cambio que corregir",
            ));
        };
        let index = change.tasks.len();
        change.tasks.push(Task {
            title: "Corregir la revisión".to_owned(),
            instructions: correction_instructions(&blockers),
            files,
            agent: None,
            commit: None,
            last_failure: None,
            reproduces: Vec::new(),
            may_edit_reproduction: false,
        });
        run.diff_fixed = true;
        run.phase = Phase::Implementing {
            task: index,
            attempt: 1,
        };
        engine.event(
            &run.id,
            EventKind::Info,
            "La revisión del diff tiene bloqueantes; se añade una tarea de corrección",
        )?;
    } else {
        let checks = run
            .result
            .as_ref()
            .map(|result| result.checks.clone())
            .unwrap_or_default();
        let Some(head) = run.head.clone() else {
            return Err(PhaseError::help(
                "Falta el commit de la implementación",
                "la ejecución no tiene head guardado",
            ));
        };
        let reproduction = run.reproduction.clone();
        run.result = Some(build_result(&ws, &base, &head, checks, reproduction.as_ref()).await?);
        run.phase = Phase::AwaitingResult;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::strip_env_sections;

    #[test]
    fn quita_solo_las_secciones_de_archivos_env() {
        let sql = "diff --git a/a.sql b/a.sql\n--- a/a.sql\n+++ b/a.sql\n@@ -1 +1 @@\n--- .env\n+++ .env\n";
        let env = "diff --git a/x/.env.local b/x/.env.local\nnew file mode 100644\n--- /dev/null\n+++ b/x/.env.local\n@@ -0,0 +1 @@\n+CLAVE=1\n";
        let empty = "diff --git a/.env b/.env\nnew file mode 100644\n";
        let accent =
            "diff --git \"a/\\303\\261/.env\" \"b/\\303\\261/.env\"\n@@ -1 +1 @@\n+CLAVE=2\n";
        let unquoted =
            "diff --git a/ñ/.env b/ñ/.env\n--- a/ñ/.env\n+++ b/ñ/.env\n@@ -1 +1 @@\n+CLAVE=3\n";
        let quoted = "diff --git \"a/raro \\\"x\\\"/.env\" \"b/raro \\\"x\\\"/.env\"\n--- \"a/raro \\\"x\\\"/.env\"\t\n+++ \"b/raro \\\"x\\\"/.env\"\t\n@@ -1 +1 @@\n+CLAVE=4\n";
        let patch = format!("{env}{sql}{empty}{accent}{unquoted}{quoted}");
        assert_eq!(strip_env_sections(&patch), sql);
    }
}
