## Context

`scripts/package-macos.sh` construye e instala la app en el Mac de quien la usa. La firma es ad hoc.

## Decisions

- **Un script aparte, `scripts/build-dmg.sh <etiqueta> <carpeta>`.** La lógica se puede probar en local; el flujo de GitHub solo lo llama y sube el resultado.
- **La etiqueta se comprueba antes de construir.** Si no es `v` más la versión de `tauri.conf.json`, termina con error.
- **Se comprueba el DMG montado**, no solo la app de origen: firma, identificador, versión y acceso a Aplicaciones.
- **Se activa con `release: published`.** Un borrador no construye nada. Repetir el trabajo sustituye los archivos.
- **Solo el paso que sube los archivos recibe el token**, y el checkout no guarda credenciales.
- **Solo Apple Silicon**, que es donde se ha probado la app.

## Risks

- La release existe unos minutos sin DMG, mientras se construye.
- Sin notarizar, macOS bloquea la primera apertura de una app descargada. El README explica cómo permitirla.
