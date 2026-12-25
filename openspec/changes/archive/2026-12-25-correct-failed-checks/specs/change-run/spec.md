## ADDED Requirements

### Requirement: Comprobaciones que fallan en la pull request
The system SHALL leer, junto a los comentarios pendientes, las comprobaciones que fallan en el último commit de la *pull request*, con el final del registro del paso que falló cuando es de GitHub Actions. SHALL NOT guardar los registros, volver a lanzar comprobaciones ni cambiar nada en GitHub.

#### Scenario: Registro legible
- **WHEN** falla un trabajo de GitHub Actions
- **THEN** se obtiene la orden que falló y el final de su salida, sin fechas ni secuencias de terminal

#### Scenario: Registro no disponible
- **WHEN** no se puede leer el registro de una comprobación
- **THEN** la comprobación aparece igualmente y se dice que falta su registro

#### Scenario: Ejecución repetida
- **WHEN** una comprobación falló y después pasó al repetirla en el mismo commit
- **THEN** no aparece como fallida
