import type { QueryClient } from "@tanstack/react-query";

export type ReloadScope =
  | "all"
  | "sale"
  | "inventory"
  | "customers"
  | "cash"
  | "orders"
  | "promotions"
  | "settings";

/** Prefijos de `queryKey` que se invalidan por ámbito tras una operación. */
const SCOPE_QUERY_KEYS: Record<Exclude<ReloadScope, "all">, readonly (readonly string[])[]> = {
  sale: [
    ["bootstrap"],
    ["products"],
    ["product"],
    ["cash-status"],
    ["reports"],
    ["dashboard"],
    ["analysis"],
    ["sales"],
    ["sale"],
    ["sales-months"],
  ],
  inventory: [
    ["bootstrap"],
    ["products"],
    ["product"],
    ["analysis"],
    ["dashboard"],
  ],
  customers: [
    ["bootstrap"],
    ["customers"],
    ["cash-status"],
  ],
  cash: [
    ["bootstrap"],
    ["cash-status"],
    ["reports"],
    ["dashboard"],
  ],
  orders: [
    ["bootstrap"],
    ["orders"],
    ["cash-status"],
    ["products"],
    ["product"],
    ["customers"],
    ["reports"],
    ["sales"],
    ["dashboard"],
  ],
  promotions: [["promotions"]],
  settings: [["sync-status"]],
};

const BOOTSTRAP_SCOPES: ReadonlySet<ReloadScope> = new Set([
  "all",
  "sale",
  "inventory",
  "customers",
  "cash",
  "orders",
]);

/** Indica si el ámbito puede modificar datos incluidos en `api.bootstrap()`. */
export function shouldReloadBootstrap(scope: ReloadScope): boolean {
  return BOOTSTRAP_SCOPES.has(scope);
}

/** Invalida únicamente las consultas en caché afectadas por el ámbito indicado. */
export async function invalidateScope(queryClient: QueryClient, scope: ReloadScope): Promise<void> {
  if (scope === "all") {
    await queryClient.invalidateQueries();
    return;
  }
  const keys = SCOPE_QUERY_KEYS[scope];
  await Promise.all(keys.map((queryKey) => queryClient.invalidateQueries({ queryKey })));
}
