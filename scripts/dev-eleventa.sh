#!/bin/bash
# Arranca Zyra en desarrollo sobre los datos de Eleventa, con el importador de la app.
#
#   scripts/dev-eleventa.sh              # copia sin datos personales (R72): la que usan los agentes
#   scripts/dev-eleventa.sh real         # datos tal cual; solo para el dueño, nunca para capturas
#   scripts/dev-eleventa.sh anonima --reset   # vuelve a importar desde cero
#   scripts/dev-eleventa.sh anonima --solo-importar
#
# La base queda en data-private/dev/<modo>/ (fuera de git) y se reutiliza entre arranques.
# La primera vez la app pide crear al dueño: elegir "Empezar de cero" (el catálogo ya está).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=/dev/null
source "$ROOT/scripts/env.sh"

MODE="${1:-anonima}"
FDB="${ELEVENTA_FDB:-$ROOT/data-private/eleventa/PDVDATA.FDB}"
case "$MODE" in
  anonima) FLAGS=(--anonimo); PORT=47831 ;;
  real)    FLAGS=();          PORT=47832 ;;
  *) echo "Modo desconocido: $MODE (use anonima o real)" >&2; exit 1 ;;
esac
DATA="$ROOT/data-private/dev/$MODE"

RESET=0; ONLY_IMPORT=0
for arg in "${@:2}"; do
  case "$arg" in
    --reset) RESET=1 ;;
    --solo-importar) ONLY_IMPORT=1 ;;
    *) echo "Opción desconocida: $arg" >&2; exit 1 ;;
  esac
done

cd "$ROOT/rust-pos"
if [ "$RESET" = 1 ]; then rm -rf "$DATA"; fi
if [ ! -f "$DATA/pos.db" ]; then
  [ -f "$FDB" ] || { echo "No existe el respaldo de Eleventa: $FDB" >&2; exit 1; }
  mkdir -p "$DATA"
  # La salida del importador solo trae avance, conteos y controles: ninguna fila (R72).
  cargo run --locked --release -p pos-import -- eleventa \
    --fdb "$FDB" --to "$DATA/pos.db" --report "$DATA/reporte.txt" ${FLAGS[@]+"${FLAGS[@]}"}
  # Base recién importada: aún no tiene dueño. El recorrido visual lo da de alta y borra la marca.
  : > "$DATA/sin-dueno"
fi
[ "$ONLY_IMPORT" = 1 ] && exit 0

# Registros de la sesión: el núcleo y la sincronización en app.log; los errores de la interfaz
# en ui.log (los escribe el servidor de desarrollo). Los revisa scripts/recorrido-visual.sh.
mkdir -p "$DATA/logs"
: > "$DATA/logs/app.log"; : > "$DATA/logs/ui.log"
POS_DATA_DIR="$DATA" POS_PORT="$PORT" ZYRA_UI_LOG="$DATA/logs/ui.log" pnpm tauri dev 2>&1 | tee "$DATA/logs/app.log"
