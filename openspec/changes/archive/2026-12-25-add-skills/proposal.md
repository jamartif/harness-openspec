## Why

Muchos usuarios ya tienen skills: guías especializadas, como diseño de interfaz o accesibilidad, instaladas en sus CLI. Hoy los agentes de la app trabajan sin ellas, porque se les quita toda la configuración personal.

## What Changes

- Una pantalla «Skills» en cada proyecto muestra las instaladas en Claude, Codex, Copilot y OpenCode, las del repositorio y las propias.
- El usuario ve el contenido, el origen y lo que ocupa, y activa las que quiera para redactar, implementar o revisar.
- Se pueden crear skills en la app o importar una carpeta.
- En cada petición se puede quitar alguna de las activas.
- La app entrega el texto al agente: la misma skill sirve con las cuatro CLI y no da permisos nuevos.
- Cada ejecución guarda la versión exacta que usó.

Fuera: agentes propios (`add-custom-agents`), sugerir skills, ejecutar sus scripts, descargarlas de internet y las que solo están en la caché de plugins de Codex.

## Impact

`crates/skills` (nuevo), `crates/core` (ejecución y encargos), `src-tauri` (proyecto y comandos) y `ui` (pantalla, petición y resumen). Los proyectos y ejecuciones guardados se leen sin migración.
