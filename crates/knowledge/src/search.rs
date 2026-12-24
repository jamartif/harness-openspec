use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::fragments::fragments;
use crate::{Corpus, Fragment};

const K1: f64 = 1.2;
const B: f64 = 0.75;
const TITLE_WEIGHT: u32 = 3;
const PATH_WEIGHT: u32 = 3;

const STOP_WORDS: &[&str] = &[
    "a", "al", "ante", "con", "como", "cual", "cuando", "de", "del", "desde", "donde", "el",
    "ella", "en", "es", "esa", "ese", "eso", "esta", "este", "esto", "ha", "hay", "la", "las",
    "le", "lo", "los", "me", "mi", "mis", "mas", "muy", "no", "o", "para", "pero", "por", "porque",
    "que", "quien", "se", "si", "sin", "solo", "son", "su", "sus", "sobre", "tan", "te", "tu",
    "un", "una", "uno", "y", "ya", "the", "of", "to", "in", "is", "and", "or", "for", "it", "on",
];

const SUFFIXES: &[&str] = &[
    "amientos", "imientos", "amiento", "imiento", "aciones", "iciones", "acion", "icion", "adores",
    "ador", "adora", "amente", "mente", "ando", "iendo", "arse", "erse", "irse", "ados", "adas",
    "idos", "idas", "ado", "ada", "ido", "ida", "ar", "er", "ir", "an", "en", "es", "os", "as",
    "a", "e", "o", "s",
];

pub fn search(
    corpus: &Corpus,
    queries: &[String],
    limit: usize,
    max_chars: usize,
) -> Vec<Fragment> {
    if limit == 0 || queries.is_empty() {
        return Vec::new();
    }

    let fragments = fragments(corpus);
    if fragments.is_empty() {
        return Vec::new();
    }

    let mut docs: Vec<Doc> = Vec::with_capacity(fragments.len());
    for fragment in &fragments {
        let mut terms: HashMap<String, u32> = HashMap::new();
        for token in tokenize(&fragment.text) {
            *terms.entry(token).or_default() += 1;
        }
        if let Some(section) = &fragment.section {
            for token in tokenize(section) {
                *terms.entry(token).or_default() += TITLE_WEIGHT;
            }
        }
        for token in tokenize(&fragment.path) {
            *terms.entry(token).or_default() += PATH_WEIGHT;
        }
        let length: u32 = terms.values().sum();
        docs.push(Doc { terms, length });
    }

    let n = docs.len() as f64;
    let total_length: u64 = docs.iter().map(|doc| u64::from(doc.length)).sum();
    let average_length = total_length as f64 / n;
    if average_length == 0.0 {
        return Vec::new();
    }

    let mut document_frequency: HashMap<String, u32> = HashMap::new();
    for doc in &docs {
        for term in doc.terms.keys() {
            *document_frequency.entry(term.clone()).or_default() += 1;
        }
    }

    let mut rankings: Vec<Vec<usize>> = Vec::with_capacity(queries.len());
    for query in queries {
        let mut terms: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for token in tokenize(query) {
            if seen.insert(token.clone()) {
                terms.push(token);
            }
        }
        let mut scored: Vec<(f64, usize)> = Vec::new();
        for (index, doc) in docs.iter().enumerate() {
            let mut score = 0.0;
            for term in &terms {
                let Some(&tf) = doc.terms.get(term) else {
                    continue;
                };
                let df = document_frequency.get(term).copied().unwrap_or(0) as f64;
                let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
                let tf = f64::from(tf);
                let denominator = tf + K1 * (1.0 - B + B * f64::from(doc.length) / average_length);
                score += idf * tf * (K1 + 1.0) / denominator;
            }
            if score > 0.0 {
                scored.push((score, index));
            }
        }
        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        rankings.push(scored.into_iter().map(|(_, index)| index).collect());
    }

    let mut cursors = vec![0usize; rankings.len()];
    let mut selected = vec![false; fragments.len()];
    let mut result = Vec::new();
    let mut used_chars = 0usize;

    'outer: loop {
        let mut added = false;
        for (query_index, ranking) in rankings.iter().enumerate() {
            loop {
                if result.len() >= limit {
                    break 'outer;
                }
                let Some(&index) = ranking.get(cursors[query_index]) else {
                    break;
                };
                cursors[query_index] += 1;
                if selected[index] {
                    continue;
                }
                let length = fragments[index].text.chars().count();
                if used_chars.saturating_add(length) > max_chars {
                    continue;
                }
                selected[index] = true;
                used_chars += length;
                result.push(fragments[index].clone());
                added = true;
                break;
            }
        }
        if !added {
            break;
        }
    }

    result
}

struct Doc {
    terms: HashMap<String, u32>,
    length: u32,
}

pub(crate) fn tokenize(text: &str) -> Vec<String> {
    let split = split_camel_case(text);
    let folded = fold(&split);
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in folded.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            current.push(ch);
        } else {
            flush_token(&mut current, &mut tokens);
        }
    }
    flush_token(&mut current, &mut tokens);
    tokens
}

fn flush_token(current: &mut String, tokens: &mut Vec<String>) {
    if current.len() > 1 && !STOP_WORDS.contains(&current.as_str()) {
        tokens.push(stem(current));
    }
    current.clear();
}

fn split_camel_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut previous: Option<char> = None;
    for ch in text.chars() {
        if let Some(prev) = previous {
            if prev.is_ascii_lowercase() && ch.is_ascii_uppercase() {
                out.push(' ');
            }
        }
        out.push(ch);
        previous = Some(ch);
    }
    out
}

fn fold(text: &str) -> String {
    let lowered = text.to_lowercase();
    let mut out = String::with_capacity(lowered.len());
    for ch in lowered.chars() {
        if ('\u{0300}'..='\u{036f}').contains(&ch) {
            continue;
        }
        if let Some(base) = accent_base(ch) {
            out.push(base);
        } else {
            out.push(ch);
        }
    }
    out
}

fn accent_base(ch: char) -> Option<char> {
    if "àáâãäåāăąǎǟǡǻȁȃȧạảấầẩẫậắằẳẵặ".contains(ch) {
        Some('a')
    } else if "èéêëēĕėęěȅȇẹẻẽếềểễệ".contains(ch) {
        Some('e')
    } else if "ìíîïĩīĭįȉȋỉị".contains(ch) {
        Some('i')
    } else if "òóôõöōŏőǒȍȏȫȭȯȱọỏốồổỗộớờởỡợ".contains(ch) {
        Some('o')
    } else if "ùúûüũūŭůűųǔȕȗụủứừửữự".contains(ch) {
        Some('u')
    } else if "ýÿŷȳỳỵỷỹ".contains(ch) {
        Some('y')
    } else if "çćĉċč".contains(ch) {
        Some('c')
    } else if "ñńņňǹȵṅṇṉṋ".contains(ch) {
        Some('n')
    } else if "śŝşšșṡṣṥṧṩ".contains(ch) {
        Some('s')
    } else if "źżžẑẓẕ".contains(ch) {
        Some('z')
    } else if "ďḋḍḏ".contains(ch) {
        Some('d')
    } else if "ĝğġģǧǵḡ".contains(ch) {
        Some('g')
    } else if "ĥȟḣḥḧḩḫ".contains(ch) {
        Some('h')
    } else if "ĵ".contains(ch) {
        Some('j')
    } else if "ķǩḱḳḵ".contains(ch) {
        Some('k')
    } else if "ĺļľḷḹḻḽ".contains(ch) {
        Some('l')
    } else if "ŕŗřȑȓṙṛṝṟ".contains(ch) {
        Some('r')
    } else if "ţťțṫṭṯṱ".contains(ch) {
        Some('t')
    } else if "ŵẁẃẅẇẉ".contains(ch) {
        Some('w')
    } else if "ḟ".contains(ch) {
        Some('f')
    } else if "ṕṗ".contains(ch) {
        Some('p')
    } else if "ṽṿ".contains(ch) {
        Some('v')
    } else if "ḃḅḇ".contains(ch) {
        Some('b')
    } else if "ẋẍ".contains(ch) {
        Some('x')
    } else if "ḿṁṃ".contains(ch) {
        Some('m')
    } else {
        None
    }
}

fn stem(word: &str) -> String {
    // «redes» y «red», pero también «bases» y «base»: con un resto de tres letras
    // no se sabe si el singular lleva la «e», así que se quita en las dos formas.
    if let Some(remaining) = word.strip_suffix("es").or_else(|| word.strip_suffix('e')) {
        let bytes = remaining.as_bytes();
        if bytes.len() == 3
            && bytes.iter().all(u8::is_ascii_alphabetic)
            && !b"aeiou".contains(&bytes[2])
        {
            return remaining.to_owned();
        }
    }
    if word.len() <= 4 || word.bytes().all(|byte| byte.is_ascii_digit()) {
        return word.to_owned();
    }
    for suffix in SUFFIXES {
        if let Some(remaining) = word.strip_suffix(suffix) {
            if remaining.len() >= 4 {
                return remaining.to_owned();
            }
        }
    }
    word.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Section, SourceFile};

    #[test]
    fn palabras_acentos_mayusculas_y_sufijos() {
        assert_eq!(tokenize("camión Camión CAMION"), vec!["camion"; 3]);
        assert_eq!(
            tokenize("cami\u{0301}on nin\u{0303}o"),
            vec!["camion", "nino"]
        );
        assert_eq!(tokenize("ramas rama"), vec!["rama", "rama"]);
        assert_eq!(tokenize("camelCase"), vec!["camel", "cas"]);
        assert_eq!(tokenize("de la y a"), Vec::<String>::new());
        assert_eq!(tokenize("12345"), vec!["12345"]);
    }

    #[test]
    fn es_final_de_resto_de_tres_letras_con_consonante_o_y() {
        assert_eq!(tokenize("red"), tokenize("redes"));
        assert_eq!(tokenize("mes"), tokenize("meses"));
        assert_eq!(tokenize("ley"), tokenize("leyes"));
        assert_eq!(tokenize("base"), tokenize("bases"));
        assert_eq!(tokenize("fase"), tokenize("fases"));
        assert_eq!(tokenize("redes"), vec!["red"]);
        assert_eq!(tokenize("meses"), vec!["mes"]);
        assert_eq!(tokenize("leyes"), vec!["ley"]);
    }

    #[test]
    fn la_regla_de_es_no_cambia_otras_palabras() {
        assert_eq!(tokenize("clases"), vec!["clas"]);
        assert_eq!(tokenize("tres"), vec!["tres"]);
        assert_eq!(tokenize("mesas"), vec!["mesa"]);
        assert_eq!(tokenize("crees"), vec!["cree"]);
        assert_eq!(tokenize("papeles"), vec!["papel"]);
    }

    #[test]
    fn orden_empate_es_orden_del_corpus() {
        let corpus = Corpus {
            files: vec![
                SourceFile {
                    path: "docs/a.md".into(),
                    sections: vec![Section {
                        title: None,
                        page: None,
                        text: "palabra".into(),
                    }],
                },
                SourceFile {
                    path: "docs/b.md".into(),
                    sections: vec![Section {
                        title: None,
                        page: None,
                        text: "palabra".into(),
                    }],
                },
            ],
            unreadable: Vec::new(),
            unmatched_exclusions: Vec::new(),
        };
        let result = search(&corpus, &["palabra".into()], 5, 1000);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].path, "docs/a.md");
        assert_eq!(result[1].path, "docs/b.md");
    }

    #[test]
    fn mezcla_por_turnos_sin_repetir_y_con_limite_de_caracteres() {
        let corpus = Corpus {
            files: vec![
                SourceFile {
                    path: "docs/a.md".into(),
                    sections: vec![Section {
                        title: None,
                        page: None,
                        text: "alfa".into(),
                    }],
                },
                SourceFile {
                    path: "docs/b.md".into(),
                    sections: vec![Section {
                        title: None,
                        page: None,
                        text: "beta".into(),
                    }],
                },
                SourceFile {
                    path: "docs/c.md".into(),
                    sections: vec![Section {
                        title: None,
                        page: None,
                        text: "alfa beta".into(),
                    }],
                },
            ],
            unreadable: Vec::new(),
            unmatched_exclusions: Vec::new(),
        };
        let result = search(&corpus, &["alfa".into(), "beta".into()], 3, 1000);
        assert_eq!(result.len(), 3);
        let paths: Vec<&str> = result.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["docs/a.md", "docs/b.md", "docs/c.md"]);

        let limited = search(&corpus, &["beta".into()], 5, 3);
        assert_eq!(limited.len(), 0);
        let limited = search(&corpus, &["beta".into()], 5, 4);
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0].path, "docs/b.md");
    }
}
