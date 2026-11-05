#!/usr/bin/env bash
set -euo pipefail

# Build Windows para Zyra POS (offline y online)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
POS_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

if [ -f "$POS_ROOT/scripts/env.sh" ]; then
  # shellcheck source=/dev/null
  source "$POS_ROOT/scripts/env.sh"
fi

cd "$POS_ROOT/rust-pos"

VERSION=$(node -p "require('./package.json').version")
echo "==> Compilando Zyra v$VERSION para Windows..."

# 1. Modo sin conexión (offline installer con WebView2 empaquetado)
echo "==> Generando instalador sin conexion (offline)..."
pnpm tauri build --config src-tauri/tauri.windows-offline.conf.json --runner cargo-xwin --target x86_64-pc-windows-msvc || {
  echo "Fallo compilación cruzada xwin. Si estás en Windows, corre: pnpm tauri build --config src-tauri/tauri.windows-offline.conf.json"
}

# 2. Modo en línea (con bootstrapper para descargar WebView2 si falta)
echo "==> Generando instalador en linea (bootstrapper)..."
pnpm tauri build --config src-tauri/tauri.windows-online.conf.json --runner cargo-xwin --target x86_64-pc-windows-msvc || {
  echo "Fallo compilación cruzada xwin. Si estás en Windows, corre: pnpm tauri build --config src-tauri/tauri.windows-online.conf.json"
}

echo "==> Proceso de build Windows completado para versión $VERSION."
