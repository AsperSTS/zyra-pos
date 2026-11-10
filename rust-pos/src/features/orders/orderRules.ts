import type { OrderDetail, OrderItem } from "../../api";
import { includesFolded } from "../../lib/format";

export type OrderTab = "todos" | "hoy" | "apartados" | "encargos" | "listos" | "entregados" | "cancelados";

/** Pedidos que aún no se entregan ni se cancelan. */
export const isOpen = (o: OrderDetail) => o.status === "pending" || o.status === "ready";

/** Inicio y fin del día de `now` (hora local), en milisegundos. */
export function dayRange(now: Date): { start: number; end: number } {
  const start = new Date(now);
  start.setHours(0, 0, 0, 0);
  const end = new Date(now);
  end.setHours(23, 59, 59, 999);
  return { start: start.getTime(), end: end.getTime() };
}

export type DayRange = ReturnType<typeof dayRange>;

export const isDueToday = (due: number | null | undefined, day: DayRange) =>
  Boolean(due && due >= day.start && due <= day.end);

/** Con fecha pactada anterior a hoy y sin entregar. */
export const isOverdue = (o: OrderDetail, day: DayRange) => Boolean(o.due_date && o.due_date < day.start && isOpen(o));

/** Conteos de las tarjetas de arriba: solo cuentan los pedidos abiertos. */
export function orderStats(orders: OrderDetail[], day: DayRange) {
  let layaways = 0;
  let specials = 0;
  let dueToday = 0;
  let readyCount = 0;
  for (const o of orders) {
    if (!isOpen(o)) continue;
    if (o.kind === "layaway") layaways++;
    else specials++;
    if (isDueToday(o.due_date, day)) dueToday++;
    if (o.status === "ready") readyCount++;
  }
  return { layaways, specials, dueToday, readyCount };
}

/** Pedidos de la pestaña elegida que además coinciden con la búsqueda (sin acentos ni mayúsculas). */
export function filterOrders(orders: OrderDetail[], tab: OrderTab, query: string, day: DayRange): OrderDetail[] {
  const q = query.trim();
  return orders.filter((o) => {
    if (tab === "hoy" && !isDueToday(o.due_date, day)) return false;
    if (tab === "apartados" && o.kind !== "layaway") return false;
    if (tab === "encargos" && o.kind !== "special_order") return false;
    if (tab === "listos" && o.status !== "ready") return false;
    if (tab === "entregados" && o.status !== "delivered") return false;
    if (tab === "cancelados" && o.status !== "cancelled") return false;
    if (!q) return true;
    return (
      includesFolded(o.customer_name, q) ||
      o.customer_phone.includes(q) ||
      includesFolded(o.id, q) ||
      includesFolded(o.note, q) ||
      o.items.some((i: OrderItem) => includesFolded(i.name, q))
    );
  });
}
