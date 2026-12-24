## ADDED Requirements

### Requirement: Carpetas de documentos
The system SHALL permitir añadir y quitar carpetas de documentos por proyecto, excluir rutas y comprobar qué se puede leer antes de guardar.

#### Scenario: Comprobar una carpeta
- **WHEN** el usuario añade una carpeta y pulsa «Comprobar documentos»
- **THEN** ve cuántos documentos se pueden leer y cuáles no, con el motivo

#### Scenario: Carpeta inexistente
- **WHEN** intenta guardar una carpeta nueva que no existe
- **THEN** no se guarda y el error aparece junto a esa carpeta

#### Scenario: Envío al proveedor
- **WHEN** el usuario ve la sección de documentos
- **THEN** se le indica que los títulos y fragmentos relacionados se envían al proveedor del modelo que redacta, y que los datos usados quedan en el repositorio y llegan a los modelos que revisan e implementan
