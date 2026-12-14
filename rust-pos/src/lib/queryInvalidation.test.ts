import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import { invalidateScope, shouldReloadBootstrap, type ReloadScope } from "./queryInvalidation";

const ALL_KEYS: readonly (readonly unknown[])[] = [
  ["bootstrap"],
  ["products", { query: "", filter: "", limit: 50 }],
  ["products", "summary"],
  ["product", "7501055300075"],
  ["customers", ""],
  ["cash-status"],
  ["sales", { from: 0, to: 100, limit: 50 }],
  ["sale", "S1"],
  ["sales-months"],
  ["reports", "hoy", ""],
  ["dashboard", "hoy", ""],
  ["dashboard", "insights", 30],
  ["dashboard", "seasons"],
  ["analysis", "forecast"],
  ["analysis", "sales", 0, 100],
  ["analysis", "stock"],
  ["analysis", "products", 0, 100],
  ["analysis", "finance", 0, 100],
  ["orders"],
  ["promotions"],
  ["sync-status"],
];

function seededClient(): QueryClient {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  for (const key of ALL_KEYS) {
    client.setQueryData(key, { ok: true });
  }
  return client;
}

function invalidatedKeys(client: QueryClient): readonly (readonly unknown[])[] {
  return ALL_KEYS.filter((key) => client.getQueryState(key)?.isInvalidated === true);
}

describe("invalidateScope", () => {
  it("all invalida todas las consultas en caché", async () => {
    const client = seededClient();
    await invalidateScope(client, "all");
    expect(invalidatedKeys(client)).toEqual(ALL_KEYS);
  });

  it("settings solo invalida sync-status", async () => {
    const client = seededClient();
    await invalidateScope(client, "settings");
    expect(invalidatedKeys(client)).toEqual([["sync-status"]]);
  });

  it("promotions solo invalida promotions", async () => {
    const client = seededClient();
    await invalidateScope(client, "promotions");
    expect(invalidatedKeys(client)).toEqual([["promotions"]]);
  });

  it("customers solo invalida customers, cash-status y bootstrap", async () => {
    const client = seededClient();
    await invalidateScope(client, "customers");
    expect(invalidatedKeys(client)).toEqual([
      ["bootstrap"],
      ["customers", ""],
      ["cash-status"],
    ]);
  });

  it("sale invalida productos, resumen, caja, ventas, reportes, panel y análisis", async () => {
    const client = seededClient();
    await invalidateScope(client, "sale");
    expect(invalidatedKeys(client)).toEqual([
      ["bootstrap"],
      ["products", { query: "", filter: "", limit: 50 }],
      ["products", "summary"],
      ["product", "7501055300075"],
      ["cash-status"],
      ["sales", { from: 0, to: 100, limit: 50 }],
      ["sale", "S1"],
      ["sales-months"],
      ["reports", "hoy", ""],
      ["dashboard", "hoy", ""],
      ["dashboard", "insights", 30],
      ["dashboard", "seasons"],
      ["analysis", "forecast"],
      ["analysis", "sales", 0, 100],
      ["analysis", "stock"],
      ["analysis", "products", 0, 100],
      ["analysis", "finance", 0, 100],
    ]);
  });

  it("inventory solo invalida productos, análisis, panel y bootstrap", async () => {
    const client = seededClient();
    await invalidateScope(client, "inventory");
    expect(invalidatedKeys(client)).toEqual([
      ["bootstrap"],
      ["products", { query: "", filter: "", limit: 50 }],
      ["products", "summary"],
      ["product", "7501055300075"],
      ["dashboard", "hoy", ""],
      ["dashboard", "insights", 30],
      ["dashboard", "seasons"],
      ["analysis", "forecast"],
      ["analysis", "sales", 0, 100],
      ["analysis", "stock"],
      ["analysis", "products", 0, 100],
      ["analysis", "finance", 0, 100],
    ]);
  });

  it("cash solo invalida caja, reportes, panel y bootstrap", async () => {
    const client = seededClient();
    await invalidateScope(client, "cash");
    expect(invalidatedKeys(client)).toEqual([
      ["bootstrap"],
      ["cash-status"],
      ["reports", "hoy", ""],
      ["dashboard", "hoy", ""],
      ["dashboard", "insights", 30],
      ["dashboard", "seasons"],
    ]);
  });

  it("orders invalida pedidos y cachés relacionados sin tocar promociones ni ajustes", async () => {
    const client = seededClient();
    await invalidateScope(client, "orders");
    expect(invalidatedKeys(client)).toEqual([
      ["bootstrap"],
      ["products", { query: "", filter: "", limit: 50 }],
      ["products", "summary"],
      ["product", "7501055300075"],
      ["customers", ""],
      ["cash-status"],
      ["sales", { from: 0, to: 100, limit: 50 }],
      ["reports", "hoy", ""],
      ["dashboard", "hoy", ""],
      ["dashboard", "insights", 30],
      ["dashboard", "seasons"],
      ["orders"],
    ]);
  });
});

describe("shouldReloadBootstrap", () => {
  it("omite bootstrap para settings y promotions y lo exige para el resto", () => {
    const expectsBootstrap: Record<ReloadScope, boolean> = {
      all: true,
      sale: true,
      inventory: true,
      customers: true,
      cash: true,
      orders: true,
      promotions: false,
      settings: false,
    };
    for (const [scope, expected] of Object.entries(expectsBootstrap) as [ReloadScope, boolean][]) {
      expect(shouldReloadBootstrap(scope)).toBe(expected);
    }
  });
});
