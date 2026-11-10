import { describe, expect, it } from "vitest";
import { summarizePayments } from "./MixedPaymentModal";
import { refreshCarts, type CartItem } from "./SellScreen";
import type { Product } from "../../bindings";

const row = (method: string, text = "") => ({ method, text, reference: "" });

describe("cobro mixto (R23)", () => {
  it("el cambio sale de lo recibido menos lo que falta en efectivo", () => {
    const s = summarizePayments([row("efectivo")], 15000, 20000);
    expect(s.neededCashCents).toBe(15000);
    expect(s.changeCents).toBe(5000);
    expect(s.problem).toBe("");
  });

  it("con tarjeta parcial el efectivo solo cubre el resto", () => {
    const s = summarizePayments([row("efectivo"), row("tarjeta", "50.00")], 15000, 10000);
    expect(s.neededCashCents).toBe(10000);
    expect(s.changeCents).toBe(0);
    expect(s.problem).toBe("");
  });

  it("efectivo insuficiente bloquea el cobro", () => {
    const s = summarizePayments([row("efectivo")], 15000, 10000);
    expect(s.problem).toContain("no alcanza");
  });

  it("tarjeta por encima del total bloquea el cobro", () => {
    const s = summarizePayments([row("tarjeta", "200")], 15000, 0);
    expect(s.problem).toContain("no pueden pasar del total");
  });

  it("sin efectivo, lo que falta se reporta", () => {
    const s = summarizePayments([row("tarjeta", "100")], 15000, 0);
    expect(s.remainingCents).toBe(5000);
    expect(s.problem).toContain("Falta cubrir");
  });
});

const product = (id: string, price: number, active = true): Product => ({
  id,
  barcode: "",
  internal_code: "1001",
  name: `P${id}`,
  category: "",
  price_cents: price,
  cost_cents: null,
  unit: "PIEZA",
  stock_min_milli: 0,
  stock_milli: 0,
  active,
  barcodes: [],
});

describe("carritos guardados (R27, R12)", () => {
  it("usan el precio vigente y quitan productos dados de baja", () => {
    const saved: Record<number, CartItem[]> = {
      1: [
        { product: product("A", 1000), qtyMilli: 1000 },
        { product: product("B", 500), qtyMilli: 2000 },
      ],
    };
    const fresh = new Map([
      ["A", product("A", 1200)],
      ["B", product("B", 500, false)],
    ]);
    const next = refreshCarts(saved, fresh);
    expect(next[1]).toHaveLength(1);
    expect(next[1]?.[0]?.product.price_cents).toBe(1200);
  });

  it("conservan productos que no vienen en el catálogo parcial del arranque", () => {
    const saved: Record<number, CartItem[]> = { 1: [{ product: product("Z", 900), qtyMilli: 1000 }] };
    const next = refreshCarts(saved, new Map());
    expect(next).toBe(saved);
  });
});
