/**
 * Pantallas que se cargan bajo demanda. Vender va en el paquete principal (es la que abre
 * primero); las demás se bajan en su propio archivo y se precargan al iniciar sesión o al
 * pasar el cursor por la barra lateral, junto con su consulta inicial.
 */
import { lazy } from "react";
import type { QueryClient } from "@tanstack/react-query";
import { api } from "./api";
import { dayEnd, dayStart } from "./lib/format";

const loaders = {
  inventario: () => import("./features/inventory").then((m) => ({ default: m.InventoryScreen })),
  pedidos: () => import("./features/orders").then((m) => ({ default: m.OrdersScreen })),
  promociones: () => import("./features/promotions").then((m) => ({ default: m.PromotionsScreen })),
  clientes: () => import("./features/customers").then((m) => ({ default: m.CustomersScreen })),
  caja: () => import("./features/cash").then((m) => ({ default: m.CashScreen })),
  reportes: () => import("./features/reports").then((m) => ({ default: m.ReportsScreen })),
  panel: () => import("./features/dashboard").then((m) => ({ default: m.DashboardScreen })),
  ajustes: () => import("./features/settings").then((m) => ({ default: m.SettingsScreen })),
};

export type ScreenTab = keyof typeof loaders;

export const InventoryScreen = lazy(loaders.inventario);
export const OrdersScreen = lazy(loaders.pedidos);
export const PromotionsScreen = lazy(loaders.promociones);
export const CustomersScreen = lazy(loaders.clientes);
export const CashScreen = lazy(loaders.caja);
export const ReportsScreen = lazy(loaders.reportes);
export const DashboardScreen = lazy(loaders.panel);
export const SettingsScreen = lazy(loaders.ajustes);

function isScreenTab(tab: string): tab is ScreenTab {
  return tab in loaders;
}

/** Precarga la consulta inicial de pantallas con datos propios para evitar esperas al abrirlas. */
async function prefetchScreenData(tab: ScreenTab, queryClient: QueryClient): Promise<void> {
  switch (tab) {
    case "inventario":
      await Promise.all([
        queryClient.prefetchInfiniteQuery({
          queryKey: ["products", { query: "", filter: "", limit: 50 }],
          queryFn: () => api.listProducts("", false, 50, null, ""),
          initialPageParam: null as string | null,
        }),
        queryClient.prefetchQuery({
          queryKey: ["products", "summary"],
          queryFn: () => api.inventorySummary(),
        }),
      ]);
      break;
    case "pedidos":
      await queryClient.prefetchQuery({
        queryKey: ["orders"],
        queryFn: () => api.listOrders(),
      });
      break;
    case "promociones":
      await queryClient.prefetchQuery({
        queryKey: ["promotions"],
        queryFn: () => api.listPromotions(),
      });
      break;
    case "reportes":
      await Promise.all([
        queryClient.prefetchQuery({
          queryKey: ["sales-months"],
          queryFn: () => api.salesMonths(),
          staleTime: 5 * 60_000,
        }),
        queryClient.prefetchQuery({
          queryKey: ["reports", "hoy", ""],
          queryFn: async () => {
            const [from, to] = [dayStart(), dayEnd()];
            const [report, sales] = await Promise.all([
              api.report(from, to),
              api.listSales(from, to, 100),
            ]);
            return { report, sales };
          },
        }),
      ]);
      break;
    default:
      break;
  }
}

/** Precarga inmediatamente el módulo y los datos iniciales de una pantalla (al pasar cursor/foco). */
export function preloadScreen(tab: string, queryClient?: QueryClient): void {
  if (!isScreenTab(tab)) return;
  void loaders[tab]().catch(() => undefined);
  if (queryClient) {
    void prefetchScreenData(tab, queryClient).catch(() => undefined);
  }
}

/** Baja módulos y datos iniciales en segundo plano poco después de abrir sesión. */
export function preloadScreens(
  queryClient: QueryClient,
  allowedTabs?: readonly string[],
): () => void {
  let cancelled = false;
  const tabs: ScreenTab[] = allowedTabs
    ? allowedTabs.filter(isScreenTab)
    : (Object.keys(loaders) as ScreenTab[]);

  const run = async () => {
    // Primero módulos en pares para no saturar equipos de 2 núcleos.
    for (let i = 0; i < tabs.length; i += 2) {
      if (cancelled) return;
      const batch = tabs.slice(i, i + 2);
      await Promise.all(batch.map((t) => loaders[t]().catch(() => undefined)));
      await new Promise<void>((resolve) => window.setTimeout(resolve, 20));
    }
    // Luego consultas iniciales de pantallas que no vienen en bootstrap.
    for (const tab of tabs) {
      if (cancelled) return;
      await prefetchScreenData(tab, queryClient).catch(() => undefined);
      await new Promise<void>((resolve) => window.setTimeout(resolve, 25));
    }
  };

  const timer = window.setTimeout(() => {
    if (!cancelled) void run();
  }, 80);

  return () => {
    cancelled = true;
    window.clearTimeout(timer);
  };
}
