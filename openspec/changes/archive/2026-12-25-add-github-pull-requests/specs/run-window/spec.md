## ADDED Requirements

### Requirement: Pull request desde la ventana
The system SHALL enseñar el título, la descripción, el repositorio, la rama y el destino antes de crear una *pull request* en GitHub, y dejar editar el título y la descripción. Después SHALL mostrar su número, su estado, sus comprobaciones y su revisión, con acciones para actualizar y abrir.

#### Scenario: Confirmar
- **WHEN** el usuario pide crear la *pull request*
- **THEN** ve el texto y dónde se publicará, y nada se publica hasta que lo confirma

#### Scenario: Falla al crear
- **WHEN** GitHub la rechaza
- **THEN** se ve el motivo y se conserva el texto escrito

#### Scenario: Sin la CLI de GitHub
- **WHEN** `gh` no está instalada
- **THEN** se dice cómo instalarla e iniciar sesión, y se puede abrir la página en el navegador

#### Scenario: Comprobaciones fallidas
- **WHEN** alguna comprobación de la *pull request* falla
- **THEN** se ve cuáles

#### Scenario: Otros servicios
- **WHEN** la rama se ha subido a GitLab o Azure DevOps
- **THEN** se sigue abriendo la página en el navegador
