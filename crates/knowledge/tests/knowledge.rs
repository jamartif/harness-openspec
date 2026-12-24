use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;
use std::process::Command;

use harness_knowledge::{fragments, load, search, Corpus, Unreadable, UnreadableReason};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

fn write_text(path: &Path, text: &str) {
    write_file(path, text.as_bytes());
}

async fn load_folder(folder: &Path, exclusions: &[String], cache_dir: &Path) -> Corpus {
    load(
        &[folder.to_path_buf()],
        exclusions,
        cache_dir,
        None,
        &CancellationToken::new(),
    )
    .await
    .unwrap()
}

fn build_pdf(pages: &[&str]) -> Vec<u8> {
    let page_count = pages.len();
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: Vec<String> = (0..page_count)
        .map(|index| format!("{} 0 R", 4 + index * 2))
        .collect();
    objects.push(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {page_count} >>",
            kids.join(" ")
        )
        .into_bytes(),
    );
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());

    for text in pages {
        let page_id = 4 + objects.len() - 3;
        let content_id = page_id + 1;
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
            )
            .into_bytes(),
        );
        let stream = if text.is_empty() {
            String::new()
        } else {
            format!(
                "BT /F1 24 Tf 72 720 Td ({}) Tj ET",
                text.replace('\\', "\\\\")
                    .replace('(', "\\(")
                    .replace(')', "\\)")
            )
        };
        let stream_bytes = stream.as_bytes();
        let mut content = format!("<< /Length {} >>\nstream\n", stream_bytes.len()).into_bytes();
        content.extend_from_slice(stream_bytes);
        content.extend_from_slice(b"\nendstream");
        objects.push(content);
    }

    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![0usize];
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[tokio::test]
async fn recorrido_orden_extensiones_y_enlaces() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    write_text(&docs.join("b.md"), "# B\n\ncontenido b");
    write_text(&docs.join("a.txt"), "contenido a");
    write_text(&docs.join("c.markdown"), "contenido c");
    write_text(&docs.join("d.MD"), "contenido d");
    write_text(&docs.join("a_dir/x.md"), "contenido x");
    write_text(&docs.join("sub/y.txt"), "contenido y");
    write_text(&docs.join("ignorado.rs"), "no");
    write_text(&docs.join("ignorado.json"), "no");
    write_text(&docs.join(".oculto.md"), "no");
    write_text(&docs.join(".git/config.md"), "no");
    write_text(&docs.join("node_modules/n.md"), "no");
    write_text(&docs.join("target/t.md"), "no");
    write_text(&temp.path().join("fuera.md"), "fuera");
    symlink(temp.path().join("fuera.md"), docs.join("enlace.md")).unwrap();
    symlink(
        temp.path().join("fuera.md").parent().unwrap(),
        docs.join("enlace_dir"),
    )
    .unwrap();

    let cache = temp.path().join("cache");
    let corpus = load_folder(&docs, &[], &cache).await;
    let paths: Vec<&str> = corpus.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "docs/a.txt",
            "docs/a_dir/x.md",
            "docs/b.md",
            "docs/c.markdown",
            "docs/d.MD",
            "docs/sub/y.txt",
        ]
    );
    assert!(corpus.unreadable.is_empty());
    assert!(corpus.unmatched_exclusions.is_empty());
}

#[tokio::test]
async fn titulos_bloques_de_codigo_bom_y_utf8_invalido() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    let markdown = r###"Preamble line
# Ajustes
texto
## Remotos
más
```
# no es título
```
### Profundo
x
## Otro
y
~~~
# tampoco
~~~
# Final
z
"###;
    write_text(&docs.join("doc.md"), markdown);
    let mut bom = b"\xEF\xBB\xBFhola\r\nmundo".to_vec();
    write_file(&docs.join("bom.txt"), &bom);
    bom.clear();
    write_file(&docs.join("malo.txt"), b"a\xFFb");

    let cache = temp.path().join("cache");
    let corpus = load_folder(&docs, &[], &cache).await;
    let doc = corpus
        .files
        .iter()
        .find(|file| file.path == "docs/doc.md")
        .unwrap();
    let titles: Vec<Option<&str>> = doc
        .sections
        .iter()
        .map(|section| section.title.as_deref())
        .collect();
    assert_eq!(
        titles,
        vec![
            None,
            Some("Ajustes"),
            Some("Ajustes > Remotos"),
            Some("Ajustes > Remotos > Profundo"),
            Some("Ajustes > Otro"),
            Some("Final"),
        ]
    );
    assert_eq!(doc.sections[0].text, "Preamble line");
    assert!(doc.sections[2].text.contains("# no es título"));
    assert!(doc.sections[4].text.contains("# tampoco"));

    let bom_file = corpus
        .files
        .iter()
        .find(|file| file.path == "docs/bom.txt")
        .unwrap();
    assert_eq!(bom_file.sections[0].text, "hola\nmundo");
    assert!(!bom_file.sections[0].text.contains('\u{feff}'));
    let bad_file = corpus
        .files
        .iter()
        .find(|file| file.path == "docs/malo.txt")
        .unwrap();
    assert_eq!(bad_file.sections[0].text, "a\u{FFFD}b");
}

#[tokio::test]
async fn exclusion_en_carpetas_solapadas() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("root");
    let docs = root.join("docs");
    write_text(&docs.join("visible.md"), "visible");
    write_text(&docs.join("privado/secreto.md"), "secreto");

    let cache = temp.path().join("cache");
    let corpus = load(
        &[root.to_path_buf(), docs.to_path_buf()],
        &["privado".to_owned()],
        &cache,
        None,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(corpus.unreadable.len(), 0);
    assert_eq!(corpus.unmatched_exclusions.len(), 0);
    assert_eq!(corpus.files.len(), 1);
    assert!(corpus.files[0].path.ends_with("/docs/visible.md"));
    assert!(corpus.files[0].sections[0].text.contains("visible"));
}

#[tokio::test]
async fn exclusion_sin_distinguir_mayusculas() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    write_text(&docs.join("Privado/secreto.md"), "secreto");
    write_text(&docs.join("publico.md"), "publico");

    let cache = temp.path().join("cache");
    let corpus = load_folder(&docs, &["privado".to_owned()], &cache).await;
    assert_eq!(corpus.unreadable.len(), 0);
    assert_eq!(corpus.unmatched_exclusions.len(), 0);
    let paths: Vec<&str> = corpus.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, vec!["docs/publico.md"]);
}

#[tokio::test]
async fn exclusion_acentos_compuestos_y_descompuestos() {
    let cache_root = TempDir::new().unwrap();
    for (folder_name, folder, exclusion) in [
        ("nfc", "canci\u{00F3}n", "cancio\u{0301}n"),
        ("nfd", "cancio\u{0301}n", "canci\u{00F3}n"),
    ] {
        let docs = cache_root.path().join(folder_name).join("docs");
        write_text(&docs.join(folder).join("secreto.md"), "secreto");
        write_text(&docs.join("publico.md"), "publico");
        let cache = cache_root.path().join("cache").join(folder_name);
        let corpus = load_folder(&docs, &[exclusion.to_owned()], &cache).await;
        assert_eq!(corpus.unreadable.len(), 0);
        assert_eq!(corpus.unmatched_exclusions.len(), 0);
        let paths: Vec<&str> = corpus.files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, vec!["docs/publico.md"]);
    }
}

#[tokio::test]
async fn carpeta_configurada_dentro_de_lo_excluido() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("root");
    let inner = root.join("privado/inner");
    write_text(&root.join("publico.md"), "publico");
    write_text(&inner.join("doc.md"), "secreto");

    let cache = temp.path().join("cache");
    let corpus = load(
        &[root.clone(), inner],
        &["privado".to_owned()],
        &cache,
        None,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(corpus.unreadable.len(), 0);
    assert_eq!(corpus.unmatched_exclusions.len(), 0);
    assert_eq!(corpus.files.len(), 1);
    assert!(corpus.files[0].path.ends_with("/publico.md"));
    assert!(!corpus.files[0].path.contains("inner"));
}

#[tokio::test]
async fn exclusion_sin_coincidencia_y_carpetas_duplicadas() {
    let temp = TempDir::new().unwrap();
    let docs_a = temp.path().join("a/docs");
    let docs_b = temp.path().join("b/docs");
    write_text(&docs_a.join("x.md"), "x");
    write_text(&docs_b.join("y.md"), "y");
    let cache = temp.path().join("cache");
    let corpus = load(
        &[docs_a, docs_b],
        &["no existe".to_owned()],
        &cache,
        None,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let paths: Vec<&str> = corpus.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, vec!["docs/x.md", "docs (2)/y.md"]);
    assert_eq!(corpus.unmatched_exclusions, vec!["no existe".to_owned()]);
}

#[tokio::test]
async fn archivo_denegado_y_carpeta_inexistente() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    let secret = docs.join("secret.md");
    write_text(&docs.join("ok.md"), "ok");
    write_text(&secret, "secreto");
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
    let missing = temp.path().join("no-existe");
    let cache = temp.path().join("cache");
    let corpus = load(
        &[docs.clone(), missing.clone()],
        &[],
        &cache,
        None,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(corpus.files.len(), 1);
    assert_eq!(corpus.files[0].path, "docs/ok.md");
    assert!(corpus.unreadable.contains(&Unreadable {
        path: "docs/secret.md".to_owned(),
        reason: UnreadableReason::Denied,
    }));
    assert!(corpus.unreadable.contains(&Unreadable {
        path: missing.to_string_lossy().into_owned(),
        reason: UnreadableReason::MissingFolder,
    }));
}

#[tokio::test]
async fn archivo_demasiado_grande() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    fs::create_dir_all(&docs).unwrap();
    let big = docs.join("grande.md");
    let file = fs::File::create(&big).unwrap();
    file.set_len(20 * 1024 * 1024 + 1).unwrap();
    let cache = temp.path().join("cache");
    let corpus = load_folder(&docs, &[], &cache).await;
    assert!(corpus.files.is_empty());
    assert_eq!(
        corpus.unreadable,
        vec![Unreadable {
            path: "docs/grande.md".to_owned(),
            reason: UnreadableReason::TooBig,
        }]
    );
}

#[tokio::test]
async fn pdf_con_texto_escaneado_y_danado() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    let con_texto = build_pdf(&["Hola mundo documento", ""]);
    let escaneado = build_pdf(&["", ""]);
    let danado = b"%PDF-1.4\nesto no es un pdf valido\n".to_vec();
    let con_texto_path = docs.join("con_texto.pdf");
    let escaneado_path = docs.join("escaneado.pdf");
    let danado_path = docs.join("danado.pdf");
    write_file(&con_texto_path, &con_texto);
    write_file(&escaneado_path, &escaneado);
    write_file(&danado_path, &danado);
    fs::set_permissions(&con_texto_path, fs::Permissions::from_mode(0o444)).unwrap();

    let cache = temp.path().join("knowledge");
    let corpus = load_folder(&docs, &[], &cache).await;
    fs::set_permissions(&con_texto_path, fs::Permissions::from_mode(0o644)).unwrap();

    assert_eq!(corpus.files.len(), 1);
    let pdf = &corpus.files[0];
    assert_eq!(pdf.path, "docs/con_texto.pdf");
    assert_eq!(pdf.sections.len(), 1);
    assert_eq!(pdf.sections[0].title, None);
    assert_eq!(pdf.sections[0].page, Some(1));
    assert!(pdf.sections[0].text.contains("Hola mundo documento"));
    assert_eq!(fs::read(&con_texto_path).unwrap(), con_texto);
    assert_eq!(fs::read(&escaneado_path).unwrap(), escaneado);
    assert_eq!(fs::read(&danado_path).unwrap(), danado);
    assert!(corpus.unreadable.contains(&Unreadable {
        path: "docs/escaneado.pdf".to_owned(),
        reason: UnreadableReason::Scanned,
    }));
    assert!(corpus.unreadable.contains(&Unreadable {
        path: "docs/danado.pdf".to_owned(),
        reason: UnreadableReason::Damaged,
    }));
    let entries: Vec<_> = fs::read_dir(&docs)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(entries.len(), 3);

    let cache_dir = cache.clone();
    assert_eq!(
        fs::metadata(&cache_dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(cache_dir.join("cache.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
}

#[tokio::test]
async fn cache_se_usa_por_tamano_fecha_version_y_no_impide_leer() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    let pdf_path = docs.join("doc.pdf");
    write_file(&pdf_path, &build_pdf(&["Texto original"]));
    let cache = temp.path().join("knowledge");
    let corpus = load_folder(&docs, &[], &cache).await;
    assert!(corpus.files[0].sections[0].text.contains("Texto original"));

    let cache_file = cache.join("cache.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&fs::read(&cache_file).unwrap()).unwrap();
    let map = value.as_object_mut().unwrap();
    let entry = map.values_mut().next().unwrap().as_object_mut().unwrap();
    assert!(entry.contains_key("size"));
    assert!(entry.contains_key("modified"));
    assert!(entry.contains_key("version"));
    assert!(entry.contains_key("result"));
    let sections = entry
        .get_mut("result")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .get_mut("sections")
        .unwrap()
        .as_array_mut()
        .unwrap();
    sections[0]
        .as_object_mut()
        .unwrap()
        .insert("text".to_owned(), serde_json::json!("desde cache"));
    fs::write(&cache_file, serde_json::to_vec(&value).unwrap()).unwrap();

    let corpus = load_folder(&docs, &[], &cache).await;
    assert_eq!(corpus.files[0].sections[0].text, "desde cache");

    write_file(&pdf_path, &build_pdf(&["Texto nuevo distinto"]));
    let corpus = load_folder(&docs, &[], &cache).await;
    assert!(corpus.files[0].sections[0]
        .text
        .contains("Texto nuevo distinto"));

    fs::write(&cache_file, b"esto no es json").unwrap();
    let corpus = load_folder(&docs, &[], &cache).await;
    assert!(corpus.files[0].sections[0]
        .text
        .contains("Texto nuevo distinto"));

    let not_a_dir = temp.path().join("cache_es_archivo");
    write_text(&not_a_dir, "archivo");
    let corpus = load_folder(&docs, &[], &not_a_dir).await;
    assert!(corpus.files[0].sections[0]
        .text
        .contains("Texto nuevo distinto"));

    fs::remove_file(&pdf_path).unwrap();
    let corpus = load_folder(&docs, &[], &cache).await;
    assert!(corpus.files.is_empty());
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(cache.join("cache.json")).unwrap()).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 0);
}

#[tokio::test]
async fn cache_no_guarda_denied() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    let pdf_path = docs.join("doc.pdf");
    write_file(&pdf_path, &build_pdf(&["Texto"]));
    fs::set_permissions(&pdf_path, fs::Permissions::from_mode(0o000)).unwrap();
    let cache = temp.path().join("knowledge");
    let corpus = load_folder(&docs, &[], &cache).await;
    fs::set_permissions(&pdf_path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(corpus.unreadable[0].reason, UnreadableReason::Denied);
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(cache.join("cache.json")).unwrap()).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 0);
}

#[tokio::test]
async fn docx_con_texto_y_danado() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    fs::create_dir_all(&docs).unwrap();
    let source = temp.path().join("origen.txt");
    write_text(&source, "Hola DOCX\n\nSegunda línea con acentos: canción\n");
    let docx_path = docs.join("doc.docx");
    let output = Command::new("/usr/bin/textutil")
        .args([
            "-format",
            "txt",
            "-convert",
            "docx",
            "-encoding",
            "UTF-8",
            "-output",
            docx_path.to_str().unwrap(),
            source.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(docx_path.is_file());
    let original = fs::read(&docx_path).unwrap();
    write_file(&docs.join("danado.docx"), b"no es un docx");
    fs::set_permissions(&docx_path, fs::Permissions::from_mode(0o444)).unwrap();

    let cache = temp.path().join("cache");
    let corpus = load_folder(&docs, &[], &cache).await;
    fs::set_permissions(&docx_path, fs::Permissions::from_mode(0o644)).unwrap();

    assert_eq!(corpus.files.len(), 1);
    assert_eq!(corpus.files[0].path, "docs/doc.docx");
    assert_eq!(corpus.files[0].sections.len(), 1);
    assert_eq!(corpus.files[0].sections[0].title, None);
    assert_eq!(corpus.files[0].sections[0].page, None);
    assert!(corpus.files[0].sections[0].text.contains("Hola DOCX"));
    assert!(corpus.files[0].sections[0].text.contains("canción"));
    assert_eq!(fs::read(&docx_path).unwrap(), original);
    assert!(corpus.unreadable.contains(&Unreadable {
        path: "docs/danado.docx".to_owned(),
        reason: UnreadableReason::Damaged,
    }));

    let empty_source = temp.path().join("vacio.txt");
    write_text(&empty_source, "");
    let empty_docx = docs.join("vacio.docx");
    let output = Command::new("/usr/bin/textutil")
        .args([
            "-format",
            "txt",
            "-convert",
            "docx",
            "-encoding",
            "UTF-8",
            "-output",
            empty_docx.to_str().unwrap(),
            empty_source.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let cache = temp.path().join("cache_vacio");
    let corpus = load_folder(&docs, &[], &cache).await;
    assert!(corpus.unreadable.contains(&Unreadable {
        path: "docs/vacio.docx".to_owned(),
        reason: UnreadableReason::Scanned,
    }));
}

#[tokio::test]
async fn limite_de_archivos() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    fs::create_dir_all(&docs).unwrap();
    for index in 0..2001 {
        fs::write(docs.join(format!("f{index:04}.txt")), b"x").unwrap();
    }
    let cache = temp.path().join("cache");
    let corpus = load_folder(&docs, &[], &cache).await;
    assert_eq!(corpus.files.len(), 2000);
    assert_eq!(
        corpus.unreadable,
        vec![Unreadable {
            path: docs.to_string_lossy().into_owned(),
            reason: UnreadableReason::Limit,
        }]
    );
}

#[tokio::test]
async fn cancelacion_devuelve_interrupted() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    write_text(&docs.join("doc.md"), "contenido");
    let cache = temp.path().join("cache");
    let cancel = CancellationToken::new();
    cancel.cancel();
    let error = load(&[docs], &[], &cache, None, &cancel).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Interrupted);
    assert!(!cache.exists());
}

#[tokio::test]
async fn busqueda_fragmentos_y_acentos() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    write_text(
        &docs.join("ramas.md"),
        "# Ramas\n\nUna rama se borra con la tecla. Las ramas no cambian.\n\n## Más\n\nOtro párrafo con camión y niño.",
    );
    let cache = temp.path().join("cache");
    let corpus = load_folder(&docs, &[], &cache).await;
    assert_eq!(fragments(&corpus).len(), 2);
    let results = search(&corpus, &["ramas".to_owned()], 5, 10_000);
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].section.as_deref(), Some("Ramas"));
    let results = search(&corpus, &["camion".to_owned()], 5, 10_000);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].section.as_deref(), Some("Ramas > Más"));
    let results = search(&corpus, &["nino".to_owned()], 5, 10_000);
    assert_eq!(results.len(), 1);
}

#[tokio::test]
async fn serde_camel_case() {
    let reason = serde_json::to_string(&UnreadableReason::TooBig).unwrap();
    assert_eq!(reason, "\"tooBig\"");
    let corpus = Corpus {
        files: Vec::new(),
        unreadable: Vec::new(),
        unmatched_exclusions: vec!["x".to_owned()],
    };
    let value = serde_json::to_value(&corpus).unwrap();
    assert_eq!(value["unmatchedExclusions"], serde_json::json!(["x"]));
    assert_eq!(
        serde_json::to_string(&UnreadableReason::MissingFolder).unwrap(),
        "\"missingFolder\""
    );
}

#[tokio::test]
async fn excluir_un_enlace_excluye_tambien_su_destino() {
    let temp = TempDir::new().unwrap();
    let docs = temp.path().join("docs");
    write_text(&docs.join("visible.md"), "visible");
    write_text(&docs.join("real/secreto.md"), "secreto");
    std::os::unix::fs::symlink("real", docs.join("privado")).unwrap();

    let corpus = load_folder(&docs, &["privado".to_owned()], &temp.path().join("cache")).await;
    let paths: Vec<&str> = corpus.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["docs/visible.md"]);
}
