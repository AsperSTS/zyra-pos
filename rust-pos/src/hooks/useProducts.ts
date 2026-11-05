import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { api } from "../api";
import type { Product } from "../bindings";

export function useProductsInfinite(query = "", all = false, limit = 50) {
  return useInfiniteQuery({
    queryKey: ["products", { query, all, limit }],
    queryFn: async ({ pageParam }: { pageParam: string | null }) => {
      return api.listProducts(query, all, limit, pageParam);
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

export function useProductSearch(code: string) {
  return useQuery({
    queryKey: ["product", code],
    queryFn: () => api.findProduct(code),
    enabled: Boolean(code),
  });
}
