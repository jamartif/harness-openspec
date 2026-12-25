//! Diferencias entre la especificación vigente y el delta de un cambio.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Diferencia de un requisito respecto a la especificación vigente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecChange {
    pub capability: String,
    pub requirement: String,
    pub kind: SpecChangeKind,
    /// Bloque vigente; vacío si no existe.
    pub before: String,
    /// Bloque nuevo; vacío en `removed`.
    pub after: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpecChangeKind {
    Modified,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RequirementBlock {
    pub name: String,
    pub text: String,
}

struct ParsedBlock {
    section: Option<String>,
    block: RequirementBlock,
}

fn finish_block(
    current: &mut Option<(Option<String>, String, Vec<String>)>,
    blocks: &mut Vec<ParsedBlock>,
) {
    if let Some((section, name, lines)) = current.take() {
        let text = lines.join("\n");
        blocks.push(ParsedBlock {
            section,
            block: RequirementBlock {
                name,
                text: text.trim_end().to_owned(),
            },
        });
    }
}

/// Nombre de un encabezado de requisito, con la misma tolerancia que OpenSpec.
fn requirement_name(line: &str) -> Option<&str> {
    let (keyword, name) = line.strip_prefix("###")?.split_once(':')?;
    let name = name.trim();
    (keyword.trim().eq_ignore_ascii_case("requirement") && !name.is_empty()).then_some(name)
}

fn is_section(section: Option<&str>, title: &str) -> bool {
    section
        .and_then(|line| line.strip_prefix("##"))
        .is_some_and(|text| text.trim().eq_ignore_ascii_case(title))
}

fn parse_blocks(spec: &str) -> Vec<ParsedBlock> {
    let mut blocks = Vec::new();
    let mut section: Option<String> = None;
    let mut current: Option<(Option<String>, String, Vec<String>)> = None;
    let mut fence: Option<&str> = None;

    for line in spec.lines() {
        let trimmed = line.trim_start();
        if let Some(open) = fence {
            if let Some((_, _, lines)) = current.as_mut() {
                lines.push(line.to_owned());
            }
            if trimmed.starts_with(open) {
                fence = None;
            }
            continue;
        }
        if let Some(mark) = ["```", "~~~"]
            .into_iter()
            .find(|mark| trimmed.starts_with(mark))
        {
            fence = Some(mark);
            if let Some((_, _, lines)) = current.as_mut() {
                lines.push(line.to_owned());
            }
            continue;
        }
        if line.starts_with("## ") {
            finish_block(&mut current, &mut blocks);
            section = Some(line.trim().to_owned());
            continue;
        }
        if let Some(name) = requirement_name(line) {
            finish_block(&mut current, &mut blocks);
            current = Some((
                section.clone(),
                name.trim().to_owned(),
                vec![line.to_owned()],
            ));
            continue;
        }
        if line.starts_with("### ") {
            finish_block(&mut current, &mut blocks);
            continue;
        }
        if let Some((_, _, lines)) = current.as_mut() {
            lines.push(line.to_owned());
        }
    }
    finish_block(&mut current, &mut blocks);
    blocks
}

/// Bloques de requisito con su nombre y su texto completo, sin espacios al final.
pub(crate) fn requirement_blocks(spec: &str) -> Vec<RequirementBlock> {
    parse_blocks(spec)
        .into_iter()
        .map(|parsed| parsed.block)
        .collect()
}

/// Requisitos `MODIFIED` o `REMOVED` que no existen en la especificación vigente.
pub fn check_delta_targets(capability: &str, current: Option<&str>, delta: &str) -> Vec<String> {
    let current_names: Option<Vec<String>> = current.map(|text| {
        let mut names = Vec::new();
        for block in requirement_blocks(text) {
            if !names.contains(&block.name) {
                names.push(block.name);
            }
        }
        names
    });
    let mut errors = Vec::new();
    for parsed in parse_blocks(delta) {
        let section = parsed.section.as_deref();
        let is_modified = is_section(section, "MODIFIED Requirements");
        let is_removed = is_section(section, "REMOVED Requirements");
        if !is_modified && !is_removed {
            continue;
        }
        let name = parsed.block.name;
        let Some(names) = &current_names else {
            let message = if is_modified {
                format!(
                    "en «{capability}» no existe especificación vigente: el requisito «{name}» no puede ir en MODIFIED Requirements (usa ADDED Requirements)"
                )
            } else {
                format!(
                    "en «{capability}» no existe especificación vigente: el requisito «{name}» no puede ir en REMOVED Requirements"
                )
            };
            errors.push(message);
            continue;
        };
        if names.iter().any(|existing| existing == &name) {
            continue;
        }
        let vigentes = if names.is_empty() {
            "ninguno".to_owned()
        } else {
            names
                .iter()
                .map(|existing| format!("«{existing}»"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let message = if is_modified {
            format!(
                "en «{capability}», el requisito «{name}» está en MODIFIED Requirements pero no existe en la especificación vigente (requisitos vigentes: {vigentes}; si es nuevo, usa ADDED Requirements)"
            )
        } else {
            format!(
                "en «{capability}», el requisito «{name}» está en REMOVED Requirements pero no existe en la especificación vigente (requisitos vigentes: {vigentes})"
            )
        };
        errors.push(message);
    }
    errors
}

/// Diferencias de los requisitos modificados o retirados, en el orden del delta.
pub fn spec_changes(capability: &str, current: &str, delta: &str) -> Vec<SpecChange> {
    let current_blocks = parse_blocks(current);
    let current_by_name: HashMap<&str, &str> = current_blocks
        .iter()
        .map(|parsed| (parsed.block.name.as_str(), parsed.block.text.as_str()))
        .collect();

    let mut changes = Vec::new();
    for parsed in parse_blocks(delta) {
        let before = current_by_name
            .get(parsed.block.name.as_str())
            .copied()
            .unwrap_or("");
        let section = parsed.section.as_deref();
        if is_section(section, "MODIFIED Requirements") {
            if before != parsed.block.text {
                changes.push(SpecChange {
                    capability: capability.to_owned(),
                    requirement: parsed.block.name,
                    kind: SpecChangeKind::Modified,
                    before: before.to_owned(),
                    after: parsed.block.text,
                });
            }
        } else if is_section(section, "REMOVED Requirements") {
            changes.push(SpecChange {
                capability: capability.to_owned(),
                requirement: parsed.block.name,
                kind: SpecChangeKind::Removed,
                before: before.to_owned(),
                after: String::new(),
            });
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CURRENT: &str = "\
## Requirements

### Requirement: Uno

El sistema SHALL hacer uno.

#### Scenario: Primero

- **WHEN** se pide
- **THEN** hace uno

#### Scenario: Segundo

- **WHEN** se repite
- **THEN** sigue haciendo uno

### Requirement: Dos

El sistema SHALL hacer dos.

#### Scenario: Uso

- **WHEN** se usa
- **THEN** hace dos
";

    #[test]
    fn bloque_con_varios_escenarios_y_sin_espacios_al_final() {
        let delta = "\
## MODIFIED Requirements

### Requirement: Uno

El sistema SHALL hacer uno mejor.

#### Scenario: Primero

- **WHEN** se pide
- **THEN** hace uno mejor

#### Scenario: Segundo

- **WHEN** se repite
- **THEN** sigue haciendo uno

";
        let changes = spec_changes("capacidad", CURRENT, delta);
        assert_eq!(changes.len(), 1);
        let change = &changes[0];
        assert_eq!(change.capability, "capacidad");
        assert_eq!(change.requirement, "Uno");
        assert_eq!(change.kind, SpecChangeKind::Modified);
        assert!(change.before.starts_with("### Requirement: Uno\n"));
        assert!(change.before.contains("#### Scenario: Primero"));
        assert!(change.before.contains("#### Scenario: Segundo"));
        assert!(!change.before.contains("### Requirement: Dos"));
        assert!(!change.before.ends_with('\n'));
        assert!(change.after.contains("hace uno mejor"));
        assert!(!change.after.ends_with('\n'));
    }

    #[test]
    fn encabezado_dentro_de_bloque_de_codigo_no_corta_el_bloque() {
        let current = "\
## Requirements

### Requirement: Uno

```md
### Requirement: Falso
## Sección falsa
```

Fin del bloque.
";
        let delta = "\
## MODIFIED Requirements

### Requirement: Uno

~~~md
### Requirement: Otro falso
## Otra sección
~~~

Fin distinto.
";
        let changes = spec_changes("capacidad", current, delta);
        assert_eq!(changes.len(), 1);
        assert!(changes[0].before.contains("### Requirement: Falso"));
        assert!(changes[0].before.contains("## Sección falsa"));
        assert!(changes[0].before.contains("Fin del bloque."));
        assert!(changes[0].after.contains("### Requirement: Otro falso"));
        assert!(changes[0].after.contains("Otra sección"));
    }

    #[test]
    fn requisito_retirado_y_modificado_sin_cambios() {
        let delta = "\
## MODIFIED Requirements

### Requirement: Dos

El sistema SHALL hacer dos.

#### Scenario: Uso

- **WHEN** se usa
- **THEN** hace dos

## REMOVED Requirements

### Requirement: Uno
";
        let changes = spec_changes("capacidad", CURRENT, delta);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].requirement, "Uno");
        assert_eq!(changes[0].kind, SpecChangeKind::Removed);
        assert!(changes[0].before.contains("#### Scenario: Primero"));
        assert_eq!(changes[0].after, "");
    }

    #[test]
    fn vigente_inexistente_y_nombres_recortados() {
        let delta = "\
## ADDED Requirements

### Requirement: Nuevo

SHALL algo.

## MODIFIED Requirements

### Requirement:   Nuevo  

SHALL algo distinto.

## REMOVED Requirements

### Requirement: Fantasma
";
        let changes = spec_changes("nueva", "", delta);
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].requirement, "Nuevo");
        assert_eq!(changes[0].kind, SpecChangeKind::Modified);
        assert_eq!(changes[0].before, "");
        assert_eq!(
            changes[0].after,
            "### Requirement:   Nuevo  \n\nSHALL algo distinto."
        );
        assert_eq!(changes[1].requirement, "Fantasma");
        assert_eq!(changes[1].kind, SpecChangeKind::Removed);
        assert_eq!(changes[1].before, "");
        assert_eq!(changes[1].after, "");
    }

    #[test]
    fn encabezados_con_otra_forma_que_openspec_acepta() {
        let delta = "## Modified requirements\n\n###  requirement:Uno\n\nCambiado.\n";
        let changes = spec_changes("capacidad", CURRENT, delta);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].requirement, "Uno");
        assert!(changes[0].before.contains("#### Scenario: Segundo"));
        assert!(parse_blocks("#### Requirement: No\n").is_empty());
    }

    #[test]
    fn orden_del_delta() {
        let current = "\
## Requirements

### Requirement: Uno

Uno.

### Requirement: Dos

Dos.

### Requirement: Tres

Tres.
";
        let delta = "\
## REMOVED Requirements

### Requirement: Tres

## MODIFIED Requirements

### Requirement: Uno

Uno cambiado.

### Requirement: Dos

Dos.

## REMOVED Requirements

### Requirement: Dos
";
        let changes = spec_changes("capacidad", current, delta);
        let names: Vec<&str> = changes
            .iter()
            .map(|change| change.requirement.as_str())
            .collect();
        assert_eq!(names, ["Tres", "Uno", "Dos"]);
        assert_eq!(changes[0].kind, SpecChangeKind::Removed);
        assert_eq!(changes[1].kind, SpecChangeKind::Modified);
        assert_eq!(changes[2].kind, SpecChangeKind::Removed);
    }

    #[test]
    fn requisitos_modificados_o_retirados_que_no_existen() {
        let delta = "\
## MODIFIED Requirements

### Requirement: Dos

Cambiado.

## REMOVED Requirements

### Requirement: Fantasma
";
        assert_eq!(
            check_delta_targets("capacidad", Some(CURRENT), delta),
            vec![
                "en «capacidad», el requisito «Fantasma» está en REMOVED Requirements pero no existe en la especificación vigente (requisitos vigentes: «Uno», «Dos»)"
                    .to_owned()
            ]
        );

        let delta = "\
## MODIFIED Requirements

### Requirement: Nuevo

Cambiado.

## REMOVED Requirements

### Requirement: Otro
";
        assert_eq!(
            check_delta_targets("capacidad", Some(CURRENT), delta),
            vec![
                "en «capacidad», el requisito «Nuevo» está en MODIFIED Requirements pero no existe en la especificación vigente (requisitos vigentes: «Uno», «Dos»; si es nuevo, usa ADDED Requirements)"
                    .to_owned(),
                "en «capacidad», el requisito «Otro» está en REMOVED Requirements pero no existe en la especificación vigente (requisitos vigentes: «Uno», «Dos»)"
                    .to_owned(),
            ]
        );

        let delta = "\
## MODIFIED Requirements

### Requirement: Nuevo

Cambiado.

## REMOVED Requirements

### Requirement: Otro
";
        assert_eq!(
            check_delta_targets("nueva", None, delta),
            vec![
                "en «nueva» no existe especificación vigente: el requisito «Nuevo» no puede ir en MODIFIED Requirements (usa ADDED Requirements)"
                    .to_owned(),
                "en «nueva» no existe especificación vigente: el requisito «Otro» no puede ir en REMOVED Requirements"
                    .to_owned(),
            ]
        );
        assert_eq!(
            check_delta_targets("nueva", Some(""), delta),
            vec![
                "en «nueva», el requisito «Nuevo» está en MODIFIED Requirements pero no existe en la especificación vigente (requisitos vigentes: ninguno; si es nuevo, usa ADDED Requirements)"
                    .to_owned(),
                "en «nueva», el requisito «Otro» está en REMOVED Requirements pero no existe en la especificación vigente (requisitos vigentes: ninguno)"
                    .to_owned(),
            ]
        );
    }

    #[test]
    fn requisitos_existentes_y_secciones_que_no_cuentan() {
        let current = "\
## Requirements

### Requirement: Uno

Uno.

### Requirement: Uno

Repetido.

### Requirement: Dos

Dos.
";
        let delta = "\
## ADDED Requirements

### Requirement: Nuevo

SHALL algo.

## MODIFIED Requirements

### Requirement: Uno

Uno cambiado.

## REMOVED Requirements

### Requirement: Dos
";
        assert!(check_delta_targets("capacidad", Some(current), delta).is_empty());

        let delta = "\
## MODIFIED Requirements

### Requirement: Fantasma

```md
## REMOVED Requirements
### Requirement: Falso
```

Cambiado.
";
        assert_eq!(
            check_delta_targets("capacidad", Some(current), delta),
            vec![
                "en «capacidad», el requisito «Fantasma» está en MODIFIED Requirements pero no existe en la especificación vigente (requisitos vigentes: «Uno», «Dos»; si es nuevo, usa ADDED Requirements)"
                    .to_owned()
            ]
        );
    }

    #[test]
    fn claves_json_en_camel_case() {
        let modified = SpecChange {
            capability: "capacidad".to_owned(),
            requirement: "Uno".to_owned(),
            kind: SpecChangeKind::Modified,
            before: "antes".to_owned(),
            after: "después".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(&modified).unwrap(),
            json!({
                "capability": "capacidad",
                "requirement": "Uno",
                "kind": "modified",
                "before": "antes",
                "after": "después"
            })
        );
        let removed = SpecChange {
            kind: SpecChangeKind::Removed,
            after: String::new(),
            ..modified
        };
        assert_eq!(serde_json::to_value(&removed).unwrap()["kind"], "removed");
        let parsed: SpecChange = serde_json::from_value(json!({
            "capability": "capacidad",
            "requirement": "Uno",
            "kind": "modified",
            "before": "antes",
            "after": "después"
        }))
        .unwrap();
        assert_eq!(parsed.requirement, "Uno");
    }
}
