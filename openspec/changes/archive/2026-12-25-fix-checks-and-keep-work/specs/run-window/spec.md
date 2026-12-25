## ADDED Requirements

### Requirement: Fallo que la app puede arreglar
The system SHALL decir, cuando una tarea se detiene porque fallaron sus comprobaciones, que al reintentar se conserva lo hecho. Si alguna de las que fallan es un formateador reconocido sin orden de arreglo, SHALL decir cuál añadir y dónde.

#### Scenario: Falla el formato
- **WHEN** una tarea se detiene por `cargo fmt --all --check` y no tiene orden de arreglo
- **THEN** se indica añadir `cargo fmt --all` en la configuración y reintentar

#### Scenario: Fallo de un test
- **WHEN** una tarea se detiene porque falla un test
- **THEN** se dice que se conserva lo hecho y no se propone ninguna orden
