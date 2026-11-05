import { useQuery } from "@tanstack/react-query";
import { api } from "../api";

export function useCustomers(query = "") {
  return useQuery({
    queryKey: ["customers", query],
    queryFn: () => api.listCustomers(query),
  });
}
