import { describe, expect, it } from "vitest";
import type { OrderDetail } from "../../api";
import { dayRange, filterOrders, isDueToday, isOverdue, orderStats } from "./orderRules";

const NOON = new Date(2026, 10, 10, 12, 0, 0);
const day = dayRange(NOON);
const at = (d: number, h = 12) => new Date(2026, 10, d, h).getTime();

const order = (over: Partial<OrderDetail>): OrderDetail =>
  ({
    id: "O1",
    kind: "layaway",
    status: "pending",
    customer_name: "María López",
    customer_phone: "5551234567",
    note: "",
    items: [{ name: "PIÑATA GRANDE", qty_milli: 1000, subtotal_cents: 5000 }],
    due_date: null,
    ...over,
  }) as unknown as OrderDetail;

// R68–R70: apartados y encargos
describe("reglas de pedidos", () => {
  it("el día va de las 00:00 a las 23:59:59.999 locales", () => {
    expect(isDueToday(at(10, 0), day)).toBe(true);
    expect(isDueToday(at(10, 23), day)).toBe(true);
    expect(isDueToday(at(9, 23), day)).toBe(false);
    expect(isDueToday(at(11, 0), day)).toBe(false);
    expect(isDueToday(null, day)).toBe(false);
  });

  it("vencido es solo lo abierto con fecha anterior a hoy", () => {
    expect(isOverdue(order({ due_date: at(9) }), day)).toBe(true);
    expect(isOverdue(order({ due_date: at(9), status: "ready" }), day)).toBe(true);
    expect(isOverdue(order({ due_date: at(9), status: "delivered" }), day)).toBe(false);
    expect(isOverdue(order({ due_date: at(10) }), day)).toBe(false);
  });

  it("los conteos solo incluyen pedidos abiertos", () => {
    const orders = [
      order({ id: "a", due_date: at(10) }),
      order({ id: "b", kind: "special_order", status: "ready", due_date: at(10) }),
      order({ id: "c", status: "delivered", due_date: at(10) }),
      order({ id: "d", status: "cancelled" }),
    ];
    expect(orderStats(orders, day)).toEqual({ layaways: 1, specials: 1, dueToday: 2, readyCount: 1 });
  });

  it("filtra por pestaña y busca sin acentos ni mayúsculas", () => {
    const orders = [order({ id: "a" }), order({ id: "b", kind: "special_order", customer_name: "José Pérez" })];
    expect(filterOrders(orders, "encargos", "", day).map((o) => o.id)).toEqual(["b"]);
    expect(filterOrders(orders, "todos", "jose", day).map((o) => o.id)).toEqual(["b"]);
    expect(filterOrders(orders, "todos", "pinata", day)).toHaveLength(2);
    expect(filterOrders(orders, "todos", "555", day)).toHaveLength(2);
    expect(filterOrders(orders, "listos", "", day)).toHaveLength(0);
  });
});
