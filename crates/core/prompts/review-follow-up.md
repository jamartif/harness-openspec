ESTA ES UNA NUEVA RONDA
Ya se revisó entera la versión anterior de esta propuesta. En anteriores.md están los hallazgos de esa revisión y en cambios.diff, lo que ha cambiado desde entonces.
1. Lee primero anteriores.md, cambios.diff y la propuesta actual (proposal.md, design.md, tasks.md y specs/).
2. En previous, di de cada hallazgo anterior, por su número, si la versión actual lo resuelve (resolved) y en qué te basas (note, una frase). No los repitas en findings: la app conserva los que sigan abiertos. Solo si uno que no bloqueaba debe bloquear ahora, inclúyelo en findings como bloqueante y explica por qué.
3. Aplica las comprobaciones de arriba a lo que ha cambiado y a lo que esos cambios afectan: qué pasa en cada pantalla, dato guardado o llamada que dependía del comportamiento anterior, también con acciones seguidas y respuestas que llegan tarde.
4. No vuelvas a contrastar con el código lo que no ha cambiado, salvo que un cambio lo ponga en duda. En codigo/ busca con Grep y lee solo las partes que necesites, no los archivos enteros.
5. Antes de responder, recorre de principio a fin cada flujo que la propuesta cambia, no solo lo que cambió en esta ronda: para cada dato que antes era fijo o inmediato y ahora puede variar, faltar o tardar, busca en codigo/ todos los sitios que lo usan y comprueba qué queda en pantalla y qué se guarda. La revisión anterior pudo pasar algo por alto.
Un bloqueante en una parte que no ha cambiado sigue siendo un bloqueante: si lo ves, inclúyelo.
