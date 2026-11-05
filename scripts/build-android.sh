#!/usr/bin/env bash
set -euo pipefail

# Script de compilación de Zyra POS para Android (Samsung A35 / A55)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
POS_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

if [ -f "$POS_ROOT/scripts/env.sh" ]; then
  # shellcheck source=/dev/null
  source "$POS_ROOT/scripts/env.sh"
fi

echo "==> Verificando SDK y NDK de Android..."
if [ -z "${ANDROID_HOME:-}" ] || [ ! -d "$ANDROID_HOME" ]; then
  echo "Error: ANDROID_HOME no está configurado o no existe: ${ANDROID_HOME:-}"
  exit 1
fi

if [ -z "${NDK_HOME:-}" ] || [ ! -d "$NDK_HOME" ]; then
  echo "Error: NDK_HOME no está configurado o no existe: ${NDK_HOME:-}"
  exit 1
fi

echo "ANDROID_HOME: $ANDROID_HOME"
echo "NDK_HOME:     $NDK_HOME"

cd "$POS_ROOT/rust-pos"

# 1. Asegurar targets de Rust para Android
echo "==> Comprobando targets de rustup..."
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android || true

# 2. Inicializar proyecto Android si no existe
if [ ! -d "src-tauri/gen/android" ]; then
  echo "==> Inicializando proyecto Android de Tauri..."
  pnpm tauri android init
fi

# 3. Compilar APK para arquitectura aarch64 (ARM64 para A35 y A55)
echo "==> Compilando APK Android (aarch64)..."
pnpm tauri android build --apk --target aarch64

APK_PATH="src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk"
echo "==> Compilación exitosa."
echo "Para instalar en el dispositivo conectado:"
echo "  adb install -r $APK_PATH"
