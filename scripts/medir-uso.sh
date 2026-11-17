#!/bin/bash
# Mide el uso de procesador y memoria de Zyra mientras está abierta.
#
#   scripts/medir-uso.sh            # 15 s en reposo
#   scripts/medir-uso.sh 30 cobro   # 30 s, con la etiqueta "cobro" (úselo mientras trabaja en la app)
#
# Suma el proceso de la app y los de WebKit que nacieron con ella (la interfaz corre ahí).
# Imprime líneas `USO …`: promedio y pico de CPU (100 % = un núcleo) y memoria residente.
# Sale con error si en reposo el promedio pasa de ZYRA_CPU_REPOSO (por omisión 5 %).
set -euo pipefail
SECS="${1:-15}"; LABEL="${2:-reposo}"; LIMIT="${ZYRA_CPU_REPOSO:-5}"
APP="$(pgrep -f 'target/(debug|release)/rust-pos|Zyra\.app/Contents/MacOS' | head -1 || true)"
[ -n "$APP" ] || { echo "Zyra no está abierta (scripts/dev-eleventa.sh)" >&2; exit 1; }
START="$(ps -o lstart= -p "$APP")"
START_S="$(date -j -f '%a %b %d %T %Y' "$START" +%s)"
pids() {
  echo "$APP"
  # Procesos de WebKit creados después de la app: su contenido, su red y sus gráficos.
  pgrep -f 'com\.apple\.WebKit\.(WebContent|Networking|GPU)' | while read -r pid; do
    born="$(ps -o lstart= -p "$pid" 2>/dev/null || true)"; [ -n "$born" ] || continue
    [ "$(date -j -f '%a %b %d %T %Y' "$born" +%s)" -ge "$START_S" ] && echo "$pid"
  done
}
LIST="$(pids | paste -sd, -)"
SUM=0; PEAK=0; RSS=0
for _ in $(seq "$SECS"); do
  read -r cpu rss <<<"$(ps -o %cpu=,rss= -p "$LIST" | awk '{c+=$1; r+=$2} END {printf "%.1f %d", c, r}')"
  SUM="$(echo "$SUM + $cpu" | bc -l)"; RSS="$rss"
  [ "$(echo "$cpu > $PEAK" | bc -l)" = 1 ] && PEAK="$cpu"
  sleep 1
done
AVG="$(echo "scale=1; $SUM / $SECS" | bc -l)"
echo "USO $LABEL: CPU promedio ${AVG} %, pico ${PEAK} %, memoria $((RSS / 1024)) MB, procesos $(echo "$LIST" | tr ',' '\n' | wc -l | tr -d ' '), ${SECS} s"
if [ "$LABEL" = reposo ] && [ "$(echo "$AVG > $LIMIT" | bc -l)" = 1 ]; then
  echo "USO RESULTADO: FALLÓ (en reposo debe quedar bajo ${LIMIT} %)"; exit 1
fi
echo "USO RESULTADO: OK"
