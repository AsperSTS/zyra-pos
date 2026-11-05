import { describe, expect, it } from "vitest";

describe("paginación de catálogo y ventas", () => {
  it("cursor de productos extrae nombre y id", () => {
    const products = [
      { id: "p1", name: "COCA COLA", price_cents: 2000 },
      { id: "p2", name: "GALLETAS", price_cents: 1500 },
    ];
    const last = products[products.length - 1];
    const cursor = last ? `${last.name}\t${last.id}` : null;
    expect(cursor).toBe("GALLETAS\tp2");
  });

  it("cursor de ventas extrae created_at y id", () => {
    const sales = [
      { id: "s1", created_at: 1700000000, total_cents: 3500 },
      { id: "s2", created_at: 1700000050, total_cents: 2000 },
    ];
    const last = sales[sales.length - 1];
    const cursor = last ? `${last.created_at}\t${last.id}` : null;
    expect(cursor).toBe("1700000050\ts2");
  });
});
