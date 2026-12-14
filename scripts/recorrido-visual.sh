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
# Requisitos: permiso de Accesibilidad para la terminal (teclas y tamaño de ventana). El dueño
# de desarrollo se crea solo en una base recién importada (PIN en ZYRA_DEV_PIN, por omisión
# 4827). Las pantallas se cambian con órdenes a la app, no con clics por coordenadas.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MODE="${1:-anonima}"; THEMES="${2:-ambos}"; PIN="${ZYRA_DEV_PIN:-4827}"
DATA="$ROOT/data-private/dev/$MODE"; SHOTS="$DATA/capturas"; mkdir -p "$SHOTS"

PID="$(pgrep -f target/debug/rust-pos | head -1 || true)"
[ -n "$PID" ] || { echo "RECORRIDO: la app no está abierta. Corra antes scripts/dev-eleventa.sh $MODE" >&2; exit 1; }

se() { osascript -e "tell application \"System Events\" to tell (first process whose unix id is $PID)" -e "$1" -e "end tell"; }
front() { se "set frontmost to true" >/dev/null; sleep 0.3; }
# Cambia el tamaño de la ventana y lo comprueba: a veces el sistema aplica solo el ancho o
# solo el alto en el primer intento, y las capturas saldrían con otro tamaño sin avisar.
resize() {
  local got=""
  for _ in 1 2 3; do
    se "set position of window \"Zyra\" to {60, 40}" >/dev/null
    se "set size of window \"Zyra\" to {$1, $2}" >/dev/null; sleep 1
    got="$(se "get size of window \"Zyra\"" | tr -d ' ')"
    [ "$got" = "$1,$2" ] && return 0
  done
  echo "RECORRIDO aviso: la ventana quedó en $got y se pidió $1,$2" >&2
}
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

se "set position of window \"Zyra\" to {60, 40}" >/dev/null
resize 1366 768
tab() { front; osascript -e 'tell application "System Events" to key code 48' >/dev/null; sleep 0.3; }
space() { front; osascript -e 'tell application "System Events" to key code 49' >/dev/null; sleep 0.3; }
if [ -f "$DATA/sin-dueno" ]; then
  # Base recién importada: da de alta al dueño de desarrollo con el teclado (el asistente
  # abre con el cursor en el nombre del negocio). Desmarca los productos de demostración:
  # el catálogo ya viene de Eleventa.
  keys "Tienda de prueba"; tab; keys "Encargado"; tab; keys "$PIN"
  tab; tab; space; tab; enter 5
  rm -f "$DATA/sin-dueno"
  echo "RECORRIDO dueño de desarrollo creado"
else
  # Si pide PIN, entra; si ya hay sesión, las teclas caen en el buscador y Escape lo limpia.
  keys "$PIN"; enter 3
fi

# Órdenes a la app por el servidor de desarrollo (ver `uiLog` en vite.config.ts): pantalla,
# tema y periodo. No se usan clics por coordenadas: con dos monitores caían en otro botón.
cmd() { curl -fsS "http://localhost:1420/__zyra_cmd?$1" >/dev/null; sleep "${2:-2.2}"; }
SCREENS=(panel vender inventario pedidos promociones clientes caja reportes ajustes)
# Secciones del Panel (Resumen, Metas, Cuándo, Finanzas, Productos, Inventario, Plan). Cada una
# se captura en su primera pantalla y, con PANEL_PAGES=3, también al bajar (el contenido es largo).
PANEL_PAGES="${PANEL_PAGES:-1}"
panel_sections() {
  local prefix="$1" section page
  for section in metas cuando finanzas productos inventario plan; do
    cmd "section=$section" 3
    for ((page = 0; page < PANEL_PAGES; page++)); do
      cmd "scroll=$page" 0.8
      shot "$prefix-panel-$section${page:+-p$page}"
    done
    cmd "scroll=0" 0.3
  done
  cmd "section=resumen" 1
}
# Recorre las nueve pantallas con el prefijo de captura dado. Panel y Reportes se capturan
# también en el mes más reciente con ventas: la historia importada no llega al mes en curso.
tour() {
  local prefix="$1"
  for screen in "${SCREENS[@]}"; do
    cmd "tab=$screen"
    shot "$prefix-$screen"
    case "$screen" in
      panel)
        cmd "period=ultimo" 3
        shot "$prefix-$screen-ultimo-mes"
        cmd "period=" 1
        panel_sections "$prefix" ;;
      reportes)
        cmd "period=ultimo" 3
        shot "$prefix-$screen-ultimo-mes"
        cmd "period=" 1 ;;
    esac
  done
}
# Teléfonos: tamaño de pantalla en puntos (ancho x alto). La ventana suma 28 de barra de título.
# Galaxy A35 y A55 comparten 384x832; iPhone 15 es 393x852; 360x800 es el mínimo soportado.
PHONES=("a35-a55:384:832" "iphone15:393:852" "minimo:360:800")
phone_tour() {
  local theme="$1"
  for phone in "${PHONES[@]}"; do
    IFS=: read -r name w h <<<"$phone"
    resize $w $((h + 28))
    tour "movil-$name-$theme"
  done
  resize 1366 768
}

SURFACE="${3:-escritorio}"
run_theme() {
  local theme="$1" value="$2"
  cmd "theme=$value" 1
  if [ "$SURFACE" != movil ]; then tour "$theme"; fi
  if [ "$SURFACE" != escritorio ]; then phone_tour "$theme"; fi
}
case "$THEMES" in
  claro) run_theme claro light ;;
  oscuro) run_theme oscuro dark ;;
  *) run_theme oscuro dark; run_theme claro light ;;
esac

COUNT="$(find "$SHOTS" -name '*.png' -newer "$0" -o -name '*.png' -mmin -10 | wc -l | tr -d ' ')"
# Las líneas de compilación nombran paquetes como `thiserror`: no son errores de la app.
app_errors() { grep -vE 'Compiling|Building|Finished|Running' "$DATA/logs/app.log" 2>/dev/null | grep -iE 'panicked|error|no such|constraint' || true; }
APP_ERR="$(app_errors | grep -c . || true)"
UI_ERR="$(grep -c . "$DATA/logs/ui.log" 2>/dev/null || true)"
echo "RECORRIDO capturas: $COUNT en $SHOTS"
echo "RECORRIDO registro del núcleo: ${APP_ERR:-0} líneas con error"
echo "RECORRIDO registro de la interfaz: ${UI_ERR:-0} errores"
# Los mensajes de error son del código, no datos de la tienda; se muestran recortados.
app_errors | cut -c1-160 | sort | uniq -c | head -5 || true
cut -c26-200 "$DATA/logs/ui.log" 2>/dev/null | sort | uniq -c | sort -rn | head -5 || true
[ "${APP_ERR:-0}" = 0 ] && [ "${UI_ERR:-0}" = 0 ] && echo "RECORRIDO RESULTADO: OK" || { echo "RECORRIDO RESULTADO: HAY ERRORES EN LOS REGISTROS"; exit 1; }
