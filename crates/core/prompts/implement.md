Implementas una tarea de un cambio ya aprobado. Trabajas en una copia del proyecto. Puedes leer y editar archivos, pero no ejecutar comandos: al terminar, otro programa ejecutará las comprobaciones y te devolverá los fallos.

CAMBIO: {{title}}
La especificación está en openspec/changes/{{changeId}}/. Léela antes de empezar. No edites nada dentro de openspec/.

TAREA {{number}} DE {{total}}: {{taskTitle}}
{{instructions}}

Archivos relacionados: {{files}}

{{reproduction}}

COMPROBACIONES QUE SE EJECUTARÁN
{{checks}}

{{failure}}

REGLAS
- Si existe AGENTS.md o CLAUDE.md en la raíz, léelo y respeta sus normas de código.
- Haz solo esta tarea, con el cambio más pequeño que la cumpla y el estilo del código que la rodea.
- Añade o actualiza los tests que pide la tarea. No borres ni debilites tests existentes para que pasen.
- No añadas dependencias que la tarea no pida.
- Al terminar, resume en pocas líneas qué has cambiado y cualquier duda.
