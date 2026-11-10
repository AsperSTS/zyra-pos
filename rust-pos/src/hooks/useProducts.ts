import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { api, type InventoryFilter } from "../api";
import type { Product } from "../bindings";

/** Catálogo por páginas; el filtro se aplica en el núcleo sobre todo el catálogo. */
export function useProductsInfinite(query = "", filter: InventoryFilter = "", limit = 50) {
  return useInfiniteQuery({
    queryKey: ["products", { query, filter, limit }],
    queryFn: async ({ pageParam }: { pageParam: string | null }) => {
      return api.listProducts(query, false, limit, pageParam, filter);
    },
    initialPageParam: null as string | null,
    getNextPageParam: (lastPage: Product[]) => {
      if (lastPage.length < limit) return undefined;
      const last = lastPage[lastPage.length - 1];
      if (!last) return undefined;
      return `${last.name}\t${last.id}`;
    },
  });
}

/** Totales de inventario (productos, valor a costo, bajo mínimo, sobregiro). */
export function useInventorySummary() {
  return useQuery({
    queryKey: ["products", "summary"],
    queryFn: () => api.inventorySummary(),
  });
}

export function useProductSearch(code: string) {
  return useQuery({
    queryKey: ["product", code],
    queryFn: () => api.findProduct(code),
    enabled: Boolean(code),
  });
}
