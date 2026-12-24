## MODIFIED Requirements

### Requirement: Señalar lo que no se lee
The system SHALL indicar cada documento admitido que no ha podido leer y el motivo. Al llegar a 2000 documentos SHALL dejar de leer y avisar de la carpeta en la que se detuvo.

#### Scenario: PDF escaneado
- **WHEN** un PDF no contiene texto
- **THEN** aparece como no legible por estar escaneado y el resto se consulta

### Requirement: Leer sin modificar
The system SHALL leer los documentos Markdown, de texto, PDF y DOCX de las carpetas del proyecto sin modificarlos, y MUST omitir las rutas excluidas. También omite los archivos y carpetas ocultos, los enlaces simbólicos y las carpetas `node_modules` y `target`.

#### Scenario: Carpeta con varios formatos
- **WHEN** la carpeta contiene un Markdown, un PDF con texto y un DOCX
- **THEN** se puede buscar en los tres y los originales no cambian

#### Scenario: Ruta excluida
- **WHEN** el usuario excluye `privado`
- **THEN** la búsqueda no lee sus archivos ni entrega fragmentos suyos, aunque otra carpeta del proyecto los contenga

#### Scenario: Exclusión que no existe
- **WHEN** una exclusión no coincide con ningún archivo ni carpeta
- **THEN** se avisa al usuario
