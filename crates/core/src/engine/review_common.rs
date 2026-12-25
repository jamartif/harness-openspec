//! Piezas comunes de la revisión de la propuesta y del diff.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use harness_agents::{Access, AgentError, AgentReply, ModelChoice};
use harness_workspace::{ChangeStatus, Workspace};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::findings::{is_env_file, review_schema, ReviewOutput};
use crate::model::{CallRecord, EventKind, Finding, Role};

use super::calls::{agent_help, CallReply};
use super::{ws_help, Engine, PhaseError, PhaseResult};

const MAX_CODE_FILES: usize = 40;
const MAX_CODE_FILE_BYTES: usize = 200 * 1024;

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

pub(super) fn section_paths(section: &str) -> Vec<String> {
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
        } else if let Some(rest) = line.strip_prefix("copy from ") {
            out.push(git_path(rest));
        } else if let Some(rest) = line.strip_prefix("copy to ") {
            out.push(git_path(rest));
        }
    }
    out
}

fn rewrite_change_section(section: &str, prefix: &str) -> String {
    let mut out = String::new();
    let mut in_content = false;
    for line in section.split_inclusive('\n') {
        if in_content {
            out.push_str(line);
            continue;
        }
        if line.starts_with("@@ ") {
            in_content = true;
            out.push_str(line);
            continue;
        }
        let (body, ending) = match line.strip_suffix('\n') {
            Some(body) => (body, "\n"),
            None => (line, ""),
        };
        let rewritten = body
            .replace(&format!("a/{prefix}"), "a/")
            .replace(&format!("b/{prefix}"), "b/")
            .replace(prefix, "");
        out.push_str(&rewritten);
        out.push_str(ending);
    }
    out
}

pub(super) fn filter_change_patch(patch: &str, change_id: &str) -> String {
    let prefix = format!("openspec/changes/{change_id}/");
    let mut out = String::new();
    let mut current = String::new();
    let flush = |section: &mut String, out: &mut String| {
        if section.is_empty() {
            return;
        }
        if section_paths(section)
            .iter()
            .any(|path| path.starts_with(&prefix))
        {
            out.push_str(&rewrite_change_section(section, &prefix));
        }
        section.clear();
    };
    for line in patch.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            flush(&mut current, &mut out);
        }
        current.push_str(line);
    }
    flush(&mut current, &mut out);
    out
}

/// Bytes de las líneas añadidas de un parche, sin contar las cabeceras.
pub(super) fn added_bytes(patch: &str) -> usize {
    let mut in_content = false;
    let mut total = 0;
    for line in patch.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            in_content = false;
        } else if line.starts_with("@@ ") {
            in_content = true;
        } else if in_content && line.starts_with('+') {
            total += line.len() - 1;
        }
    }
    total
}

pub(super) fn previous_findings_markdown(findings: &[Finding]) -> String {
    let mut out = String::from("# Hallazgos de la revisión anterior\n\n");
    if findings.is_empty() {
        out.push_str("La revisión anterior no dejó hallazgos.\n");
        return out;
    }
    for (index, finding) in findings.iter().enumerate() {
        let label = if finding.blocking {
            "Bloqueante"
        } else {
            "No bloqueante"
        };
        out.push_str(&format!("## {}. {label}\n\n", index + 1));
        out.push_str(&format!("Cita: «{}»\n\n", finding.quote));
        out.push_str(&format!("{}\n\n", finding.problem));
        out.push_str(&format!("Sugerencia: {}\n", finding.suggestion));
        if index + 1 < findings.len() {
            out.push('\n');
        }
    }
    out
}

pub(super) fn dismissed_findings_markdown(findings: &[Finding]) -> String {
    let mut out = String::from("# Hallazgos descartados\n");
    for finding in findings {
        out.push_str(&format!("\nCita: «{}»\n\n", finding.quote));
        out.push_str(&format!("{}\n\n", finding.problem));
        out.push_str(&format!("Sugerencia: {}\n", finding.suggestion));
    }
    out
}

pub(super) fn safe_relative(raw: &str) -> Option<PathBuf> {
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn parse_review_reply(reply: &AgentReply) -> Result<ReviewOutput, String> {
    if let Some(value) = &reply.json {
        serde_json::from_value(value.clone())
            .map_err(|err| format!("el JSON no tiene el esquema esperado: {err}"))
    } else {
        let text = reply.text.trim();
        if text.is_empty() {
            return Err("la respuesta no contiene JSON".to_owned());
        }
        serde_json::from_str(text).map_err(|err| format!("la respuesta no es JSON válido: {err}"))
    }
}

pub(super) async fn collect_change_files(
    engine: &Engine,
    run_id: &str,
    ws: &Workspace,
    base: &str,
    change_id: &str,
) -> PhaseResult<Vec<(PathBuf, Vec<u8>)>> {
    let diff = ws
        .diff(base)
        .await
        .map_err(|err| ws_help("No se pudo leer el cambio desde git", err))?;
    let prefix = format!("openspec/changes/{change_id}/");
    let mut entries = Vec::new();
    for file in &diff.files {
        if file.status == ChangeStatus::Deleted {
            continue;
        }
        if is_env_file(&file.path) {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo de entorno excluido de la revisión: {}", file.path),
            )?;
            continue;
        }
        let Some(rel) = file.path.strip_prefix(&prefix) else {
            continue;
        };
        let Some(rel_path) = safe_relative(rel) else {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Ruta no válida excluida de la revisión: {}", file.path),
            )?;
            continue;
        };
        let Some(bytes) = ws
            .read_tracked(&file.path)
            .await
            .map_err(|err| ws_help("No se pudo leer un archivo del cambio desde git", err))?
        else {
            continue;
        };
        entries.push((rel_path, bytes));
    }
    Ok(entries)
}

pub(super) async fn collect_code_files(
    engine: &Engine,
    run_id: &str,
    ws: &Workspace,
    candidates: &[String],
) -> PhaseResult<Vec<(PathBuf, Vec<u8>)>> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut count = 0usize;
    for raw in candidates {
        if !seen.insert(raw.clone()) {
            continue;
        }
        if is_env_file(raw) {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo de entorno excluido de la revisión: {raw}"),
            )?;
            continue;
        }
        let Some(rel_path) = safe_relative(raw) else {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Ruta fuera del repositorio excluida de la revisión: {raw}"),
            )?;
            continue;
        };
        if count >= MAX_CODE_FILES {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo excluido por el límite de {MAX_CODE_FILES}: {raw}"),
            )?;
            continue;
        }
        let Some(bytes) = ws
            .read_tracked(raw)
            .await
            .map_err(|err| ws_help("No se pudo leer un archivo desde git", err))?
        else {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo no encontrado en git; se excluye de la revisión: {raw}"),
            )?;
            continue;
        };
        if bytes.len() > MAX_CODE_FILE_BYTES {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!(
                    "Archivo demasiado grande para la revisión ({} bytes): {raw}",
                    bytes.len()
                ),
            )?;
            continue;
        }
        entries.push((rel_path, bytes));
        count += 1;
    }
    Ok(entries)
}

/// Archivos para el revisor de reproducción: primero los tocados en el índice
/// y después los de la primera tarea del arreglo en `HEAD`.
pub(super) async fn collect_reproduction_code_files(
    engine: &Engine,
    run_id: &str,
    ws: &Workspace,
    staged_candidates: &[String],
    head_candidates: &[String],
) -> PhaseResult<Vec<(PathBuf, Vec<u8>)>> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut count = 0usize;
    let mut items: Vec<(String, bool)> = Vec::new();
    for raw in staged_candidates {
        items.push((raw.clone(), true));
    }
    for raw in head_candidates {
        items.push((raw.clone(), false));
    }
    for (raw, staged) in items {
        if !seen.insert(raw.clone()) {
            continue;
        }
        if is_env_file(&raw) {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo de entorno excluido de la revisión: {raw}"),
            )?;
            continue;
        }
        let Some(rel_path) = safe_relative(&raw) else {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Ruta fuera del repositorio excluida de la revisión: {raw}"),
            )?;
            continue;
        };
        if count >= MAX_CODE_FILES {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo excluido por el límite de {MAX_CODE_FILES}: {raw}"),
            )?;
            continue;
        }
        let read = if staged {
            ws.read_staged(&raw).await
        } else {
            ws.read_tracked(&raw).await
        };
        let Some(bytes) =
            read.map_err(|err| ws_help("No se pudo leer un archivo desde git", err))?
        else {
            let origin = if staged { "el índice" } else { "git" };
            engine.event(
                run_id,
                EventKind::Warning,
                &format!("Archivo no encontrado en {origin}; se excluye de la revisión: {raw}"),
            )?;
            continue;
        };
        if bytes.len() > MAX_CODE_FILE_BYTES {
            engine.event(
                run_id,
                EventKind::Warning,
                &format!(
                    "Archivo demasiado grande para la revisión ({} bytes): {raw}",
                    bytes.len()
                ),
            )?;
            continue;
        }
        entries.push((rel_path, bytes));
        count += 1;
    }
    Ok(entries)
}

pub(super) fn prepare_folder(folder: &Path) -> PhaseResult<()> {
    match fs::remove_dir_all(folder) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(PhaseError::help(
                "No se pudo preparar la carpeta de revisión",
                err.to_string(),
            ));
        }
    }
    fs::create_dir_all(folder)
        .map_err(|err| PhaseError::help("No se pudo crear la carpeta de revisión", err.to_string()))
}

pub(super) fn write_review_file(folder: &Path, rel: &Path, bytes: &[u8]) -> PhaseResult<()> {
    let target = folder.join(rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            PhaseError::help(
                "No se pudo preparar la carpeta de revisión",
                err.to_string(),
            )
        })?;
    }
    fs::write(&target, bytes)
        .map_err(|err| PhaseError::help("No se pudo escribir la revisión", err.to_string()))
}

pub(super) fn validation_files(
    entries: &[(PathBuf, Vec<u8>)],
    prefix: Option<&str>,
) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|(rel, bytes)| {
            let rel_text = rel.to_string_lossy();
            let name = match prefix {
                Some(prefix) => format!("{prefix}/{rel_text}"),
                None => rel_text.into_owned(),
            };
            (name, String::from_utf8_lossy(bytes).into_owned())
        })
        .collect()
}

pub(super) struct ReviewerRun {
    pub records: Vec<CallRecord>,
    pub outcome: PhaseResult<ReviewOutput>,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn run_reviewer(
    engine: &Engine,
    run_id: &str,
    label: &str,
    agent: Option<&str>,
    folder: &Path,
    prompt: &str,
    choice: ModelChoice,
    skill_names: &[String],
    cancel: &CancellationToken,
) -> ReviewerRun {
    run_reviewer_with_schema(
        engine,
        run_id,
        label,
        agent,
        folder,
        prompt,
        review_schema(),
        choice,
        skill_names,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn run_reviewer_with_schema(
    engine: &Engine,
    run_id: &str,
    label: &str,
    agent: Option<&str>,
    folder: &Path,
    prompt: &str,
    schema: Value,
    choice: ModelChoice,
    skill_names: &[String],
    cancel: &CancellationToken,
) -> ReviewerRun {
    let mut records = Vec::new();
    for attempt in 0..=1 {
        let call = match engine
            .call_agent(
                run_id,
                label,
                Role::Reviewer,
                agent,
                choice.clone(),
                Access::ReadOnly,
                folder.to_path_buf(),
                prompt.to_owned(),
                Some(schema.clone()),
                engine.limits.reviewer,
                skill_names,
                cancel,
            )
            .await
        {
            Ok(call) => call,
            Err(err) => {
                return ReviewerRun {
                    records,
                    outcome: Err(PhaseError::Store(err)),
                };
            }
        };
        records.push(call.record);
        let retryable_error = match call.reply {
            CallReply::Cancelled | CallReply::Agent(AgentError::Cancelled) => {
                return ReviewerRun {
                    records,
                    outcome: Err(PhaseError::Cancelled),
                };
            }
            CallReply::Agent(AgentError::InvalidReply(message)) => Some(message),
            CallReply::Agent(err) => {
                return ReviewerRun {
                    records,
                    outcome: Err(agent_help(label, &err)),
                };
            }
            CallReply::Reply(reply) => match parse_review_reply(&reply) {
                Ok(output) => {
                    return ReviewerRun {
                        records,
                        outcome: Ok(output),
                    };
                }
                Err(message) => Some(message),
            },
        };
        if let Some(message) = retryable_error {
            if attempt == 1 {
                return ReviewerRun {
                    records,
                    outcome: Err(PhaseError::help(
                        format!("{label} devolvió una respuesta no válida"),
                        message,
                    )),
                };
            }
        }
    }
    ReviewerRun {
        records,
        outcome: Err(PhaseError::help(
            format!("{label} devolvió una respuesta no válida"),
            "se agotaron los reintentos",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn added_bytes_no_cuenta_cabeceras_contexto_ni_borrados() {
        let patch = concat!(
            "diff --git a/x.md b/x.md\n",
            "--- a/x.md\n",
            "+++ b/x.md\n",
            "@@ -1,3 +1,3 @@\n",
            " igual\n",
            "-viejo y largo\n",
            "+nuevo\n",
            "diff --git a/y.md b/y.md\n",
            "--- /dev/null\n",
            "+++ b/y.md\n",
            "@@ -0,0 +1 @@\n",
            "+++ suma\n",
        );
        assert_eq!(added_bytes(patch), "nuevo\n".len() + "++ suma\n".len());
    }

    #[test]
    fn descartados_van_sin_numero_ni_bloqueo() {
        let findings = vec![
            Finding {
                blocking: true,
                quote: "total negativo".to_owned(),
                problem: "Falla".to_owned(),
                suggestion: "Limita".to_owned(),
                since: Some(1),
                dismissed: true,
            },
            Finding {
                blocking: false,
                quote: "precio raro".to_owned(),
                problem: "Valida".to_owned(),
                suggestion: "Comprueba".to_owned(),
                since: None,
                dismissed: true,
            },
        ];
        assert_eq!(
            dismissed_findings_markdown(&findings),
            concat!(
                "# Hallazgos descartados\n",
                "\nCita: «total negativo»\n\n",
                "Falla\n\n",
                "Sugerencia: Limita\n",
                "\nCita: «precio raro»\n\n",
                "Valida\n\n",
                "Sugerencia: Comprueba\n"
            )
        );
        let text = dismissed_findings_markdown(&findings);
        assert!(!text.contains("Bloqueante"));
        assert!(!text.contains("## 1"));
    }

    #[test]
    fn filter_change_patch_solo_deja_el_cambio_y_rutas_relativas() {
        let inside = concat!(
            "diff --git a/openspec/changes/mejora/proposal.md b/openspec/changes/mejora/proposal.md\n",
            "index 111..222 100644\n",
            "--- a/openspec/changes/mejora/proposal.md\n",
            "+++ b/openspec/changes/mejora/proposal.md\n",
            "@@ -1 +1 @@\n",
            "-Viejo\n",
            "+Nuevo\n",
        );
        let outside = concat!(
            "diff --git a/src/app.js b/src/app.js\n",
            "--- a/src/app.js\n",
            "+++ b/src/app.js\n",
            "@@ -1 +1 @@\n",
            "-uno\n",
            "+dos\n",
        );
        let added = concat!(
            "diff --git a/openspec/changes/mejora/specs/x/spec.md b/openspec/changes/mejora/specs/x/spec.md\n",
            "new file mode 100644\n",
            "--- /dev/null\n",
            "+++ b/openspec/changes/mejora/specs/x/spec.md\n",
            "@@ -0,0 +1 @@\n",
            "+Regla\n",
        );
        let other = concat!(
            "diff --git a/openspec/changes/otra/proposal.md b/openspec/changes/otra/proposal.md\n",
            "--- a/openspec/changes/otra/proposal.md\n",
            "+++ b/openspec/changes/otra/proposal.md\n",
            "@@ -1 +1 @@\n",
            "-Otro\n",
            "+Otro nuevo\n",
        );
        let patch = format!("{outside}{inside}{added}{other}");
        assert_eq!(
            filter_change_patch(&patch, "mejora"),
            format!(
                "{}\n{}",
                inside
                    .replace("openspec/changes/mejora/", "")
                    .trim_end_matches('\n'),
                added
                    .replace("openspec/changes/mejora/", "")
                    .trim_end_matches('\n')
            ) + "\n"
        );
    }
}
