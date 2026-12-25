# skills Specification

## Purpose

Usar en los agentes de la app las skills que el usuario elija, sin darles más permisos.

## Requirements

### Requirement: Encontrar skills
The system SHALL mostrar en cada proyecto las skills instaladas para Claude, Codex, GitHub Copilot y OpenCode, las de los plugins instalados en Claude, las del repositorio y las propias, con su origen. SHALL NOT modificarlas.

#### Scenario: Skill enlazada desde dos sitios
- **WHEN** la misma skill está enlazada desde dos carpetas
- **THEN** aparece una vez

#### Scenario: Carpeta ilegible
- **WHEN** una de las carpetas de skills no se puede leer
- **THEN** se muestran las demás

#### Scenario: Enlace del repositorio hacia fuera
- **WHEN** el repositorio contiene una skill que es un enlace a una carpeta de fuera
- **THEN** no se ofrece

#### Scenario: Plugin actualizado
- **WHEN** un plugin cambia de versión y conserva la skill
- **THEN** sigue siendo la misma skill para el proyecto

### Requirement: Activar una skill
The system SHALL activar una skill solo cuando el usuario lo pide, después de poder ver su contenido, su origen y lo que ocupa, y solo para las funciones que elija. SHALL NOT activar ninguna por su cuenta. Sin ninguna función, SHALL quedar disponible solo para los agentes propios que la elijan.

#### Scenario: Skill del repositorio
- **WHEN** el repositorio trae skills
- **THEN** se ofrecen sin activar y se dice que las escribió quien puede cambiar el repositorio

#### Scenario: Cambia mientras se mira
- **WHEN** la skill cambia entre que se muestra y se activa
- **THEN** no se activa y se pide volver a abrirla

#### Scenario: Partes que no funcionarán
- **WHEN** la skill pide ejecutar comandos, usar otras herramientas o incluye archivos que no se entregan
- **THEN** se avisa antes de activarla

#### Scenario: Demasiado grande
- **WHEN** la skill supera el tamaño admitido
- **THEN** se ve, con el motivo, pero no se puede activar

#### Scenario: Sin función
- **WHEN** el usuario desmarca todas las funciones de una skill activa
- **THEN** sigue activa y se dice que solo la usan los agentes que la elijan

### Requirement: Versión fijada
The system SHALL usar la copia de la skill que el usuario activó, y cada ejecución SHALL conservar la que usó.

#### Scenario: La skill se actualiza
- **WHEN** el original cambia después de activarla
- **THEN** se avisa de que hay una versión nueva y se sigue usando la copia hasta que el usuario actualice

#### Scenario: La skill desaparece
- **WHEN** el original ya no está
- **THEN** se dice y se sigue usando la copia

#### Scenario: Ejecución en marcha
- **WHEN** se actualiza o se quita una skill con una ejecución a medias
- **THEN** esa ejecución sigue con la que tenía

### Requirement: Entregar la skill al agente
The system SHALL incluir el texto de la skill en el encargo de las funciones elegidas, igual con cualquier CLI. SHALL decir al agente que no cambia el encargo, las normas del proyecto ni sus permisos. SHALL NOT entregar scripts ni otros archivos que no sean texto.

#### Scenario: Dos CLI
- **WHEN** la misma skill está activa para redactar con Codex y para implementar con OpenCode
- **THEN** las dos reciben el mismo texto

#### Scenario: Revisores sin contexto
- **WHEN** una skill está activa para revisar
- **THEN** la reciben el revisor de diseño y el del diff, y no los que leen sin contexto a propósito

#### Scenario: Sin skills
- **WHEN** no hay skills para una función
- **THEN** su encargo es el mismo que si no existieran

#### Scenario: Copia dañada
- **WHEN** no se puede leer la copia de una ejecución
- **THEN** la ejecución se detiene y pide ayuda, en vez de seguir sin ella

### Requirement: Skills propias
The system SHALL permitir crear, editar, importar desde una carpeta y borrar skills propias, disponibles en todos los proyectos.

#### Scenario: Importar una carpeta
- **WHEN** el usuario importa una carpeta con una skill
- **THEN** se copian sus instrucciones y sus documentos, y el original no cambia

#### Scenario: Borrar una skill activa
- **WHEN** el usuario borra una skill propia que un proyecto tiene activa
- **THEN** ese proyecto sigue con su copia hasta que la quite
