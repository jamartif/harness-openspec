## Why

La app empaquetada solo lleva la firma que pone el enlazador: no cubre `Info.plist` ni los recursos, y `codesign --verify` la rechaza. macOS tampoco puede explicar por qué la app pide acceso a Documentos o Escritorio. Además, actualizarla es una receta manual que acumula copias.

## What Changes

- El paquete se firma entero con una firma local (ad hoc).
- Los permisos de carpetas de macOS explican para qué se piden, en español.
- Un script construye, comprueba y sustituye la app, y conserva solo la versión anterior.

Fuera del cambio: firma con Developer ID, notarización, DMG y actualización automática. Hacen falta una cuenta de Apple y la decisión de distribuirla.

## Impact

`src-tauri/tauri.conf.json`, `src-tauri/Info.plist`, `scripts/package-macos.sh` y `README.md`. No cambia el código de la app.
