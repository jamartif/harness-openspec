#!/usr/bin/env bash
# Prueba scripts/package-macos.sh sin compilar la app real.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
SCRIPT="$ROOT/scripts/package-macos.sh"
CONFIG="$ROOT/src-tauri/tauri.conf.json"
CONF_ID="$(plutil -extract identifier raw "$CONFIG")"
CONF_VERSION="$(plutil -extract version raw "$CONFIG")"

FALLOS=0
SLEEP_PID=""
TEST_ROOT=""

limpiar() {
  if [ -n "${SLEEP_PID:-}" ] && kill -0 "$SLEEP_PID" 2>/dev/null; then
    kill "$SLEEP_PID" 2>/dev/null || true
    wait "$SLEEP_PID" 2>/dev/null || true
  fi
  if [ -n "${TEST_ROOT:-}" ] && [ -d "$TEST_ROOT" ]; then
    rm -rf "$TEST_ROOT"
  fi
}
trap limpiar EXIT

pass() {
  printf 'ok - %s\n' "$1"
}

fail() {
  printf 'FALLO - %s\n' "$1" >&2
  FALLOS=$((FALLOS + 1))
}

TEST_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/harness package (pruebas).XXXXXX")"
TEST_ROOT="$(cd "$TEST_ROOT" && pwd -P)"
BUILD_DIR="$TEST_ROOT/target package"
mkdir -p "$BUILD_DIR"
export HARNESS_PACKAGE_TARGET_DIR="$BUILD_DIR"
BUILD_MARKER="$TEST_ROOT/construccion-ejecutada"
FAKE_BUILD="$TEST_ROOT/fake-build.sh"

cat > "$FAKE_BUILD" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
if [ "${FAKE_FAIL:-0}" = 1 ]; then
  echo "fallo de construcción simulado" >&2
  exit 1
fi
OUT_DIR="$CARGO_TARGET_DIR/release/bundle/macos"
APP="$OUT_DIR/Harness OpenSpec.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp /bin/sleep "$APP/Contents/MacOS/Harness OpenSpec"
chmod +x "$APP/Contents/MacOS/Harness OpenSpec"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>es</string>
  <key>CFBundleExecutable</key>
  <string>Harness OpenSpec</string>
  <key>CFBundleIdentifier</key>
  <string>${FAKE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>Harness OpenSpec</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${FAKE_VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${FAKE_VERSION}</string>
</dict>
</plist>
PLIST
printf '%s\n' "${FAKE_MARCA:-inicial}" > "$APP/Contents/Resources/marca.txt"
codesign --force --sign - "$APP"
if [ "${FAKE_BREAK_SIGNATURE:-0}" = 1 ]; then
  printf '%s\n' "alterado tras firmar" >> "$APP/Contents/Resources/marca.txt"
fi
FAKE
chmod +x "$FAKE_BUILD"

reset_fake() {
  export FAKE_VERSION="$CONF_VERSION"
  export FAKE_ID="$CONF_ID"
  export FAKE_FAIL=0
  export FAKE_BREAK_SIGNATURE=0
  export FAKE_MARCA="${1:-inicial}"
  export HARNESS_PACKAGE_BUILD_CMD="/bin/bash '$FAKE_BUILD'"
}

run_package() {
  if OUTPUT="$(cd "$TEST_ROOT" && /bin/bash "$SCRIPT" "$@" 2>&1)"; then
    STATUS=0
  else
    STATUS=$?
  fi
}

check_status() {
  local esperado="$1"
  local descripcion="$2"
  if [ "$STATUS" = "$esperado" ]; then
    pass "$descripcion"
  else
    fail "$descripcion (código $STATUS; se esperaba $esperado). Salida: $OUTPUT"
  fi
}

check_fallo() {
  local descripcion="$1"
  if [ "$STATUS" -ne 0 ]; then
    pass "$descripcion"
  else
    fail "$descripcion (terminó con código 0). Salida: $OUTPUT"
  fi
}

check_salida_contiene() {
  local texto="$1"
  local descripcion="$2"
  case "$OUTPUT" in
    *"$texto"*) pass "$descripcion" ;;
    *) fail "$descripcion (no aparece «${texto}» en: $OUTPUT)" ;;
  esac
}

check_existe() {
  local ruta="$1"
  local descripcion="$2"
  if [ -d "$ruta" ]; then
    pass "$descripcion"
  else
    fail "$descripcion (no existe $ruta)"
  fi
}

check_no_existe() {
  local ruta="$1"
  local descripcion="$2"
  if [ ! -e "$ruta" ]; then
    pass "$descripcion"
  else
    fail "$descripcion (existe $ruta)"
  fi
}

check_marca() {
  local app="$1"
  local esperada="$2"
  local descripcion="$3"
  local marca=""
  if [ -f "$app/Contents/Resources/marca.txt" ]; then
    marca="$(cat "$app/Contents/Resources/marca.txt")"
  fi
  if [ "$marca" = "$esperada" ]; then
    pass "$descripcion"
  else
    fail "$descripcion (marca «${marca}»; se esperaba «${esperada}»)"
  fi
}

check_sin_temporales() {
  local dest="$1"
  local descripcion="$2"
  local sobrantes
  sobrantes="$(find "$dest" -mindepth 1 -maxdepth 1 \
    ! -name 'Harness OpenSpec.app' \
    ! -name 'Harness OpenSpec (anterior).app' \
    -print)"
  if [ -z "$sobrantes" ]; then
    pass "$descripcion"
  else
    fail "$descripcion (quedan: $sobrantes)"
  fi
}

check_sin_construir() {
  local descripcion="$1"
  if [ ! -e "$BUILD_MARKER" ]; then
    pass "$descripcion"
  else
    fail "$descripcion (se ejecutó la construcción)"
  fi
}

# 1. Argumentos inválidos: código 2 y sin construir.
DEST_ARGS="$TEST_ROOT/destino argumentos"
mkdir -p "$DEST_ARGS"
DEST_ARGS="$(cd "$DEST_ARGS" && pwd -P)"
export HARNESS_PACKAGE_BUILD_CMD="touch '$BUILD_MARKER'"
rm -f "$BUILD_MARKER"

run_package --desconocido
check_status 2 "argumento desconocido devuelve 2"
check_sin_construir "argumento desconocido no construye"
check_sin_temporales "$DEST_ARGS" "argumento desconocido: sin temporales"

run_package --destino
check_status 2 "--destino sin valor devuelve 2"
check_sin_construir "--destino sin valor no construye"

run_package --destino "$TEST_ROOT/no existe (nunca)"
check_status 2 "destino inexistente devuelve 2"
check_sin_construir "destino inexistente no construye"

run_package --help
check_status 0 "--help devuelve 0"
check_sin_construir "--help no construye"

# 2. Primera vez, con destino relativo y desde otra carpeta.
DEST1_NAME="destino relativo (primera vez)"
mkdir -p "$TEST_ROOT/$DEST1_NAME"
DEST1="$TEST_ROOT/$DEST1_NAME"
DEST1="$(cd "$DEST1" && pwd -P)"
reset_fake "primera"
run_package --destino "$DEST1_NAME"
check_status 0 "primera vez: instala la app"
check_existe "$DEST1/Harness OpenSpec.app" "primera vez: coloca la app nueva"
check_no_existe "$DEST1/Harness OpenSpec (anterior).app" "primera vez: no queda versión anterior"
check_marca "$DEST1/Harness OpenSpec.app" "primera" "primera vez: el contenido es el nuevo"
check_salida_contiene "$DEST1/Harness OpenSpec.app" "primera vez: imprime la ruta final"
check_salida_contiene "$CONF_VERSION" "primera vez: imprime la versión"
check_sin_temporales "$DEST1" "primera vez: sin carpetas temporales"

# 3. Dos actualizaciones seguidas.
DEST2="$TEST_ROOT/destino actualizaciones (dos)"
mkdir -p "$DEST2"
DEST2="$(cd "$DEST2" && pwd -P)"
reset_fake "uno"
run_package --destino "$DEST2"
check_status 0 "actualización 1: instala «uno»"
check_marca "$DEST2/Harness OpenSpec.app" "uno" "actualización 1: contenido «uno»"
check_no_existe "$DEST2/Harness OpenSpec (anterior).app" "actualización 1: sin anterior"

reset_fake "dos"
run_package --destino "$DEST2"
check_status 0 "actualización 2: instala «dos»"
check_marca "$DEST2/Harness OpenSpec.app" "dos" "actualización 2: contenido «dos»"
check_marca "$DEST2/Harness OpenSpec (anterior).app" "uno" "actualización 2: anterior conserva «uno»"

reset_fake "tres"
run_package --destino "$DEST2"
check_status 0 "actualización 3: instala «tres»"
check_marca "$DEST2/Harness OpenSpec.app" "tres" "actualización 3: contenido «tres»"
check_marca "$DEST2/Harness OpenSpec (anterior).app" "dos" "actualización 3: anterior conserva «dos»"
check_sin_temporales "$DEST2" "actualizaciones: sin carpetas temporales"

# 4. Construcción fallida.
DEST3="$TEST_ROOT/destino construccion (fallida)"
mkdir -p "$DEST3"
DEST3="$(cd "$DEST3" && pwd -P)"
reset_fake "vieja"
run_package --destino "$DEST3"
check_status 0 "construcción fallida: prepara «vieja»"
reset_fake "estable"
run_package --destino "$DEST3"
check_status 0 "construcción fallida: prepara «estable»"
reset_fake "no se instala"
export FAKE_FAIL=1
run_package --destino "$DEST3"
check_fallo "construcción fallida: termina con error"
check_marca "$DEST3/Harness OpenSpec.app" "estable" "construcción fallida: la app actual no cambia"
check_marca "$DEST3/Harness OpenSpec (anterior).app" "vieja" "construcción fallida: la anterior no cambia"
check_sin_temporales "$DEST3" "construcción fallida: sin carpetas temporales"

# 5. Paquete con la firma rota.
DEST4="$TEST_ROOT/destino firma (rota)"
mkdir -p "$DEST4"
DEST4="$(cd "$DEST4" && pwd -P)"
reset_fake "firma buena"
run_package --destino "$DEST4"
check_status 0 "firma rota: prepara la app buena"
reset_fake "firma rota"
export FAKE_BREAK_SIGNATURE=1
run_package --destino "$DEST4"
check_fallo "firma rota: termina con error"
check_marca "$DEST4/Harness OpenSpec.app" "firma buena" "firma rota: la app del destino no cambia"
check_no_existe "$DEST4/Harness OpenSpec (anterior).app" "firma rota: no deja versión anterior"
check_sin_temporales "$DEST4" "firma rota: sin carpetas temporales"

# 6. Identificador o versión que no coinciden.
DEST5="$TEST_ROOT/destino identidad (mala)"
mkdir -p "$DEST5"
DEST5="$(cd "$DEST5" && pwd -P)"
reset_fake "identidad buena"
run_package --destino "$DEST5"
check_status 0 "identidad: prepara la app buena"

reset_fake "id mala"
export FAKE_ID="org.example.otro"
run_package --destino "$DEST5"
check_fallo "identificador distinto: termina con error"
check_salida_contiene "«org.example.otro»" "identificador distinto: el mensaje dice cuál es"
check_marca "$DEST5/Harness OpenSpec.app" "identidad buena" "identificador distinto: la app no cambia"

reset_fake "version mala"
export FAKE_VERSION="9.9.9"
run_package --destino "$DEST5"
check_fallo "versión distinta: termina con error"
check_salida_contiene "«9.9.9»" "versión distinta: el mensaje dice cuál es"
check_marca "$DEST5/Harness OpenSpec.app" "identidad buena" "versión distinta: la app no cambia"
check_no_existe "$DEST5/Harness OpenSpec (anterior).app" "identidad: no deja versión anterior"
check_sin_temporales "$DEST5" "identidad: sin carpetas temporales"

# 7. App abierta.
DEST6="$TEST_ROOT/destino app (abierta)"
mkdir -p "$DEST6"
DEST6="$(cd "$DEST6" && pwd -P)"
reset_fake "version previa"
run_package --destino "$DEST6"
check_status 0 "app abierta: prepara «version previa»"
reset_fake "version abierta"
run_package --destino "$DEST6"
check_status 0 "app abierta: prepara «version abierta»"

EXE="$DEST6/Harness OpenSpec.app/Contents/MacOS/Harness OpenSpec"
"$EXE" 60 &
SLEEP_PID=$!
visible=0
i=0
while [ "$i" -lt 50 ]; do
  if ps -axo comm= | grep -Fx -- "$EXE" >/dev/null 2>&1; then
    visible=1
    break
  fi
  sleep 0.1
  i=$((i + 1))
done
if [ "$visible" = 1 ]; then
  pass "app abierta: el proceso está en marcha"
else
  fail "app abierta: no se pudo lanzar el ejecutable de prueba"
fi

reset_fake "no se instala"
run_package --destino "$DEST6"
check_status 1 "app abierta: termina con error 1"
check_salida_contiene "Ciérrala" "app abierta: pide cerrarla"
check_marca "$DEST6/Harness OpenSpec.app" "version abierta" "app abierta: la app actual no cambia"
check_marca "$DEST6/Harness OpenSpec (anterior).app" "version previa" "app abierta: la anterior no cambia"
check_sin_temporales "$DEST6" "app abierta: sin carpetas temporales"

if [ -n "$SLEEP_PID" ] && kill -0 "$SLEEP_PID" 2>/dev/null; then
  kill "$SLEEP_PID" 2>/dev/null || true
fi
wait "$SLEEP_PID" 2>/dev/null || true
SLEEP_PID=""

# 8. Fallo e interrupción en cada movimiento: el destino queda como estaba.
MV_DIR="$TEST_ROOT/mv falso"
mkdir -p "$MV_DIR"
cat > "$MV_DIR/mv" <<'FAKE'
#!/bin/bash
# Falla o interrumpe el script en el movimiento número MV_EN; después funciona.
n=$(($(cat "$MV_CUENTA") + 1))
echo "$n" > "$MV_CUENTA"
if [ "$n" = "$MV_EN" ]; then
  if [ "$MV_MODO" = falla ]; then
    exit 1
  fi
  /bin/mv "$@"
  kill -TERM "$PPID"
  exit 0
fi
exec /bin/mv "$@"
FAKE
chmod +x "$MV_DIR/mv"
export MV_CUENTA="$TEST_ROOT/mv-cuenta" MV_EN MV_MODO
PATH_ORIGINAL="$PATH"

for caso in "falla 1" "falla 2" "falla 3" "interrumpe 1" "interrumpe 2"; do
  MV_MODO="${caso% *}"
  MV_EN="${caso#* }"
  DEST7="$TEST_ROOT/destino $caso"
  mkdir -p "$DEST7"
  reset_fake "vieja"
  run_package --destino "$DEST7"
  reset_fake "actual"
  run_package --destino "$DEST7"
  check_status 0 "$caso: prepara el destino"
  reset_fake "no se instala"
  echo 0 > "$MV_CUENTA"
  PATH="$MV_DIR:$PATH_ORIGINAL"
  run_package --destino "$DEST7"
  PATH="$PATH_ORIGINAL"
  check_fallo "$caso: termina con error"
  check_marca "$DEST7/Harness OpenSpec.app" "actual" "$caso: conserva la app actual"
  check_marca "$DEST7/Harness OpenSpec (anterior).app" "vieja" "$caso: conserva la anterior"
  check_sin_temporales "$DEST7" "$caso: sin carpetas temporales"
done

# 9. cargo fuera del PATH: se busca en la carpeta de rustup; si no está, se explica.
BIN_DIR="$TEST_ROOT/bin falso"
CASA="$TEST_ROOT/casa"
DEST8="$TEST_ROOT/destino cargo"
mkdir -p "$BIN_DIR" "$CASA/.cargo/bin" "$DEST8"
cat > "$BIN_DIR/npm" <<'FAKE'
#!/bin/bash
cargo && exec /bin/bash "$FAKE_BUILD"
FAKE
printf '#!/bin/bash\nexit 0\n' > "$CASA/.cargo/bin/cargo"
chmod +x "$BIN_DIR/npm" "$CASA/.cargo/bin/cargo"
export FAKE_BUILD
reset_fake "con cargo"
unset HARNESS_PACKAGE_BUILD_CMD
HOME_ORIGINAL="$HOME"
CARGO_HOME_ORIGINAL="${CARGO_HOME:-}"
unset CARGO_HOME
PATH="$BIN_DIR:/usr/bin:/bin:/usr/sbin:/sbin"
HOME="$CASA"
run_package --destino "$DEST8"
check_status 0 "cargo fuera del PATH: lo encuentra en ~/.cargo/bin"
check_marca "$DEST8/Harness OpenSpec.app" "con cargo" "cargo fuera del PATH: instala la app"
HOME="$TEST_ROOT/casa sin cargo"
run_package --destino "$DEST8"
check_status 1 "sin cargo: termina con error 1"
check_salida_contiene "no se encuentra «cargo»" "sin cargo: explica qué falta"
HOME="$HOME_ORIGINAL"
PATH="$PATH_ORIGINAL"
if [ -n "$CARGO_HOME_ORIGINAL" ]; then
  export CARGO_HOME="$CARGO_HOME_ORIGINAL"
fi

# 10. build-dmg.sh rechaza una etiqueta que no es la versión de la app, sin construir.
if salida_dmg="$("$(dirname "$0")/build-dmg.sh" "v0.0.0-otra" "$TEST_ROOT/dmg" 2>&1)"; then
  echo "FALLO: build-dmg.sh acepta una etiqueta distinta de la versión" >&2
  FALLOS=$((FALLOS + 1))
elif [[ "$salida_dmg" != *"la etiqueta es «v0.0.0-otra»"* ]] || [ -e "$TEST_ROOT/dmg" ]; then
  echo "FALLO: build-dmg.sh no explica la etiqueta o empieza a construir: $salida_dmg" >&2
  FALLOS=$((FALLOS + 1))
fi

if [ "$FALLOS" -ne 0 ]; then
  echo "Han fallado $FALLOS comprobación(es)." >&2
  exit 1
fi
echo "Todas las pruebas de empaquetado han pasado."
