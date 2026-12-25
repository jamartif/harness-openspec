## Why

La guía de prueba de las correcciones, `prueba-correcciones.md`, tiene erratas: faltan las tildes en «Guía», «página» y «cómo» (líneas 1 y 3), y la lista de pasos salta del paso 1 al paso 3 sin incluir el paso 2, que debe consistir en elegir el proyecto (línea 6). La revisión de la pull request #28 pide corregir exactamente esos dos puntos y nada más.

## What Changes

En `prueba-correcciones.md`, que hoy es texto plano sin encabezado Markdown ni negritas, con el título en la primera línea y los pasos en las líneas 5 y 6:

- Se cambia el título «Guia de prueba» por «Guía de prueba».
- Se cambia «Esta pagina explica como probar las correcciones.» por «Esta página explica cómo probar las correcciones.».
- Se añade, entre «Paso 1: abrir la app.» y «Paso 3: crear una petición.», la línea «Paso 2: elegir el proyecto.» en texto normal, sin negrita ni formato adicional.

El resto del archivo («Paso 1: abrir la app.», «Paso 3: crear una petición.», líneas en blanco y cualquier formato existente, como encabezado o negrita, si lo hubiera) se conserva tal cual. No se exige eliminar formato en negrita. No se toca ningún otro archivo ni código de la aplicación.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

Ninguna. El cambio solo afecta a un documento de prueba del repositorio y no altera el comportamiento de ninguna capacidad.

## Impact

Afecta únicamente al documento `prueba-correcciones.md` en la raíz del repositorio. No hay impacto en código, pruebas, dependencias ni en la aplicación.