#!/bin/bash
# Recorrido visual automático de Zyra (macOS) sobre los datos de Eleventa.
#
# Con la app abierta por scripts/dev-eleventa.sh, entra con el PIN de desarrollo, pasa por
# cada pantalla en tema claro y en oscuro, guarda una captura de cada una y al final revisa
# los registros del núcleo y de la interfaz. Imprime un resumen corto; las capturas quedan en
# data-private/dev/<modo>/capturas/ (fuera de git) para verlas solo si algo llama la atención.
#
#   scripts/recorrido-visual.sh [anonima|real] [claro|oscuro|ambos] [escritorio|movil|todo]
#
# "movil" repite el recorrido con la ventana al tamaño de un Galaxy A35/A55 (384x832), un
# iPhone 15 (393x852) y el mínimo (360x800). Comprueba la disposición; no los gestos táctiles.
#
# Requisitos: permiso de Accesibilidad para la terminal y el dueño de desarrollo ya creado
# (PIN en ZYRA_DEV_PIN, por omisión 4827). Las coordenadas valen para la ventana de 1366×768.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MODE="${1:-anonima}"; THEMES="${2:-ambos}"; PIN="${ZYRA_DEV_PIN:-4827}"
DATA="$ROOT/data-private/dev/$MODE"; SHOTS="$DATA/capturas"; mkdir -p "$SHOTS"

PID="$(pgrep -f target/debug/rust-pos | head -1 || true)"
[ -n "$PID" ] || { echo "RECORRIDO: la app no está abierta. Corra antes scripts/dev-eleventa.sh $MODE" >&2; exit 1; }

se() { osascript -e "tell application \"System Events\" to tell (first process whose unix id is $PID)" -e "$1" -e "end tell"; }
front() { se "set frontmost to true" >/dev/null; sleep 0.3; }
click() { front; se "set p to position of window \"Zyra\"
click at {(item 1 of p) + $1, (item 2 of p) + $2}" >/dev/null; sleep "${3:-1.2}"; }
keys() { front; osascript -e "tell application \"System Events\" to keystroke \"$1\"" >/dev/null; sleep 0.4; }
down() { front; osascript -e 'tell application "System Events" to key code 125' >/dev/null; sleep 0.2; }
up() { front; osascript -e 'tell application "System Events" to key code 126' >/dev/null; sleep 0.2; }
enter() { front; osascript -e 'tell application "System Events" to key code 36' >/dev/null; sleep "${1:-1}"; }
window_id() {
  swift - "$PID" <<'SWIFT'
import CoreGraphics
import Foundation
let pid = Int32(CommandLine.arguments[1])!
let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]
for w in list {
    if let p = w[kCGWindowOwnerPID as String] as? Int32, p == pid,
       let n = w[kCGWindowName as String] as? String, n == "Zyra" {
        print(w[kCGWindowNumber as String] as! Int)
        break
    }
}
SWIFT
}
WID="$(window_id)"
shot() { screencapture -x -o -l "$WID" "$SHOTS/$1.png" && sips -Z 1366 "$SHOTS/$1.png" >/dev/null; }

se "set size of window \"Zyra\" to {1366, 768}" >/dev/null; sleep 1
# Si pide PIN, entra; si ya hay sesión, las teclas caen en el buscador y Escape lo limpia.
keys "$PIN"; enter 3

# Pantallas del menú lateral: nombre y altura del botón.
SCREENS=("panel:130" "vender:178" "inventario:226" "pedidos:274" "promociones:322" "clientes:370" "caja:418" "reportes:466" "ajustes:514")
tour() {
  local theme="$1" x_theme="$2"
  # Ajustes recuerda la última sección: se vuelve a General, donde está el tema.
  click 77 514 2; click 295 157 1; click "$x_theme" 465 1
  for entry in "${SCREENS[@]}"; do
    click 77 "${entry##*:}" 2.5
    shot "$theme-${entry%%:*}"
    # Panel y Reportes se capturan también en el mes más reciente con ventas: la historia
    # importada no llega al mes en curso y "Hoy" sale vacío.
    case "${entry%%:*}" in
      panel|reportes)
        click 940 104 0.8; down; down; enter 3
        shot "$theme-${entry%%:*}-ultimo-mes"
        click 940 104 0.8; up; up; enter 1 ;;
    esac
  done
}
# Teléfonos: tamaño de pantalla en puntos (ancho x alto). La ventana suma 28 de barra de título.
# Galaxy A35 y A55 comparten 384x832; iPhone 15 es 393x852; 360x800 es el mínimo soportado.
PHONES=("a35-a55:384:832" "iphone15:393:852" "minimo:360:800")
# Recorre las pantallas del teléfono con el tema que esté puesto: las cuatro de la barra
# inferior y las cinco de "Más" (de abajo hacia arriba: ajustes, reportes, promociones, ...).
phone_tour() {
  local theme="$1"
  for phone in "${PHONES[@]}"; do
    IFS=: read -r name w h <<<"$phone"
    local wh=$((h + 28)) bar_y=$((h + 28 - 28)) col=$((w / 5))
    se "set size of window \"Zyra\" to {$w, $wh}" >/dev/null; sleep 1.2
    local i=0
    for screen in inventario clientes caja vender; do
      click $((col * i + col / 2)) "$bar_y" 2.2
      shot "movil-$name-$theme-$screen"
      i=$((i + 1))
    done
    i=0
    for screen in ajustes reportes promociones pedidos panel; do
      click $((col * 4 + col / 2)) "$bar_y" 0.8
      click $((w / 2)) $((wh - 56 - 8 - 24 - 48 * i)) 2.2
      shot "movil-$name-$theme-$screen"
      i=$((i + 1))
    done
  done
  se "set size of window \"Zyra\" to {1366, 768}" >/dev/null; sleep 1
}

SURFACE="${3:-escritorio}"
run_theme() {
  local theme="$1" x="$2"
  if [ "$SURFACE" != movil ]; then tour "$theme" "$x"; else
    click 77 514 2; click 295 157 1; click "$x" 465 1
  fi
  if [ "$SURFACE" != escritorio ]; then phone_tour "$theme"; fi
}
case "$THEMES" in
  claro) run_theme claro 303 ;;
  oscuro) run_theme oscuro 400 ;;
  *) run_theme oscuro 400; run_theme claro 303 ;;
esac

COUNT="$(find "$SHOTS" -name '*.png' -newer "$0" -o -name '*.png' -mmin -10 | wc -l | tr -d ' ')"
APP_ERR="$(grep -ciE 'panicked|error|no such|constraint' "$DATA/logs/app.log" 2>/dev/null || true)"
UI_ERR="$(grep -c . "$DATA/logs/ui.log" 2>/dev/null || true)"
echo "RECORRIDO capturas: $COUNT en $SHOTS"
echo "RECORRIDO registro del núcleo: ${APP_ERR:-0} líneas con error"
echo "RECORRIDO registro de la interfaz: ${UI_ERR:-0} errores"
# Los mensajes de error son del código, no datos de la tienda; se muestran recortados.
grep -iE 'panicked|error|no such|constraint' "$DATA/logs/app.log" 2>/dev/null | cut -c1-160 | sort | uniq -c | head -5 || true
cut -c26-200 "$DATA/logs/ui.log" 2>/dev/null | sort | uniq -c | sort -rn | head -5 || true
[ "${APP_ERR:-0}" = 0 ] && [ "${UI_ERR:-0}" = 0 ] && echo "RECORRIDO RESULTADO: OK" || { echo "RECORRIDO RESULTADO: HAY ERRORES EN LOS REGISTROS"; exit 1; }
