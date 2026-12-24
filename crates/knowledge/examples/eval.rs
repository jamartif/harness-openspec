use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use harness_knowledge::{fragments, load, search};
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("uso: eval <carpeta> <preguntas.json>");
        process::exit(2);
    }
    let folder = PathBuf::from(&args[0]);
    let questions_path = PathBuf::from(&args[1]);
    let questions: Vec<(String, Vec<String>)> = match fs::read(&questions_path)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
    {
        Some(questions) => questions,
        None => {
            eprintln!("no se han podido leer las preguntas");
            process::exit(1);
        }
    };

    let temp = match tempfile::tempdir() {
        Ok(temp) => temp,
        Err(err) => {
            eprintln!("no se ha podido crear la carpeta temporal: {err}");
            process::exit(1);
        }
    };
    let cache_dir = temp.path().join("knowledge");
    let cancel = CancellationToken::new();
    let corpus = match load(&[folder], &[], &cache_dir, None, &cancel).await {
        Ok(corpus) => corpus,
        Err(err) => {
            eprintln!("no se han podido leer los documentos: {err}");
            process::exit(1);
        }
    };

    let total_fragments = fragments(&corpus).len();
    let mut first = 0usize;
    let mut top_documents = 0usize;
    let mut top_fragments = 0usize;
    let mut failures: Vec<(String, Vec<String>)> = Vec::new();

    for (question, expected) in &questions {
        let results = search(
            &corpus,
            std::slice::from_ref(question),
            usize::MAX,
            usize::MAX,
        );
        if results
            .first()
            .map(|fragment| expected.contains(&relative_path(&fragment.path)))
            .unwrap_or(false)
        {
            first += 1;
        }

        let mut seen: Vec<String> = Vec::new();
        for fragment in &results {
            let path = relative_path(&fragment.path);
            if !seen.contains(&path) {
                seen.push(path);
                if seen.len() >= 5 {
                    break;
                }
            }
        }
        let document_hit = seen.iter().any(|path| expected.contains(path));
        if document_hit {
            top_documents += 1;
        }
        if results
            .iter()
            .take(5)
            .any(|fragment| expected.contains(&relative_path(&fragment.path)))
        {
            top_fragments += 1;
        }
        if !document_hit {
            failures.push((question.clone(), seen.into_iter().take(3).collect()));
        }
    }

    println!("{total_fragments} fragmentos");
    println!(
        "1º: {first} | 5 primeros documentos: {top_documents} | en 5 primeros fragmentos: {top_fragments} de {}",
        questions.len()
    );
    for (question, seen) in failures {
        println!("   falla {question} -> {seen:?}");
    }
}

fn relative_path(path: &str) -> String {
    match Path::new(path).components().next() {
        Some(std::path::Component::Normal(_)) => path
            .split_once('/')
            .map(|(_, rest)| rest.to_owned())
            .unwrap_or_else(|| path.to_owned()),
        _ => path.to_owned(),
    }
}
