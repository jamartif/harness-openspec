//! Conversión de HTML de Azure DevOps a texto legible.

/// Convierte el HTML de una tarea o bug en texto plano legible.
pub fn html_to_text(input: &str) -> String {
    if input.trim().is_empty() {
        return String::new();
    }

    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let without_scripts = strip_element(&normalized, "script");
    let cleaned = strip_element(&without_scripts, "style");

    let mut output = String::new();
    let mut anchors: Vec<(usize, String)> = Vec::new();
    let mut codes: Vec<usize> = Vec::new();
    // Listas abiertas: `Some(n)` es el último número de una lista ordenada.
    let mut lists: Vec<Option<usize>> = Vec::new();
    let mut position = 0usize;
    let bytes = cleaned.as_bytes();

    while position < bytes.len() {
        let Some(relative) = cleaned[position..].find('<') else {
            push_text(&mut output, &cleaned[position..]);
            break;
        };
        let tag_start = position + relative;
        if tag_start > position {
            push_text(&mut output, &cleaned[position..tag_start]);
        }
        match parse_tag(&cleaned, tag_start) {
            Some(tag) => {
                apply_tag(&tag, &mut output, &mut anchors, &mut codes, &mut lists);
                position = tag.end;
            }
            None => {
                output.push('<');
                position = tag_start + 1;
            }
        }
    }

    let mut lines = Vec::new();
    for line in output.split('\n') {
        lines.push(line.trim_end().to_owned());
    }
    let joined = lines.join("\n");

    let mut collapsed = String::with_capacity(joined.len());
    let mut newline_run = 0usize;
    for character in joined.chars() {
        if character == '\n' {
            newline_run += 1;
            if newline_run <= 2 {
                collapsed.push('\n');
            }
        } else {
            newline_run = 0;
            collapsed.push(character);
        }
    }
    collapsed.trim().to_owned()
}

struct Tag {
    raw: String,
    name: String,
    closing: bool,
    self_closing: bool,
    end: usize,
}

fn parse_tag(input: &str, start: usize) -> Option<Tag> {
    let bytes = input.as_bytes();
    if bytes.get(start) != Some(&b'<') {
        return None;
    }
    let rest = &input[start + 1..];
    if rest.starts_with("!--") {
        let end = rest.find("-->").map(|index| start + 1 + index + 3)?;
        return Some(Tag {
            raw: rest[..end - start - 1].to_owned(),
            name: String::new(),
            closing: false,
            self_closing: false,
            end,
        });
    }
    if rest.starts_with('!') || rest.starts_with('?') {
        let end = input[start..].find('>').map(|index| start + index + 1)?;
        return Some(Tag {
            raw: input[start + 1..end - 1].to_owned(),
            name: String::new(),
            closing: false,
            self_closing: false,
            end,
        });
    }

    let first = rest.as_bytes().first().copied()?;
    let mut cursor = start + 1;
    let closing = first == b'/';
    if closing {
        cursor += 1;
    }
    let name_start = cursor;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b':' {
            cursor += 1;
        } else {
            break;
        }
    }
    if cursor == name_start {
        return None;
    }
    let name = input[name_start..cursor].to_ascii_lowercase();
    if !name.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }

    let mut quote: Option<u8> = None;
    let mut end = None;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        match quote {
            Some(active) => {
                if byte == active {
                    quote = None;
                }
            }
            None => {
                if byte == b'"' || byte == b'\'' {
                    quote = Some(byte);
                } else if byte == b'>' {
                    end = Some(cursor + 1);
                    break;
                }
            }
        }
        cursor += 1;
    }
    let end = end?;
    let raw = input[start + 1..end - 1].to_owned();
    let self_closing = raw.trim_end().ends_with('/');
    Some(Tag {
        raw,
        name,
        closing,
        self_closing,
        end,
    })
}

fn apply_tag(
    tag: &Tag,
    output: &mut String,
    anchors: &mut Vec<(usize, String)>,
    codes: &mut Vec<usize>,
    lists: &mut Vec<Option<usize>>,
) {
    if tag.name.is_empty() {
        return;
    }
    if tag.closing {
        match tag.name.as_str() {
            "a" => {
                if let Some((start, href)) = anchors.pop() {
                    finish_anchor(output, start, &href);
                }
            }
            "code" => {
                if let Some(start) = codes.pop() {
                    finish_code(output, start);
                }
            }
            "ol" | "ul" => {
                lists.pop();
            }
            "li" => output.push('\n'),
            "p" | "div" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "pre" => {
                output.push('\n')
            }
            _ => {}
        }
        return;
    }

    if tag.self_closing {
        match tag.name.as_str() {
            "br" => output.push('\n'),
            "li" => push_list_item(output, lists),
            _ => {}
        }
        return;
    }

    match tag.name.as_str() {
        "br" => output.push('\n'),
        "li" => push_list_item(output, lists),
        "ol" => lists.push(Some(0)),
        "ul" => lists.push(None),
        "a" => {
            let href = extract_attribute(&tag.raw, "href")
                .map(|value| decode_entities(value.trim()))
                .unwrap_or_default();
            anchors.push((output.len(), href));
        }
        "code" => codes.push(output.len()),
        _ => {}
    }
}

fn finish_anchor(output: &mut String, start: usize, href: &str) {
    let lower = href.to_ascii_lowercase();
    let is_http = lower.starts_with("http://") || lower.starts_with("https://");
    if !is_http || href.is_empty() {
        return;
    }
    let segment = output[start..].trim_end();
    let link_text = segment.trim();
    if link_text.is_empty() {
        output.truncate(start);
        output.push_str(href);
        return;
    }
    if link_text == href {
        return;
    }
    let new_len = start + segment.len();
    output.truncate(new_len);
    output.push_str(" (");
    output.push_str(href);
    output.push(')');
}

fn finish_code(output: &mut String, start: usize) {
    let segment = &output[start..];
    if segment.is_empty() || segment.contains('\n') {
        return;
    }
    output.insert(start, '`');
    output.push('`');
}

fn extract_attribute(raw: &str, attribute: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut index = 0usize;
    // Saltar el nombre de la etiqueta.
    while index < bytes.len()
        && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'-' || bytes[index] == b':')
    {
        index += 1;
    }
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'>'
            && bytes[index] != b'/'
        {
            index += 1;
        }
        let name = &raw[name_start..index];
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let mut value = String::new();
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value = raw[value_start..index].to_owned();
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && bytes[index] != b'>'
                {
                    index += 1;
                }
                value = raw[value_start..index].to_owned();
            }
        }
        if name.eq_ignore_ascii_case(attribute) {
            return Some(value);
        }
        if name.is_empty() && value.is_empty() {
            index += 1;
        }
    }
    None
}

fn push_list_item(output: &mut String, lists: &mut [Option<usize>]) {
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    match lists.last_mut() {
        Some(Some(number)) => {
            *number += 1;
            output.push_str(&format!("{number}. "));
        }
        _ => output.push_str("- "),
    }
}

fn push_text(output: &mut String, text: &str) {
    if text.is_empty() {
        return;
    }
    output.push_str(&decode_entities(text));
}

fn decode_entities(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'&' {
            let start = index;
            index += 1;
            while index < bytes.len() && bytes[index] != b'&' {
                index += 1;
            }
            output.push_str(&input[start..index]);
            continue;
        }
        let Some(semicolon_rel) = input[index + 1..].find(';') else {
            output.push('&');
            index += 1;
            continue;
        };
        let semicolon = index + 1 + semicolon_rel;
        if semicolon - index > 12 {
            output.push('&');
            index += 1;
            continue;
        }
        let entity = &input[index + 1..semicolon];
        if let Some(decoded) = decode_entity(entity) {
            output.push(decoded);
            index = semicolon + 1;
        } else {
            output.push('&');
            index += 1;
        }
    }
    output
}

fn decode_entity(entity: &str) -> Option<char> {
    if let Some(number) = entity.strip_prefix('#') {
        if let Some(hex) = number
            .strip_prefix('x')
            .or_else(|| number.strip_prefix('X'))
        {
            let value = u32::from_str_radix(hex, 16).ok()?;
            return char::from_u32(value).filter(|character| *character != '\0');
        }
        let value = number.parse::<u32>().ok()?;
        return char::from_u32(value).filter(|character| *character != '\0');
    }
    // Las que deja el texto en español pegado desde otras herramientas.
    let named = match entity {
        "aacute" => 'á',
        "eacute" => 'é',
        "iacute" => 'í',
        "oacute" => 'ó',
        "uacute" => 'ú',
        "uuml" => 'ü',
        "ntilde" => 'ñ',
        "ccedil" => 'ç',
        "Aacute" => 'Á',
        "Eacute" => 'É',
        "Iacute" => 'Í',
        "Oacute" => 'Ó',
        "Uacute" => 'Ú',
        "Uuml" => 'Ü',
        "Ntilde" => 'Ñ',
        "Ccedil" => 'Ç',
        "iquest" => '¿',
        "iexcl" => '¡',
        "laquo" => '«',
        "raquo" => '»',
        "ldquo" => '“',
        "rdquo" => '”',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "bull" => '•',
        "middot" => '·',
        "euro" => '€',
        "ordm" => 'º',
        "ordf" => 'ª',
        "deg" => '°',
        "rarr" => '→',
        _ => '\0',
    };
    if named != '\0' {
        return Some(named);
    }
    match entity.to_ascii_lowercase().as_str() {
        "nbsp" => Some(' '),
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

fn strip_element(input: &str, tag: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let lower_bytes = lower.as_bytes();
    let open = format!("<{tag}");
    let close = format!("</{tag}");
    let mut output = String::new();
    let mut position = 0usize;
    while let Some(relative) = lower[position..].find(&open) {
        let start = position + relative;
        let after = start + open.len();
        let boundary_ok = after >= lower_bytes.len()
            || matches!(
                lower_bytes[after],
                b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/'
            );
        if !boundary_ok {
            output.push_str(&input[position..after]);
            position = after;
            continue;
        }
        output.push_str(&input[position..start]);
        let Some(close_relative) = lower[after..].find(&close) else {
            position = input.len();
            break;
        };
        let close_start = after + close_relative;
        match lower[close_start..].find('>') {
            Some(gt) => position = close_start + gt + 1,
            None => {
                position = input.len();
                break;
            }
        }
    }
    if position < input.len() {
        output.push_str(&input[position..]);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numera_las_listas_ordenadas() {
        assert_eq!(
            html_to_text(
                "<ol><li>Abrir</li><li>Elegir<ul><li>uno</li></ul></li><li>Guardar</li></ol><ul><li>fin</li></ul>"
            )
            .replace("\n\n", "\n"),
            "1. Abrir\n2. Elegir\n- uno\n3. Guardar\n- fin"
        );
    }

    #[test]
    fn decodifica_acentos_y_signos() {
        assert_eq!(
            html_to_text(
                "&iquest;Qu&eacute; a&ntilde;o? &Aacute;rea &rarr; 5&euro;&hellip; &rara;"
            ),
            "¿Qué año? Área → 5€… &rara;"
        );
    }

    #[test]
    fn vacio_o_solo_espacios() {
        assert_eq!(html_to_text(""), "");
        assert_eq!(html_to_text("   \n\t "), "");
    }

    #[test]
    fn convierte_bloques_listas_y_saltos() {
        let html =
            "<div>Uno<br>Dos<br/>Tres</div><p>Cuatro</p><ul><li>Alpha</li><li>Beta</li></ul>";
        assert_eq!(
            html_to_text(html),
            "Uno\nDos\nTres\nCuatro\n- Alpha\n- Beta"
        );
    }

    #[test]
    fn conserva_enlaces_http_y_descarta_otros() {
        let html = "<p>Ver <a href=\"https://example.com/a?x=1&amp;y=2\">la guía</a> y <a href=\"https://example.com/b\">https://example.com/b</a> o <a href=\"javascript:alert(1)\">malo</a>.</p>";
        assert_eq!(
            html_to_text(html),
            "Ver la guía (https://example.com/a?x=1&y=2) y https://example.com/b o malo."
        );
    }

    #[test]
    fn convierte_code_en_linea_y_respeta_bloques() {
        let html = "<p>Usa <code>cargo test</code>.</p><pre><code>uno\ndos</code></pre>";
        assert_eq!(html_to_text(html), "Usa `cargo test`.\nuno\ndos");
    }

    #[test]
    fn elimina_script_style_y_etiquetas() {
        let html = "<style>.x { color: red; }</style><script>alert('x')</script><p>Hola <b>mundo</b></p><!-- oculto -->";
        assert_eq!(html_to_text(html), "Hola mundo");
    }

    #[test]
    fn decodifica_entidades_y_colapsa_saltos() {
        let html = "<p>&nbsp;a&amp;b &lt;c&gt; &quot;d&quot; &apos;e&apos; &#39;f&#39; &#x41;&#66;</p><div><br><br><br>fin   </div>";
        let text = html_to_text(html);
        assert!(text.contains("a&b <c> \"d\" 'e' 'f' AB"));
        assert!(text.contains("fin"));
        assert!(!text.contains("\n\n\n"));
        assert!(!text.contains("&lt;") && !text.contains("&amp;") && !text.contains("&#"));
    }

    #[test]
    fn no_deja_etiquetas_sueltas() {
        let html = "<p>Texto con < y > sueltos y <span>etiqueta</span></p>";
        let text = html_to_text(html);
        assert_eq!(text, "Texto con < y > sueltos y etiqueta");
    }
}
