"""Mutación a mano: mete un error a propósito en una regla, corre las pruebas y restaura.

Una mutación «muerta» (las pruebas fallan) demuestra que alguna prueba vigila esa regla. Una
«viva» (las pruebas pasan) es un hueco: falta la prueba, no se relaja nada. Siempre restaura el
archivo original, aunque la corrida falle.

    conda run -n py314 python scripts/mutacion.py          # todas
    conda run -n py314 python scripts/mutacion.py 0 3 7    # solo esas

Si una mutación sale OMITIDA, el código cambió: actualice el texto de esa entrada.
"""
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent / "rust-pos"
CORE = ["cargo", "test", "-p", "pos-core", "--locked", "-q"]
UI = ["pnpm", "vitest", "run"]

MUTANTES = [
    ("R21 carrito: un descuento puede dejar la línea en cero", "crates/pos-core/src/ops/cart.rs", "        if net <= 0 {", "        if net < 0 {", CORE),
    ("R21 venta: un descuento puede dejar la línea en cero", "crates/pos-core/src/ops/sales/items.rs", "        if subtotal <= 0 {", "        if subtotal < 0 {", CORE),
    ("Caja: los retiros suman al esperado", "crates/pos-core/src/queries/cash_session.rs", "opening_cents + cash_sales_cents + moves_in_cents - moves_out_cents", "opening_cents + cash_sales_cents + moves_in_cents + moves_out_cents", CORE),
    ("R60: las operaciones riesgosas no piden reautenticación", "crates/pos-core/src/auth.rs", "        check_reauth(actor, now_ms)?;", "        let _ = check_reauth(actor, now_ms);", CORE),
    ("Bloqueo tras 5 PIN fallidos se vuelve 50", "crates/pos-core/src/auth.rs", "pub const MAX_FAILED_ATTEMPTS: i64 = 5;", "pub const MAX_FAILED_ATTEMPTS: i64 = 50;", CORE),
    ("UI: el cobro no manda el descuento a la venta", "src/features/sell/SellScreen.tsx", "        discountCents: carts.activeQuote?.cartDiscountCents ?? 0,", "        discountCents: 0,", UI),
    ("UI: el total muestra cero", "src/features/sell/useCarts.ts", "    totalCents: activeQuote?.totalCents ?? 0,", "    totalCents: 0,", UI),
    ("UI: precio manual sin motivo", "src/features/sell/AdjustModals.tsx", "if (priceChanged && reason.trim().length < 3)", "if (priceChanged && reason.trim().length < 0)", UI),
    ("UI: el cobro no manda el motivo del precio", "src/features/sell/SellScreen.tsx", "priceOverrideReason", "priceOverrideReasonX", UI),
    ("R23: se acepta un pago de cero", "crates/pos-core/src/ops/sales/payments.rs", "        if p.amount_cents <= 0 {", "        if p.amount_cents < 0 {", CORE),
    ("Pago: se acepta un centavo menos del total", "crates/pos-core/src/ops/sales/payments.rs", "    if cash < needed {", "    if cash < needed - 1 {", CORE),
    ("Pago: tarjeta por el total exacto se rechaza", "crates/pos-core/src/ops/sales/payments.rs", "    if non_cash > total {", "    if non_cash >= total {", CORE),
    ("Fiado sin cliente se acepta", "crates/pos-core/src/ops/sales/payments.rs", "    if fiado > 0 && input.customer_id", "    if fiado < 0 && input.customer_id", CORE),
    ("R71: se elige la promoción con menor descuento", "crates/pos-core/src/queries/promotions.rs", "candidates.sort_by_key(|b| std::cmp::Reverse(b.discount_cents));", "candidates.sort_by_key(|b| b.discount_cents);", CORE),
    ("R26: folio de 4 dígitos", "crates/pos-core/src/store.rs", 'let folio = format!("{}-{:05}", short_code, next);', 'let folio = format!("{}-{:04}", short_code, next);', CORE),
    ("R47: se puede desactivar al único administrador", "crates/pos-core/src/ops/users.rs", "        if admins <= 1 {", "        if admins < 1 {", CORE),
    ("Devolución resta existencia en vez de reponerla", "crates/pos-core/src/projections/sales.rs", 'params![format!("{}:line:{}", refund_id, idx), pid, qty, sale_id', 'params![format!("{}:line:{}", refund_id, idx), pid, -qty, sale_id', CORE),
    ("Cancelación no regresa la existencia", "crates/pos-core/src/projections/sales.rs", """                    format!("{}:rev:{}", cancel_id, item_id),
                    pid,
                    qty,""", """                    format!("{}:rev:{}", cancel_id, item_id),
                    pid,
                    0,""", CORE),
    ("Saldo: los abonos no restan la deuda", "crates/pos-core/src/queries/customers.rs", "            - COALESCE((SELECT SUM(p.amount_cents) FROM credit_payments p WHERE p.customer_id = c.id), 0)", "            - 0", CORE),
    ("Saldo: los ajustes se restan en vez de sumarse", "crates/pos-core/src/queries/customers.rs", "            + COALESCE((SELECT SUM(a.delta_cents) FROM credit_adjustments a", "            - COALESCE((SELECT SUM(a.delta_cents) FROM credit_adjustments a", CORE),
    ("R60: la reautenticación dura para siempre", "crates/pos-core/src/auth.rs", "Some(t) if now_ms.saturating_sub(t) <= STEP_UP_TIMEOUT_MS => Ok(()),", "Some(_) => Ok(()),", CORE),
    ("UI Metas: mes bajo la meta sale verde", "src/features/dashboard/GoalSection.tsx", 'm.cents >= m.previousYearCents ? "up" : "down"', '"up"', UI),
    ("UI Caja: corte sin conteo muestra $0.00", "src/features/cash/CashScreen.tsx", "{cash.last.counted_cents == null ? (", "{false ? (", UI),
    ("UI Plan: el año anterior se toma del mismo año", "src/features/dashboard/PlanSection.tsx", "sold.get(`${Number(year) - 1}-${month}`)", "sold.get(`${Number(year)}-${month}`)", UI),
    ("UI Cascada: la pérdida no sale en rojo", "src/components/charts/Waterfall.tsx", '                : negative\n                  ? "bg-viz-neg"', '                : false\n                  ? "bg-viz-neg"', UI),
    ("UI Delta: subir se pinta rojo", "src/components/charts/Delta.tsx", 'rounded > 0 ? "text-good"', 'rounded > 0 ? "text-danger"', UI),
    ("UI Quincena: menos venta sale verde", "src/features/dashboard/WhenSection.tsx", 'tone: q.payAvgCents >= q.otherAvgCents ? "good" : "bad"', 'tone: "good"', UI),
]



def correr(cmd: list[str]) -> bool:
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=900)
    return r.returncode == 0


def main() -> None:
    elegidos = sys.argv[1:]
    for i, (nombre, rel, viejo, nuevo, cmd) in enumerate(MUTANTES):
        if elegidos and str(i) not in elegidos:
            continue
        ruta = ROOT / rel
        original = ruta.read_text()
        if original.count(viejo) < 1:
            print(f"OMITIDA  {nombre}: no se encontró el texto")
            continue
        ruta.write_text(original.replace(viejo, nuevo))
        try:
            pasa = correr(cmd)
        finally:
            ruta.write_text(original)
        print(f"{'VIVA   ' if pasa else 'MUERTA '} {nombre}", flush=True)


if __name__ == "__main__":
    main()
