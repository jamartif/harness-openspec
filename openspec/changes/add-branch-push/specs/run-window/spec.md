## MODIFIED Requirements

### Requirement: Entrega visible
The system SHALL mostrar, al entregar, el nombre de la rama, las órdenes para verla y compararla, y el uso de cada agente. Un coste que la CLI no informe SHALL aparecer como desconocido.

#### Scenario: Resultado entregado
- **WHEN** la ejecución termina con la rama entregada
- **THEN** se ve `harness/<id>` y se puede copiar la orden para compararla
- **AND** se indica que la rama activa y los archivos del repositorio no han cambiado

#### Scenario: Subir la rama
- **WHEN** la rama está entregada y el repositorio tiene algún remoto
- **THEN** la app pregunta si se quiere subir y enseña la rama y el remoto antes de hacerlo
- **AND** no subirla no impide nada y se puede hacer más tarde desde la misma pantalla

#### Scenario: Varios remotos
- **WHEN** el repositorio tiene más de un remoto
- **THEN** el usuario elige a cuál, con `origin` elegido al principio si existe

#### Scenario: Sin remotos
- **WHEN** el repositorio no tiene remotos
- **THEN** no se ofrece subirla

#### Scenario: Después de subirla
- **WHEN** la rama se ha subido a GitHub, GitLab o Azure DevOps
- **THEN** se puede abrir en el navegador la rama y la página para crear la *pull request*
