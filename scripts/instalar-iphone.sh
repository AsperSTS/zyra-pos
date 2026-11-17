#!/bin/bash
# Compila Zyra para iPhone en versión de LANZAMIENTO y la instala en el teléfono conectado.
#
#   scripts/instalar-iphone.sh                 # compila e instala en el iPhone conectado
#   scripts/instalar-iphone.sh "iPhone de X"   # elige el teléfono por nombre
#   scripts/instalar-iphone.sh --solo-compilar # deja el .ipa listo sin teléfono
#
# La versión de `pnpm tauri ios dev` NO sirve fuera del escritorio: carga la interfaz desde
# la Mac y, sin ella, muestra «grant local network permissions… Settings > Privacy». Esta
# lleva la interfaz dentro y está optimizada: es la que se usa para juzgar la velocidad.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=/dev/null
source "$ROOT/scripts/env.sh"
cd "$ROOT/rust-pos"

TARGET="${1:-}"
pnpm tauri ios build --export-method debugging
IPA="$(find src-tauri/gen/apple/build -name '*.ipa' -newer package.json -print0 | xargs -0 ls -t | head -1)"
[ -n "$IPA" ] || { echo "No se generó el .ipa" >&2; exit 1; }
echo "IPHONE ipa: $IPA ($(du -h "$IPA" | cut -f1))"
[ "$TARGET" = "--solo-compilar" ] && exit 0

if [ -z "$TARGET" ]; then
  # Identificador del primer iPhone físico conectado (los simulados no cuentan).
  TARGET="$(xcrun devicectl list devices 2>/dev/null | grep -v simulated | grep -E 'connected|available' \
    | grep -oE '[0-9A-F]{8}-[0-9A-F]{16}' | head -1 || true)"
fi
[ -n "$TARGET" ] || { echo "No hay un iPhone conectado. El .ipa quedó en: $IPA" >&2; exit 1; }
xcrun devicectl device install app --device "$TARGET" "$IPA"
echo "IPHONE RESULTADO: instalada. Ábrela desde el teléfono; al primer uso pedirá permiso de red local."
