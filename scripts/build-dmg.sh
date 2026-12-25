#!/usr/bin/env bash
# Construye el DMG de una versión y comprueba la app que lleva dentro.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
CONFIG="$ROOT/src-tauri/tauri.conf.json"
APP_NAME="Harness OpenSpec"

if [ $# -ne 2 ] || [ -z "$1" ] || [ -z "$2" ]; then
  echo "Uso: scripts/build-dmg.sh <etiqueta> <carpeta>" >&2
  echo "Ejemplo: scripts/build-dmg.sh v1.0.0 dist" >&2
  exit 2
fi
TAG="$1"
OUT="$2"

if [ "$(uname -s)" != "Darwin" ]; then
  echo "Error: este script solo funciona en macOS." >&2
  exit 1
fi

VERSION="$(plutil -extract version raw "$CONFIG")"
IDENTIFIER="$(plutil -extract identifier raw "$CONFIG")"
if [ "$TAG" != "v$VERSION" ]; then
  echo "Error: la etiqueta es «${TAG}» y la versión de la app es «${VERSION}»; se esperaba «v${VERSION}»." >&2
  exit 1
fi

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd -P)"
export CARGO_TARGET_DIR="${HARNESS_PACKAGE_TARGET_DIR:-$ROOT/target/package}"
DMG_DIR="$CARGO_TARGET_DIR/release/bundle/dmg"
rm -f "$DMG_DIR/$APP_NAME"_*.dmg

# Con CI=true, Tauri no abre Finder para colocar los iconos de la ventana.
(cd "$ROOT" && CI=true npm run tauri build -- --bundles app,dmg)

shopt -s nullglob
built=("$DMG_DIR/$APP_NAME"_*.dmg)
if [ "${#built[@]}" -ne 1 ]; then
  echo "Error: se esperaba un DMG en $DMG_DIR y hay ${#built[@]}." >&2
  exit 1
fi

MOUNT="$(mktemp -d)"
al_salir() {
  hdiutil detach "$MOUNT" -quiet 2>/dev/null || true
  rmdir "$MOUNT" 2>/dev/null || true
}
trap al_salir EXIT
hdiutil attach "${built[0]}" -readonly -nobrowse -noautoopen -mountpoint "$MOUNT" -quiet

APP="$MOUNT/$APP_NAME.app"
INFO="$APP/Contents/Info.plist"
codesign --verify --deep --strict "$APP"
app_id="$(plutil -extract CFBundleIdentifier raw "$INFO")"
app_version="$(plutil -extract CFBundleShortVersionString raw "$INFO")"
if [ "$app_id" != "$IDENTIFIER" ] || [ "$app_version" != "$VERSION" ]; then
  echo "Error: el DMG lleva «${app_id}» ${app_version}; se esperaba «${IDENTIFIER}» ${VERSION}." >&2
  exit 1
fi
if [ ! -L "$MOUNT/Applications" ]; then
  echo "Error: el DMG no tiene el acceso a Aplicaciones." >&2
  exit 1
fi
arch="$(lipo -archs "$APP/Contents/MacOS/$(plutil -extract CFBundleExecutable raw "$INFO")" | tr ' ' '-')"

NAME="Harness-OpenSpec-$VERSION-$arch.dmg"
cp "${built[0]}" "$OUT/$NAME"
(cd "$OUT" && shasum -a 256 "$NAME" > "$NAME.sha256")
echo "DMG comprobado: $OUT/$NAME"
