#!/usr/bin/env bash
# Instala las herramientas con las que desarrollamos este repositorio:
# OpenSpec y el plugin EGM para Claude Code, en versiones fijadas.
set -euo pipefail

OPENSPEC_VERSION=2.4.2
EGM_COMMIT=b60338cdfbccfd2783ada25473513f3b2a20ac5f
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
EGM_DIR="${EGM_DIR:-$HOME/.local/share/harness-openspec/egm}"
export OPENSPEC_TELEMETRY=0

if [ "$(openspec --version 2>/dev/null || true)" != "$OPENSPEC_VERSION" ]; then
  npm install -g --ignore-scripts "@fission-ai/openspec@$OPENSPEC_VERSION"
fi

if [ ! -d "$EGM_DIR/.git" ]; then
  mkdir -p "$(dirname "$EGM_DIR")"
  git clone -q https://github.com/google/elephant-goldfish-model "$EGM_DIR"
fi
if [ "$(git -C "$EGM_DIR" rev-parse HEAD)" != "$EGM_COMMIT" ]; then
  git -C "$EGM_DIR" fetch -q origin "$EGM_COMMIT"
  git -C "$EGM_DIR" checkout -q "$EGM_COMMIT" # falla si hay cambios locales en conflicto
fi
if git -C "$EGM_DIR" apply --check "$ROOT/patches/egm-openspec-2.patch" 2>/dev/null; then
  git -C "$EGM_DIR" apply "$ROOT/patches/egm-openspec-2.patch"
elif ! git -C "$EGM_DIR" apply --reverse --check "$ROOT/patches/egm-openspec-2.patch" 2>/dev/null; then
  echo "El parche de EGM no encaja en $EGM_DIR; revísalo a mano." >&2
  exit 1
fi

cd "$ROOT"
claude plugin marketplace list | grep -qE '❯ egm$' || claude plugin marketplace add "$EGM_DIR"
claude plugin install egm@egm --scope local
echo "Listo: OpenSpec $(openspec --version), EGM ${EGM_COMMIT:0:7} con parche."
