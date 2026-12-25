#!/usr/bin/env bash
# Construye la app de macOS, comprueba el paquete y lo instala en el destino,
# conservando únicamente la versión anterior.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
CONFIG="$ROOT/src-tauri/tauri.conf.json"
APP_NAME="Harness OpenSpec"
CURRENT_APP_NAME="$APP_NAME.app"
PREVIOUS_APP_NAME="$APP_NAME (anterior).app"

mostrar_uso() {
  cat <<'EOF'
Uso: scripts/package-macos.sh [--destino <carpeta>]

Construye Harness OpenSpec.app, comprueba su firma, el identificador y la
versión, y la instala en <carpeta>. Si ya había una app, la conserva como
«Harness OpenSpec (anterior).app».

  --destino <carpeta>  Carpeta donde instalar la app. Por defecto,
                       target/release/bundle/macos en la raíz del repositorio.
  --help               Muestra esta ayuda.
EOF
}

error_uso() {
  echo "Error: $1" >&2
  echo "Prueba con --help para ver el uso." >&2
  exit 2
}

DEST_ARG=""
DEST_SET=0
while [ $# -gt 0 ]; do
  case "$1" in
    --help|-h)
      mostrar_uso
      exit 0
      ;;
    --destino)
      if [ $# -lt 2 ] || [ -z "$2" ]; then
        error_uso "falta la carpeta después de --destino"
      fi
      DEST_ARG="$2"
      DEST_SET=1
      shift 2
      ;;
    --destino=*)
      DEST_ARG="${1#--destino=}"
      if [ -z "$DEST_ARG" ]; then
        error_uso "falta la carpeta después de --destino"
      fi
      DEST_SET=1
      shift
      ;;
    *)
      error_uso "argumento desconocido: $1"
      ;;
  esac
done

if [ "$DEST_SET" = 1 ]; then
  if [ ! -d "$DEST_ARG" ]; then
    error_uso "la carpeta de destino no existe: $DEST_ARG"
  fi
  DEST="$(cd "$DEST_ARG" && pwd -P)"
else
  DEST="$ROOT/target/release/bundle/macos"
  if ! mkdir -p "$DEST"; then
    error_uso "no se pudo crear la carpeta de destino: $DEST"
  fi
  DEST="$(cd "$DEST" && pwd -P)"
fi

if [ "$(uname -s)" != "Darwin" ]; then
  echo "Error: este script solo funciona en macOS." >&2
  exit 1
fi

if [ -n "${HARNESS_PACKAGE_TARGET_DIR:-}" ]; then
  case "$HARNESS_PACKAGE_TARGET_DIR" in
    /*) BUILD_DIR="$HARNESS_PACKAGE_TARGET_DIR" ;;
    *) BUILD_DIR="$PWD/$HARNESS_PACKAGE_TARGET_DIR" ;;
  esac
else
  BUILD_DIR="$ROOT/target/package"
fi
export CARGO_TARGET_DIR="$BUILD_DIR"

if ! expected_id="$(plutil -extract identifier raw "$CONFIG")"; then
  echo "Error: no se pudo leer el identificador de $CONFIG." >&2
  exit 1
fi
if ! expected_version="$(plutil -extract version raw "$CONFIG")"; then
  echo "Error: no se pudo leer la versión de $CONFIG." >&2
  exit 1
fi

echo "Construyendo $APP_NAME..."
if [ "${HARNESS_PACKAGE_BUILD_CMD+x}" = x ]; then
  if ! (cd "$ROOT" && bash -c "$HARNESS_PACKAGE_BUILD_CMD"); then
    echo "Error: falló la construcción de la app." >&2
    exit 1
  fi
else
  # rustup no siempre añade su carpeta al PATH de la terminal.
  if ! command -v cargo >/dev/null 2>&1; then
    PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
    export PATH
  fi
  for orden in cargo npm; do
    if ! command -v "$orden" >/dev/null 2>&1; then
      echo "Error: no se encuentra «${orden}». Instálalo o añádelo al PATH (requisitos en README.md)." >&2
      exit 1
    fi
  done
  if ! (cd "$ROOT" && npm run tauri build -- --bundles app); then
    echo "Error: falló la construcción de la app." >&2
    exit 1
  fi
fi

NEW_APP="$BUILD_DIR/release/bundle/macos/$CURRENT_APP_NAME"
if [ ! -d "$NEW_APP" ]; then
  echo "Error: no se encontró el paquete construido en $NEW_APP." >&2
  exit 1
fi

verificar_paquete() {
  local app="$1"
  local info="$app/Contents/Info.plist"
  local app_id app_version
  if ! codesign --verify --deep --strict "$app"; then
    echo "Error: la firma del paquete no es válida: $app" >&2
    return 1
  fi
  if [ ! -f "$info" ]; then
    echo "Error: el paquete no tiene Info.plist: $info" >&2
    return 1
  fi
  app_id="$(plutil -extract CFBundleIdentifier raw "$info" 2>/dev/null || true)"
  app_version="$(plutil -extract CFBundleShortVersionString raw "$info" 2>/dev/null || true)"
  if [ "$app_id" != "$expected_id" ] || [ "$app_version" != "$expected_version" ]; then
    echo "Error: el paquete tiene identificador «${app_id}» y versión «${app_version}»; se esperaban «${expected_id}» y «${expected_version}»." >&2
    return 1
  fi
  return 0
}

if ! verificar_paquete "$NEW_APP"; then
  exit 1
fi

CURRENT_APP="$DEST/$CURRENT_APP_NAME"
PREVIOUS_APP="$DEST/$PREVIOUS_APP_NAME"

if [ -d "$CURRENT_APP" ]; then
  exe_name="$(plutil -extract CFBundleExecutable raw "$CURRENT_APP/Contents/Info.plist" 2>/dev/null || true)"
  if [ -n "$exe_name" ]; then
    exe_path="$CURRENT_APP/Contents/MacOS/$exe_name"
    if ps -axo comm= | grep -Fx -- "$exe_path" >/dev/null; then
      echo "Error: la aplicación está abierta ($exe_path). Ciérrala y vuelve a intentarlo." >&2
      exit 1
    fi
  fi
fi

TMP_DIR=""
SAVED_PREVIOUS=""
sustituyendo=0

# Deja el destino como estaba. Mira los archivos y no un registro de pasos: así
# sirve también si una señal interrumpe el script entre dos movimientos.
restaurar() {
  if [ ! -e "$CURRENT_APP" ] && [ "$habia_actual" = 1 ]; then
    mv "$PREVIOUS_APP" "$CURRENT_APP" || return 1
  fi
  if [ -e "$SAVED_PREVIOUS" ] && [ ! -e "$PREVIOUS_APP" ]; then
    mv "$SAVED_PREVIOUS" "$PREVIOUS_APP" || return 1
  fi
}

al_salir() {
  if [ -z "$TMP_DIR" ] || [ ! -d "$TMP_DIR" ]; then
    return
  fi
  if [ "$sustituyendo" = 1 ] && [ -d "$COPIED_APP" ] && ! restaurar; then
    echo "Error: no se pudo restaurar el destino. Revisa $DEST y $TMP_DIR." >&2
    return
  fi
  rm -rf "$TMP_DIR"
}
trap al_salir EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

if ! TMP_DIR="$(mktemp -d "$DEST/.harness-package.XXXXXX")"; then
  echo "Error: no se pudo crear la carpeta temporal en $DEST." >&2
  exit 1
fi

COPIED_APP="$TMP_DIR/$CURRENT_APP_NAME"
if ! ditto "$NEW_APP" "$COPIED_APP"; then
  echo "Error: no se pudo copiar el paquete a la carpeta temporal." >&2
  exit 1
fi

if ! verificar_paquete "$COPIED_APP"; then
  exit 1
fi

SAVED_PREVIOUS="$TMP_DIR/$PREVIOUS_APP_NAME"
habia_actual=0
if [ -e "$CURRENT_APP" ]; then
  habia_actual=1
fi
sustituyendo=1

if [ "$habia_actual" = 1 ]; then
  if [ -e "$PREVIOUS_APP" ] && ! mv "$PREVIOUS_APP" "$SAVED_PREVIOUS"; then
    echo "Error: no se pudo apartar la versión anterior." >&2
    exit 1
  fi
  if ! mv "$CURRENT_APP" "$PREVIOUS_APP"; then
    echo "Error: no se pudo apartar la app actual." >&2
    exit 1
  fi
fi

# A partir de aquí la copia ya no está en la carpeta temporal y no se restaura.
if ! mv "$COPIED_APP" "$CURRENT_APP"; then
  echo "Error: no se pudo colocar la nueva versión." >&2
  exit 1
fi

echo "Aplicación instalada en $CURRENT_APP"
echo "Versión: $expected_version"
