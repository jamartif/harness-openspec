## Why

Para instalar la app hay que clonar el repositorio y construirla. Al publicar una versión en GitHub debe quedar un DMG listo para descargar.

## What Changes

- Al publicar una release, GitHub Actions construye el DMG, lo comprueba y lo adjunta con su SHA-256.
- La etiqueta debe coincidir con la versión de la app: `v1.0.0` para la 1.0.0.
- La app pasa a la versión 1.0.0.

No incluye firma con Developer ID, notarización, versión para Intel ni actualizaciones automáticas.

## Capabilities

### New Capabilities

Ninguna.

### Modified Capabilities

- `packaging`: DMG al publicar una versión.

## Impact

- `.github/workflows/release.yml` y `scripts/build-dmg.sh`, nuevos.
- Versión 1.0.0 en los manifiestos de Rust, Tauri y la interfaz.
- `scripts/test-package-macos.sh`, `README.md` y `docs/PLAN.md`.
