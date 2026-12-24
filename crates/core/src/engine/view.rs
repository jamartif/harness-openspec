//! Vista de aprobación: lectura consistente de un commit de la ejecución.

use std::path::{Component, Path};

use harness_workspace::Workspace;

use crate::model::{ApprovalView, CoreError, Document, Phase, Run};
use crate::spec_changes::SpecChange;

use super::Engine;

fn document_rank(path: &str) -> u8 {
    if path == "proposal.md" {
        0
    } else if path.starts_with("specs/") {
        1
    } else if path == "design.md" {
        2
    } else if path == "tasks.md" {
        3
    } else {
        4
    }
}

fn is_safe_relative(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    Path::new(path)
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
}

async fn read_documents(ws: &Workspace, run: &Run, head: &str) -> Result<Vec<Document>, CoreError> {
    let Some(change_id) = run.change.as_ref().map(|change| change.id.as_str()) else {
        return Ok(Vec::new());
    };
    let folder = format!("openspec/changes/{change_id}");
    let prefix = format!("{folder}/");
    let files = ws.list_at(head, &folder).await?;
    let mut paths = Vec::new();
    for file in files {
        let Some(relative) = file.strip_prefix(&prefix) else {
            continue;
        };
        if !is_safe_relative(relative) {
            continue;
        }
        paths.push((relative.to_owned(), file));
    }
    paths.sort_by(|(a, _), (b, _)| {
        document_rank(a)
            .cmp(&document_rank(b))
            .then_with(|| a.cmp(b))
    });

    let mut documents = Vec::with_capacity(paths.len());
    for (relative, full_path) in paths {
        let Some(bytes) = ws.read_at(head, &full_path).await? else {
            continue;
        };
        documents.push(Document {
            path: relative,
            content: String::from_utf8_lossy(&bytes).into_owned(),
        });
    }
    Ok(documents)
}

async fn read_spec_changes(
    ws: &Workspace,
    head: &str,
    documents: &[Document],
) -> Result<Vec<SpecChange>, CoreError> {
    let mut changes = Vec::new();
    for document in documents {
        let Some(rest) = document.path.strip_prefix("specs/") else {
            continue;
        };
        let Some(capability) = rest.strip_suffix("/spec.md") else {
            continue;
        };
        if capability.is_empty() || capability.contains('/') {
            continue;
        }
        let path = format!("openspec/specs/{capability}/spec.md");
        let current = match ws.read_at(head, &path).await? {
            Some(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            None => String::new(),
        };
        changes.extend(crate::spec_changes::spec_changes(
            capability,
            &current,
            &document.content,
        ));
    }
    Ok(changes)
}

impl Engine {
    /// Ofrece todo lo que hay que mostrar en una aprobación, leído del commit
    /// de la ejecución. No toma el bloqueo de la ejecución.
    pub async fn approval_view(&self, id: &str) -> Result<ApprovalView, CoreError> {
        let run = self.store.load(id)?;
        match run.phase {
            Phase::AwaitingSpec | Phase::AwaitingResult => {}
            _ => return Err(CoreError::WrongPhase),
        }

        let expected_head = run.head.clone().ok_or(CoreError::StaleApproval)?;
        let workspace_dir = self.store.workspace_dir(id)?;
        let ws = Workspace::open(workspace_dir);

        if ws.head_commit().await? != expected_head {
            return Err(CoreError::StaleApproval);
        }
        let tree = ws.tree_at(&expected_head).await?;
        let documents = read_documents(&ws, &run, &expected_head).await?;
        let spec_changes = read_spec_changes(&ws, &expected_head, &documents).await?;

        let patch = if run.phase == Phase::AwaitingResult {
            let base = run.base_commit.clone().ok_or_else(|| {
                CoreError::NotFound("falta el commit de partida de la ejecución".to_owned())
            })?;
            let diff = ws.diff(&base).await?;
            if diff.commit != expected_head {
                return Err(CoreError::StaleApproval);
            }
            Some(diff.patch)
        } else {
            None
        };

        let latest = self.store.load(id)?;
        if latest != run || ws.head_commit().await? != expected_head {
            return Err(CoreError::StaleApproval);
        }

        Ok(ApprovalView {
            run,
            tree,
            documents,
            patch,
            spec_changes,
        })
    }
}
