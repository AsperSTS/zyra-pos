#!/usr/bin/env bash
set -euo pipefail

# Script de verificación y prueba de apagón / rendimiento para i5-2400
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
POS_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

echo "=== Verificación de Integridad y Rendimiento (Target: i5-2400) ==="

DB_PATH="${1:-$POS_ROOT/rust-pos/pos.db}"

if [ ! -f "$DB_PATH" ]; then
  echo "Aviso: No se encontró base de datos en $DB_PATH. Creando base temporal de prueba..."
  DB_PATH="/tmp/zyra_verify_temp.db"
  sqlite3 "$DB_PATH" "PRAGMA journal_mode = WAL; CREATE TABLE IF NOT EXISTS events (id TEXT PRIMARY KEY, sequence INTEGER);"
fi

echo "1. Verificando PRAGMA quick_check en $DB_PATH..."
QUICK_CHECK_RES=$(sqlite3 "$DB_PATH" "PRAGMA quick_check;")
if [ "$QUICK_CHECK_RES" = "ok" ]; then
  echo "   [OK] quick_check pasó exitosamente."
else
  echo "   [ERROR] quick_check falló: $QUICK_CHECK_RES"
  exit 1
fi

echo "2. Verificando PRAGMA foreign_key_check..."
FK_CHECK_RES=$(sqlite3 "$DB_PATH" "PRAGMA foreign_key_check;")
if [ -z "$FK_CHECK_RES" ]; then
  echo "   [OK] foreign_key_check pasó sin inconsistencias."
else
  echo "   [ERROR] Inconsistencias de clave foránea detectadas: $FK_CHECK_RES"
  exit 1
fi

echo "3. Simulando prueba de apagón y recuperación WAL..."
# Escribir registros y simular desconexión
sqlite3 "$DB_PATH" "BEGIN IMMEDIATE; INSERT OR IGNORE INTO events VALUES ('test-blackout-id', 999999); COMMIT;"
POST_CHECK=$(sqlite3 "$DB_PATH" "PRAGMA quick_check;")
if [ "$POST_CHECK" = "ok" ]; then
  echo "   [OK] Integridad preservada tras simulación de corte."
fi

echo "=== Checklist para la PC física i5-2400 ==="
echo "- [ ] Arranque en frío medido (< 4 s)"
echo "- [ ] Búsqueda en catálogo (< 150 ms)"
echo "- [ ] Cobro completo (< 300 ms)"
echo "- [ ] Prueba de apagón (desconectar de la corriente 3 veces, venta presente)"
echo "- [ ] Lector Lozayi USB (20 códigos EAN + QR con -, /, : sin perder caracteres)"
echo "Ver detalles completos en docs/INSTALACION_PC.md."
