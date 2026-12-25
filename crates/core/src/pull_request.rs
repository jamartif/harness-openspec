//! Texto propuesto para el título y la descripción de la pull request.

use crate::model::Run;

/// Propone el título y la descripción en Markdown a partir del cambio aprobado.
pub fn pull_request_text(run: &Run) -> (String, String) {
    let title = run
        .change
        .as_ref()
        .map(|change| change.title.clone())
        .unwrap_or_default();
    let mut sections = Vec::new();

    if let Some(change) = run.change.as_ref() {
        if let Some(overview) = change.overview.as_ref() {
            let why = overview.why.trim();
            if !why.is_empty() {
                sections.push(format!("## Por qué\n\n{why}"));
            }
            let what = overview.what.trim();
            if !what.is_empty() {
                sections.push(format!("## Qué cambia\n\n{what}"));
            }
        }
        if !change.tasks.is_empty() {
            let lines = change
                .tasks
                .iter()
                .map(|task| format!("- {}", one_line(&task.title)))
                .collect::<Vec<_>>()
                .join("\n");
            sections.push(format!("## Tareas\n\n{lines}"));
        }
    }

    if let Some(result) = run.result.as_ref() {
        if !result.checks.is_empty() {
            let lines = result
                .checks
                .iter()
                .map(check_line)
                .collect::<Vec<_>>()
                .join("\n");
            sections.push(format!("## Comprobaciones\n\n{lines}"));
        }
        if !result.modified_tests.is_empty() {
            let lines = result
                .modified_tests
                .iter()
                .map(|path| format!("- {}", one_line(path)))
                .collect::<Vec<_>>()
                .join("\n");
            sections.push(format!(
                "## Para revisar\n\nTests existentes modificados:\n\n{lines}"
            ));
        }
    }

    (title, sections.join("\n\n"))
}

fn check_line(check: &crate::model::CheckResult) -> String {
    let outcome = if check.passed && !check.timed_out {
        "pasa"
    } else if check.failed_before {
        "falla, igual que antes del cambio"
    } else {
        "falla"
    };
    format!("- {}: {outcome}", code_span(&check.name))
}

fn one_line(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for ch in text.trim().chars() {
        if ch == '\r' || ch == '\n' {
            if !result.is_empty() && !result.ends_with(' ') {
                result.push(' ');
            }
        } else {
            result.push(ch);
        }
    }
    result.trim_end().to_owned()
}

fn code_span(text: &str) -> String {
    let content = one_line(text);
    let longest = longest_backtick_run(&content);
    let delimiter = "`".repeat(longest + 1);
    if content.starts_with('`') || content.ends_with('`') {
        if content.is_empty() {
            format!("{delimiter}{delimiter}")
        } else {
            format!("{delimiter} {content} {delimiter}")
        }
    } else {
        format!("{delimiter}{content}{delimiter}")
    }
}

fn longest_backtick_run(text: &str) -> usize {
    let mut longest = 0;
    let mut current = 0;
    for ch in text.chars() {
        if ch == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    longest
}
