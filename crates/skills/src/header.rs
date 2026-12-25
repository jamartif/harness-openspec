//! Lector tolerante de la cabecera de un `SKILL.md`.

#[derive(Debug, Default)]
pub(crate) struct Header {
    pub name: Option<String>,
    pub description: Option<String>,
    pub tools: bool,
}

enum Block {
    Literal,
    Folded,
}

/// Separa la cabecera del cuerpo. Una cabecera sin cerrar no es cabecera.
pub(crate) fn split(text: &str) -> Option<(&str, &str)> {
    let first_end = text.find('\n')?;
    if text[..first_end].trim_end() != "---" {
        return None;
    }
    let start = first_end + 1;
    let mut offset = start;
    loop {
        let (line, next) = match text[offset..].find('\n') {
            Some(end) => (&text[offset..offset + end], Some(offset + end + 1)),
            None => (&text[offset..], None),
        };
        if line.trim_end() == "---" {
            let body = next.map(|start| &text[start..]).unwrap_or("");
            return Some((&text[start..offset], body));
        }
        offset = next?;
    }
}

pub(crate) fn parse(text: &str) -> Header {
    let mut header = Header::default();
    let lines: Vec<&str> = text.split('\n').collect();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        index += 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        let Some(colon) = line.find(':') else {
            continue;
        };
        let key = line[..colon].trim().to_owned();
        if key.is_empty() {
            continue;
        }
        let raw = line[colon + 1..].trim();
        let value = if let Some(block) = block_kind(raw) {
            let mut block_lines = Vec::new();
            let mut base_indent: Option<usize> = None;
            while index < lines.len() {
                let next = lines[index];
                if next.trim().is_empty() {
                    block_lines.push(String::new());
                    index += 1;
                    continue;
                }
                if !next.starts_with(' ') && !next.starts_with('\t') {
                    break;
                }
                // Solo espacios y tabuladores: se corta por bytes y ocupan uno.
                let indent = next.len() - next.trim_start_matches([' ', '\t']).len();
                base_indent = Some(base_indent.map_or(indent, |current| current.min(indent)));
                block_lines.push(next.to_owned());
                index += 1;
            }
            while block_lines.last().is_some_and(String::is_empty) {
                block_lines.pop();
            }
            let indent = base_indent.unwrap_or(0);
            render_block(&block_lines, indent, block)
        } else {
            let mut value = raw.to_owned();
            let mut continuation = Vec::new();
            while index < lines.len() {
                let next = lines[index];
                if next.trim().is_empty() {
                    let followed_by_indent = lines
                        .get(index + 1)
                        .is_some_and(|line| line.starts_with(' ') || line.starts_with('\t'));
                    if !followed_by_indent {
                        break;
                    }
                    continuation.push(String::new());
                    index += 1;
                    continue;
                }
                if next.starts_with(' ') || next.starts_with('\t') {
                    continuation.push(next.trim().to_owned());
                    index += 1;
                } else {
                    break;
                }
            }
            if !continuation.is_empty() {
                for part in continuation {
                    if part.is_empty() {
                        value.push('\n');
                    } else if !value.is_empty() && !value.ends_with('\n') {
                        value.push(' ');
                        value.push_str(&part);
                    } else {
                        value.push_str(&part);
                    }
                }
            }
            parse_scalar(&value)
        };
        if key.eq_ignore_ascii_case("name") {
            header.name = Some(value);
        } else if key.eq_ignore_ascii_case("description") {
            header.description = Some(value);
        } else if matches!(
            key.to_ascii_lowercase().as_str(),
            "allowed-tools" | "tools" | "mcp"
        ) {
            header.tools = true;
        }
    }
    header
}

fn block_kind(raw: &str) -> Option<Block> {
    let mut chars = raw.chars();
    let first = chars.next()?;
    if first != '|' && first != '>' {
        return None;
    }
    if !chars.all(|ch| ch.is_ascii_digit() || ch == '+' || ch == '-') {
        return None;
    }
    Some(if first == '|' {
        Block::Literal
    } else {
        Block::Folded
    })
}

fn render_block(lines: &[String], indent: usize, kind: Block) -> String {
    let stripped: Vec<&str> = lines
        .iter()
        .map(|line| {
            if line.len() <= indent {
                ""
            } else {
                &line[indent..]
            }
        })
        .collect();
    match kind {
        Block::Literal => stripped.join("\n"),
        Block::Folded => {
            let mut out = String::new();
            let mut previous_blank = true;
            for line in stripped {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    out.push('\n');
                    previous_blank = true;
                    continue;
                }
                if !previous_blank {
                    out.push(' ');
                }
                out.push_str(trimmed);
                previous_blank = false;
            }
            out
        }
    }
}

fn parse_scalar(raw: &str) -> String {
    let text = raw.trim();
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        let inner = &text[1..text.len() - 1];
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        }
        return out;
    }
    if text.len() >= 2 && text.starts_with('\'') && text.ends_with('\'') {
        return text[1..text.len() - 1].replace("''", "'");
    }
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cabecera_con_comillas_bloques_y_continuacion() {
        let text = "---\nname: \"Mi skill\"\ndescription: >\n  Una guía\n  útil\nallowed-tools:\n  - bash\n---\nHazlo.\n";
        let Some((raw, body)) = split(text) else {
            panic!("no se encontró cabecera");
        };
        assert_eq!(body.trim(), "Hazlo.");
        let header = parse(raw);
        assert_eq!(header.name.as_deref(), Some("Mi skill"));
        assert_eq!(header.description.as_deref(), Some("Una guía útil"));
        assert!(header.tools);

        let literal = parse("description: |\n  Línea uno\n  Línea dos\n");
        assert_eq!(literal.description.as_deref(), Some("Línea uno\nLínea dos"));

        let continued = parse("name: Mi\n  skill\n");
        assert_eq!(continued.name.as_deref(), Some("Mi skill"));

        assert_eq!(
            parse("name: 'Mi ''skill'''\n").name.as_deref(),
            Some("Mi 'skill'")
        );
    }

    #[test]
    fn cabecera_sin_cerrar_no_es_cabecera() {
        assert!(split("---\nname: X\nHazlo.\n").is_none());
        assert!(split("Hazlo.\n").is_none());
    }

    #[test]
    fn sangria_con_espacio_duro_no_corta_un_caracter() {
        let header = parse("description: |\n  uno\n \u{a0}dos\n");
        assert_eq!(header.description.as_deref(), Some(" uno\n\u{a0}dos"));
    }
}
