use serde_json::Value;

/// Añade al prompt la orden de responder con el esquema cuando existe.
pub(crate) fn build_prompt(prompt: &str, schema: Option<&Value>) -> String {
    match schema {
        Some(schema) => format!(
            "{prompt}\n\nResponde solo con un objeto JSON que cumpla este esquema:\n{schema}\nNo añadas texto fuera del objeto JSON."
        ),
        None => prompt.to_owned(),
    }
}

/// Extrae el primer objeto JSON legible comprendido entre llaves.
pub(crate) fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if start > end {
        return None;
    }
    let value: Value = serde_json::from_str(&text[start..=end]).ok()?;
    if value.is_object() {
        Some(value)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prompt_sin_esquema_no_cambia_y_con_esquema_lo_añade() {
        assert_eq!(build_prompt("hola", None), "hola");
        let schema = json!({"type": "object"});
        let prompt = build_prompt("hola", Some(&schema));
        assert!(prompt.starts_with("hola\n\n"));
        assert!(prompt.contains("objeto JSON"));
        assert!(prompt.contains(&schema.to_string()));
    }

    #[test]
    fn extrae_json_en_bloque_markdown_y_entre_llaves() {
        assert_eq!(
            extract_json("Aquí está:\n```json\n{\"a\":1}\n```"),
            Some(json!({"a": 1}))
        );
        assert_eq!(
            extract_json("texto antes {\"a\":{\"b\":2}} texto después"),
            Some(json!({"a": {"b": 2}}))
        );
        assert_eq!(extract_json("no hay json"), None);
        assert_eq!(extract_json("[1,2]"), None);
    }
}
