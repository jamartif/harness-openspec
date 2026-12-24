## Why

La ventana funciona, pero cuesta entenderla. Todo ocurre en una sola columna larga: para aprobar una propuesta hay que bajar por el diagnóstico, las tareas, documentos en Markdown sin formato y la revisión hasta encontrar el botón. Todas las ejecuciones se titulan «Ejecución», nada distingue lo que espera al usuario de lo que está trabajando, y si la app está detrás de otra ventana no hay forma de saber que hace falta una decisión.

## What Changes

- Cada ejecución se abre con su título, una vía con los pasos y las dos decisiones del usuario, un resumen breve y pestañas para el detalle.
- La decisión pendiente está siempre a la vista en una barra inferior, con sus avisos.
- Un color, y solo uno, significa «te toca a ti»: en la vía, en la barra, en la lista y en la barra lateral.
- El resumen se lee en lenguaje llano. El redactor escribe dos textos breves nuevos, por qué y qué se va a hacer; los documentos se ven con formato.
- Al aprobar el arreglo de un bug se ve primero la prueba: qué fallaba antes y que ahora pasa.
- La barra lateral muestra las ejecuciones de todos los proyectos. La pantalla del proyecto se centra en la petición y agrupa las ejecuciones en «Te esperan», «En marcha», «En pausa» y «Terminadas». La configuración tiene su propia pantalla.
- El icono del Dock muestra cuántas ejecuciones esperan al usuario y llama su atención cuando aparece una nueva.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `run-window`: resumen, vía, barra de decisión, documentos con formato y aviso fuera de la ventana.
- `projects`: ejecuciones de todos los proyectos a la vista y configuración en su propia pantalla.
- `change-run`: resumen en lenguaje llano dentro de la propuesta.

## Impact

- `crates/core`: un campo nuevo en el borrador y en el cambio guardado, y las dos plantillas de redacción. Las ejecuciones guardadas se siguen leyendo.
- `src-tauri`: `list_runs` devuelve las de todos los proyectos; número en el Dock; tamaño y barra de título de la ventana.
- `ui`: todos los componentes visuales. Los contratos con el motor para decidir, pausar, reintentar y descartar no cambian.
- Sin dependencias nuevas.
