#!/bin/bash
# Flujo programado sobre los datos de Eleventa: importa, mide las consultas de cada pantalla y
# ejecuta un día de trabajo comprobando que la caja cuadra. Solo imprime conteos, totales y
# tiempos (R72). Sale con error si algo falla o no cuadra.
#
#   scripts/probar-eleventa.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=/dev/null
source "$ROOT/scripts/env.sh"
export ELEVENTA_FDB="${ELEVENTA_FDB:-$ROOT/data-private/eleventa/PDVDATA.FDB}"
[ -f "$ELEVENTA_FDB" ] || { echo "No existe el respaldo de Eleventa: $ELEVENTA_FDB" >&2; exit 1; }
cd "$ROOT/rust-pos"
OUT="$(cargo test --locked --release -p pos-import --test flujo_eleventa -- --ignored --nocapture 2>&1)" || {
  echo "$OUT" | grep -E "^FLUJO|panicked|assertion|left:|right:|error" || echo "$OUT" | tail -30
  echo "FLUJO RESULTADO: FALLÓ"
  exit 1
}
echo "$OUT" | grep -E "^FLUJO"
echo "FLUJO RESULTADO: OK"
