import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { api } from "../api";
import type { SaleSummary } from "../bindings";

export function useSalesInfinite(from: number, to: number, limit = 50) {
  return useInfiniteQuery({
    queryKey: ["sales", { from, to, limit }],
    queryFn: async ({ pageParam }: { pageParam: string | null }) => {
      return api.listSales(from, to, limit, pageParam);
    },
    initialPageParam: null as string | null,
    getNextPageParam: (lastPage: SaleSummary[]) => {
      if (lastPage.length < limit) return undefined;
      const last = lastPage[lastPage.length - 1];
      if (!last) return undefined;
      return `${last.created_at}\t${last.id}`;
    },
  });
}

export function useSale(id: string | null) {
  return useQuery({
    queryKey: ["sale", id],
    queryFn: () => (id ? api.getSale(id) : null),
    enabled: Boolean(id),
  });
}
