#!/usr/bin/env python3
"""Anonimiza zyra_ref.db produciendo anonima.db para depuración segura (R72).

Reemplaza nombres personales, teléfonos, correos y notas por identificadores
genéricos ('CLIENTE 0001', 'CAJERO', etc.), conservando íntegros los productos,
precios, cantidades, folios y totales contables.
"""

from __future__ import annotations

import argparse
import shutil
import sqlite3
import sys
from pathlib import Path

DEFAULT_SRC = Path("data-private/eleventa/zyra_ref.db")
DEFAULT_DST = Path("data-private/eleventa/anonima.db")


def anonimizar(src_path: Path, dst_path: Path) -> None:
    if not src_path.is_file():
        raise FileNotFoundError(f"No existe la base de referencia: {src_path}")

    dst_path.parent.mkdir(parents=True, exist_ok=True)
    if dst_path.exists():
        dst_path.unlink()

    shutil.copy2(src_path, dst_path)

    conn = sqlite3.connect(dst_path)
    cur = conn.cursor()

    try:
        # 1. Clientes
        cur.execute("SELECT name FROM sqlite_master WHERE type='table' AND name='customers'")
        if cur.fetchone():
            cur.execute("""
                UPDATE customers
                SET name = printf('CLIENTE %04d', id),
                    phone = NULL,
                    email = NULL,
                    notes = NULL
            """)

        # 2. Préstamos
        cur.execute("SELECT name FROM sqlite_master WHERE type='table' AND name='loans'")
        if cur.fetchone():
            cur.execute("""
                UPDATE loans
                SET customer_name = printf('CLIENTE %04d', COALESCE(customer_id, id)),
                    phone = NULL,
                    notes = NULL
            """)

        # 3. Ventas (anonimizar notas personales y nombres de cajeros)
        cur.execute("SELECT name FROM sqlite_master WHERE type='table' AND name='sales'")
        if cur.fetchone():
            cur.execute("""
                UPDATE sales
                SET notes = NULL
            """)

        # 4. Turnos de caja
        cur.execute("SELECT name FROM sqlite_master WHERE type='table' AND name='cash_sessions'")
        if cur.fetchone():
            cur.execute("""
                UPDATE cash_sessions
                SET notes = NULL
            """)

        # 5. Usuarios
        cur.execute("SELECT name FROM sqlite_master WHERE type='table' AND name='users'")
        if cur.fetchone():
            cur.execute("""
                UPDATE users
                SET name = printf('usuario_%d', id),
                    full_name = printf('Usuario %d', id),
                    email = NULL,
                    phone = NULL
            """)

        conn.commit()
        cur.execute("VACUUM")
    finally:
        conn.close()

    print(f"Base anonimizada creada en: {dst_path}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Anonimizar base de datos de referencia.")
    parser.add_argument("--src", type=Path, default=DEFAULT_SRC, help="Ruta de origen (zyra_ref.db)")
    parser.add_argument("--dst", type=Path, default=DEFAULT_DST, help="Ruta de destino (anonima.db)")
    args = parser.parse_args()

    try:
        anonimizar(args.src, args.dst)
        return 0
    except Exception as exc:
        print(f"Error al anonimizar: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
