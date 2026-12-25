## Decisiones

### Firma

`bundle.macOS.signingIdentity: "-"` en `src-tauri/tauri.conf.json`. Es una firma ad hoc: garantiza la integridad del paquete, no quién lo hizo. macOS identifica una app ad hoc por su contenido, así que puede volver a pedir permisos después de cada actualización; el README lo dice.

Se añade también `"hardenedRuntime": false`: sin notarización no aporta nada y puede bloquear la vista web o los procesos hijos.

### Textos de permisos

`src-tauri/Info.plist`, que Tauri combina con el generado. Los agentes son procesos hijos y macOS atribuye sus accesos a la app. Claves y texto:

| Clave | Texto |
|---|---|
| `NSDocumentsFolderUsageDescription` | Harness OpenSpec necesita leer los proyectos y documentos que elijas en la carpeta Documentos. |
| `NSDesktopFolderUsageDescription` | Harness OpenSpec necesita leer los proyectos y documentos que elijas en el Escritorio. |
| `NSDownloadsFolderUsageDescription` | Harness OpenSpec necesita leer los proyectos y documentos que elijas en la carpeta Descargas. |
| `NSRemovableVolumesUsageDescription` | Harness OpenSpec necesita leer los proyectos y documentos que elijas en discos externos. |
| `NSNetworkVolumesUsageDescription` | Harness OpenSpec necesita leer los proyectos y documentos que elijas en discos de red. |

`CFBundleDevelopmentRegion` pasa a `es`.

### `scripts/package-macos.sh [--destino <carpeta>]`

`bash`, `set -euo pipefail`, ejecutable, compatible con el bash 3.2 de macOS. Funciona desde cualquier carpeta. Destino por defecto: `target/release/bundle/macos` en la raíz del repositorio. Una ruta relativa se resuelve desde donde se lanza el script.

1. Argumento desconocido, `--destino` sin valor o carpeta de destino inexistente (salvo la de por defecto, que se crea): mensaje por stderr y código 2, sin construir. `--help` explica el uso.
2. Si `uname -s` no es `Darwin`: error, código 1.
3. Construye en `target/package` (`CARGO_TARGET_DIR`), que nunca es el destino: `npm run tauri build -- --bundles app`. Así un fallo no toca la app instalada.
4. Comprueba el paquete nuevo con `codesign --verify --deep --strict`, y que `CFBundleIdentifier` y `CFBundleShortVersionString` coinciden con `tauri.conf.json` (`plutil -extract … raw`, que también lee JSON).
5. Si la app del destino está abierta, termina con error, código 1, y pide cerrarla. Se mira después de construir, justo antes de sustituir. Se detecta comparando la ruta completa del ejecutable del destino con la salida de `ps -axo comm=`, por igualdad de línea (`grep -Fx`), no por patrón.
6. Copia el paquete con `ditto` a una carpeta temporal dentro del destino (`mktemp -d`), y vuelve a verificar la firma de la copia.
7. Mueve la app actual a `Harness OpenSpec (anterior).app` y la nueva a su sitio. La «anterior» previa se borra solo cuando la nueva ya está colocada: antes se aparta en la carpeta temporal. Si falla la colocación, se restauran las dos. Un `trap` borra la carpeta temporal al salir, siempre después de restaurar; también si una señal interrumpe la sustitución. Si no se puede restaurar, conserva la temporal y dice dónde está.
8. Imprime la ruta final y la versión.

El script solo borra dentro del destino la carpeta temporal que creó, que puede contener la «anterior» previa. No toca los datos de la app.

Para probarlo sin compilar, `HARNESS_PACKAGE_BUILD_CMD`, si está definida, sustituye a la orden de construcción del paso 3 y se ejecuta con `bash -c` desde la raíz con el mismo `CARGO_TARGET_DIR`.

### Pruebas

`scripts/test-package-macos.sh`: monta apps falsas en una carpeta temporal (copia de `/usr/bin/true` o de `/bin/sleep`, firmadas ad hoc), y usa `HARNESS_PACKAGE_BUILD_CMD`. Como `target/package` es compartido, la orden falsa escribe en `$CARGO_TARGET_DIR/release/bundle/macos`; para no pisar el real, el script admite `HARNESS_PACKAGE_TARGET_DIR` en lugar de `target/package`. Cubre los escenarios de la spec. Tarda pocos segundos y corre en la integración continua.
