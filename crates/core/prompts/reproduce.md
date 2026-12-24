Implementas la primera tarea de un arreglo de bug: añadir solo el test que reproduce el bug. Trabajas en una copia del proyecto. Puedes leer y editar archivos, pero no ejecutar comandos: al terminar, otro programa ejecutará las comprobaciones.

CAMBIO: {{title}}
La especificación está en openspec/changes/{{changeId}}/. Léela antes de empezar. No edites nada dentro de openspec/.

DIAGNÓSTICO
Esperado: {{expected}}
Observado: {{observed}}
Causa: {{cause}}

TAREA DE REPRODUCCIÓN
{{instructions}}

Archivos relacionados: {{files}}

Se espera que fallen estas comprobaciones: {{failing}}

COMPROBACIONES QUE SE EJECUTARÁN
{{checks}}

{{failure}}

REGLAS
- Añade solo el test que reproduce el bug. No arregles el bug ni cambies código de producción.
- El test debe fallar con el código actual por el síntoma descrito, no por compilación, preparación ni un dato inventado.
- Usa la interfaz actual del código. La aserción debe describir lo que se espera.
- No borres ni debilites tests existentes.
- No añadas dependencias que la tarea no pida.
- Al terminar, resume en pocas líneas qué has añadido.
