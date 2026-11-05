import { useQuery } from "@tanstack/react-query";
import { api } from "../api";

export function useCashStatus() {
  return useQuery({
    queryKey: ["cash-status"],
    queryFn: () => api.cashStatus(),
  });
}
