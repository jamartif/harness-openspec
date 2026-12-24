use crate::Section;

/// Decodifica bytes UTF-8 sustituyendo los inválidos, quita el BOM y unifica
/// los saltos de línea.
pub(crate) fn decode_bytes(bytes: &[u8]) -> String {
    let lossy = String::from_utf8_lossy(bytes);
    normalize_text(&lossy)
}

pub(crate) fn normalize_text(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if !text.contains('\r') {
        return text.to_owned();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub(crate) fn parse_markdown(text: &str) -> Vec<Section> {
    let mut sections = Vec::new();
    let mut titles: Vec<(usize, String)> = Vec::new();
    let mut current_title: Option<String> = None;
    let mut buffer: Vec<&str> = Vec::new();
    let mut fence: Option<Fence> = None;

    for line in text.split('\n') {
        let fence_candidate = fence_line(line);
        let mut boundary = false;
        if let Some(open) = fence {
            if let Some(candidate) = fence_candidate {
                if candidate.marker == open.marker
                    && candidate.len >= open.len
                    && closing_ok(line, candidate.len)
                {
                    fence = None;
                }
            }
            boundary = true;
        } else if let Some(candidate) = fence_candidate {
            fence = Some(candidate);
            boundary = true;
        }

        let heading = if boundary || fence.is_some() {
            None
        } else {
            parse_heading(line)
        };

        if let Some((level, title)) = heading {
            flush_section(&mut sections, &current_title, &buffer);
            buffer.clear();
            titles.retain(|(existing, _)| *existing < level);
            titles.push((level, title));
            current_title = Some(
                titles
                    .iter()
                    .map(|(_, part)| part.as_str())
                    .collect::<Vec<_>>()
                    .join(" > "),
            );
        } else {
            buffer.push(line);
        }
    }

    flush_section(&mut sections, &current_title, &buffer);
    sections
}

pub(crate) fn parse_text(text: &str) -> Vec<Section> {
    vec![Section {
        title: None,
        page: None,
        text: text.trim().to_owned(),
    }]
}

fn flush_section(sections: &mut Vec<Section>, title: &Option<String>, buffer: &[&str]) {
    let text = buffer.join("\n");
    let trimmed = text.trim();
    match title {
        None => {
            if !trimmed.is_empty() {
                sections.push(Section {
                    title: None,
                    page: None,
                    text: trimmed.to_owned(),
                });
            }
        }
        Some(title) => sections.push(Section {
            title: Some(title.clone()),
            page: None,
            text: trimmed.to_owned(),
        }),
    }
}

fn parse_heading(line: &str) -> Option<(usize, String)> {
    let level = line.bytes().take_while(|&byte| byte == b'#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = line[level..].strip_prefix(' ')?;
    Some((level, rest.trim().to_owned()))
}

#[derive(Clone, Copy)]
struct Fence {
    marker: u8,
    len: usize,
}

fn fence_line(line: &str) -> Option<Fence> {
    let trimmed = line.trim_start_matches(' ');
    let indent = line.len() - trimmed.len();
    if indent > 3 {
        return None;
    }
    let first = *trimmed.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let len = trimmed.bytes().take_while(|&byte| byte == first).count();
    if len < 3 {
        return None;
    }
    Some(Fence { marker: first, len })
}

fn closing_ok(line: &str, marker_len: usize) -> bool {
    let trimmed = line.trim_start_matches(' ');
    trimmed
        .get(marker_len..)
        .map(|rest| rest.trim().is_empty())
        .unwrap_or(true)
}
