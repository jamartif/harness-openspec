## Why

Las decisiones de un proyecto suelen estar en documentos que el agente no lee: contratos, normas, análisis. Hoy la propuesta se redacta solo con el código y las specs, y quien decide no sabe si contradice algo ya escrito.

## What Changes

- Cada proyecto puede tener carpetas de documentos, dentro o fuera del repositorio. Se leen Markdown, texto, PDF con texto y DOCX; los originales no se tocan.
- Antes de redactar, la app busca en ellas los fragmentos relacionados con la petición y se los da a quien redacta.
- La propuesta dice en qué fragmentos se apoya, y se pueden leer desde el resumen. Si un documento contradice al código o a las specs, se muestra antes de aprobar.
- Los documentos que no se pueden leer, como un PDF escaneado, se señalan.

Fuera de alcance: *embeddings*, OCR, otros formatos y dar los documentos a quien implementa o revisa. La propuesta debe bastarles.

## Capabilities

### New Capabilities

- `knowledge`: leer, buscar y citar los documentos de un proyecto.

### Modified Capabilities

- `projects`: carpetas de documentos en la configuración.
- `change-run`: fuentes y contradicciones de la propuesta.

## Impact

- `crates/knowledge` (nuevo): lectura, fragmentos y búsqueda.
- `crates/core`: redacción, esquema del borrador y datos de la ejecución.
- `src-tauri`: configuración y comprobación de los documentos.
- `ui`: configuración del proyecto y resumen de la propuesta.
