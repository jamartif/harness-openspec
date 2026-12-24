use crate::{Corpus, Fragment};

const MAX_FRAGMENT_CHARS: usize = 1500;

pub fn fragments(corpus: &Corpus) -> Vec<Fragment> {
    let mut out = Vec::new();
    for file in &corpus.files {
        for section in &file.sections {
            for text in split_text(&section.text) {
                out.push(Fragment {
                    path: file.path.clone(),
                    section: section.title.clone(),
                    page: section.page,
                    text,
                });
            }
        }
    }
    out
}

pub(crate) fn split_text(text: &str) -> Vec<String> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }

    let paragraphs = paragraphs(text);
    let mut out = Vec::new();
    let mut current = String::new();

    for paragraph in paragraphs {
        let paragraph_len = paragraph.chars().count();
        if paragraph_len > MAX_FRAGMENT_CHARS {
            if !current.is_empty() {
                push_chunk(&mut out, &current);
                current.clear();
            }
            split_long_paragraph(&paragraph, &mut out);
            continue;
        }
        if !current.is_empty() && current.chars().count() + paragraph_len > MAX_FRAGMENT_CHARS {
            push_chunk(&mut out, &current);
            current.clear();
        }
        current.push_str(&paragraph);
        current.push_str("\n\n");
    }
    if !current.is_empty() {
        push_chunk(&mut out, &current);
    }
    out
}

fn paragraphs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        if line.trim().is_empty() {
            if !current.is_empty() {
                out.push(current.join("\n"));
                current.clear();
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        out.push(current.join("\n"));
    }
    out
}

fn push_chunk(out: &mut Vec<String>, chunk: &str) {
    let trimmed = chunk.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_owned());
    }
}

fn split_long_paragraph(paragraph: &str, out: &mut Vec<String>) {
    let mut line_chunk = String::new();
    let mut line_chunk_len = 0usize;

    for line in paragraph.split('\n') {
        let line_len = line.chars().count();
        if line_len > MAX_FRAGMENT_CHARS {
            if !line_chunk.is_empty() {
                push_chunk(out, &line_chunk);
                line_chunk.clear();
                line_chunk_len = 0;
            }
            split_long_line(line, out);
            continue;
        }
        let needed = if line_chunk_len == 0 {
            line_len
        } else {
            line_chunk_len + 1 + line_len
        };
        if line_chunk_len > 0 && needed > MAX_FRAGMENT_CHARS {
            push_chunk(out, &line_chunk);
            line_chunk.clear();
            line_chunk_len = 0;
        }
        if !line_chunk.is_empty() {
            line_chunk.push('\n');
            line_chunk_len += 1;
        }
        line_chunk.push_str(line);
        line_chunk_len += line_len;
    }
    if !line_chunk.is_empty() {
        push_chunk(out, &line_chunk);
    }
}

fn split_long_line(line: &str, out: &mut Vec<String>) {
    let mut chunk = String::new();
    let mut count = 0usize;
    for ch in line.chars() {
        if count == MAX_FRAGMENT_CHARS {
            push_chunk(out, &chunk);
            chunk.clear();
            count = 0;
        }
        chunk.push(ch);
        count += 1;
    }
    if !chunk.is_empty() {
        push_chunk(out, &chunk);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrupa_parrafos_hasta_el_limite() {
        let a = "a".repeat(749);
        let b = "b".repeat(749);
        let text = format!("{a}\n\n{b}");
        let parts = split_text(&text);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].chars().count(), 1500);

        let c = "c".repeat(750);
        let d = "d".repeat(750);
        let parts = split_text(&format!("{c}\n\n{d}"));
        assert_eq!(parts.len(), 2);
    }

    #[test]
    fn parrafo_largo_por_lineas() {
        let l1 = "x".repeat(800);
        let l2 = "y".repeat(800);
        let parts = split_text(&format!("{l1}\n{l2}"));
        assert_eq!(parts, vec![l1, l2]);
    }

    #[test]
    fn linea_larga_por_caracteres_sin_partir_unicode() {
        let line = "é".repeat(2000);
        let parts = split_text(&line);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].chars().count(), 1500);
        assert_eq!(parts[1].chars().count(), 500);
        assert!(parts.iter().all(|part| part.chars().all(|c| c == 'é')));
    }
}
