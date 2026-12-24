use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use harness_runner::{Ending, ProcessSpec};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use crate::text::{decode_bytes, normalize_text};
use crate::{Section, UnreadableReason};

const PDF_SCRIPT: &str = include_str!("pdf.js");
const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_OUTPUT_BYTES: usize = 32 * 1024 * 1024;
const SEARCH_PATH: &str = "/usr/bin:/bin";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinaryKind {
    Pdf,
    Docx,
}

pub(crate) type ExtractOutcome = Result<Vec<Section>, UnreadableReason>;

pub(crate) async fn extract(
    kind: BinaryKind,
    path: &Path,
    proc_dir: Option<&Path>,
    cancel: &CancellationToken,
) -> io::Result<ExtractOutcome> {
    if cancel.is_cancelled() {
        return Err(interrupted());
    }
    let dir = match tempfile::Builder::new()
        .prefix("harness-knowledge-")
        .tempdir()
    {
        Ok(dir) => dir,
        Err(_) => return Ok(Err(UnreadableReason::Damaged)),
    };
    match kind {
        BinaryKind::Pdf => extract_pdf(path, dir.path(), proc_dir, cancel).await,
        BinaryKind::Docx => extract_docx(path, dir.path(), proc_dir, cancel).await,
    }
}

async fn extract_pdf(
    path: &Path,
    temp_dir: &Path,
    proc_dir: Option<&Path>,
    cancel: &CancellationToken,
) -> io::Result<ExtractOutcome> {
    let script = temp_dir.join("pdf.js");
    if fs::write(&script, PDF_SCRIPT).is_err() {
        return Ok(Err(UnreadableReason::Damaged));
    }
    let spec = ProcessSpec {
        program: PathBuf::from("/usr/bin/osascript"),
        args: vec![
            OsString::from("-l"),
            OsString::from("JavaScript"),
            script.into_os_string(),
            path.as_os_str().to_os_string(),
        ],
        cwd: temp_dir.to_path_buf(),
        env: harness_runner::filtered_env(OsStr::new(SEARCH_PATH)),
        stdin: None,
        timeout: TIMEOUT,
        max_output_bytes: MAX_OUTPUT_BYTES,
        proc_dir: proc_dir.map(Path::to_path_buf),
    };
    let output = match harness_runner::run(spec, cancel).await {
        Ok(output) => output,
        Err(_) => return Ok(Err(UnreadableReason::Damaged)),
    };
    if cancel.is_cancelled() {
        return Err(interrupted());
    }
    match output.ending {
        Ending::Cancelled => Err(interrupted()),
        Ending::TimedOut => Ok(Err(UnreadableReason::Timeout)),
        Ending::Exited(Some(0)) => Ok(parse_pdf_output(&output.stdout)),
        Ending::Exited(_) | Ending::Stopped => Ok(Err(UnreadableReason::Damaged)),
    }
}

#[derive(Deserialize)]
struct PdfOutput {
    #[serde(default)]
    pages: Option<Vec<String>>,
    #[serde(default)]
    error: Option<String>,
}

fn parse_pdf_output(stdout: &[u8]) -> ExtractOutcome {
    let parsed: PdfOutput = match serde_json::from_slice(stdout) {
        Ok(parsed) => parsed,
        Err(_) => return Err(UnreadableReason::Damaged),
    };
    if let Some(error) = parsed.error.as_deref() {
        return Err(if error == "locked" {
            UnreadableReason::Locked
        } else {
            UnreadableReason::Damaged
        });
    }
    let Some(pages) = parsed.pages else {
        return Err(UnreadableReason::Damaged);
    };
    let mut sections = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let text = normalize_text(page);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            let page_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            sections.push(Section {
                title: None,
                page: Some(page_number),
                text: trimmed.to_owned(),
            });
        }
    }
    if sections.is_empty() {
        Err(UnreadableReason::Scanned)
    } else {
        Ok(sections)
    }
}

async fn extract_docx(
    path: &Path,
    temp_dir: &Path,
    proc_dir: Option<&Path>,
    cancel: &CancellationToken,
) -> io::Result<ExtractOutcome> {
    let out_path = temp_dir.join("out.txt");
    let spec = ProcessSpec {
        program: PathBuf::from("/usr/bin/textutil"),
        args: vec![
            OsString::from("-format"),
            OsString::from("docx"),
            OsString::from("-convert"),
            OsString::from("txt"),
            OsString::from("-encoding"),
            OsString::from("UTF-8"),
            OsString::from("-output"),
            out_path.as_os_str().to_os_string(),
            path.as_os_str().to_os_string(),
        ],
        cwd: temp_dir.to_path_buf(),
        env: harness_runner::filtered_env(OsStr::new(SEARCH_PATH)),
        stdin: None,
        timeout: TIMEOUT,
        max_output_bytes: MAX_OUTPUT_BYTES,
        proc_dir: proc_dir.map(Path::to_path_buf),
    };
    let output = match harness_runner::run(spec, cancel).await {
        Ok(output) => output,
        Err(_) => return Ok(Err(UnreadableReason::Damaged)),
    };
    if cancel.is_cancelled() {
        return Err(interrupted());
    }
    match output.ending {
        Ending::Cancelled => Err(interrupted()),
        Ending::TimedOut => Ok(Err(UnreadableReason::Timeout)),
        Ending::Exited(_) => {
            let bytes = match fs::read(&out_path) {
                Ok(bytes) => bytes,
                Err(_) => return Ok(Err(UnreadableReason::Damaged)),
            };
            let text = decode_bytes(&bytes);
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Ok(Err(UnreadableReason::Scanned))
            } else {
                Ok(Ok(vec![Section {
                    title: None,
                    page: None,
                    text: trimmed.to_owned(),
                }]))
            }
        }
        Ending::Stopped => Ok(Err(UnreadableReason::Damaged)),
    }
}

fn interrupted() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelado")
}
