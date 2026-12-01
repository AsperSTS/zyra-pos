/**
 * Pantallas que se cargan bajo demanda. Vender va en el paquete principal (es la que abre
 * primero); las demás se bajan en su propio archivo y se precargan cuando el equipo está
 * libre, para que cambiar de pestaña no espere al disco del i5-2400.
 */
import { lazy } from "react";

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

export const InventoryScreen = lazy(loaders.inventario);
export const OrdersScreen = lazy(loaders.pedidos);
export const PromotionsScreen = lazy(loaders.promociones);
export const CustomersScreen = lazy(loaders.clientes);
export const CashScreen = lazy(loaders.caja);
export const ReportsScreen = lazy(loaders.reportes);
export const DashboardScreen = lazy(loaders.panel);
export const SettingsScreen = lazy(loaders.ajustes);

/** Baja el código de todas las pantallas en segundo plano, una por una, sin saturar equipos de 2 núcleos. */
export function preloadScreens(): () => void {
  let cancelled = false;
  const run = async () => {
    for (const load of Object.values(loaders)) {
      if (cancelled) return;
      await load().catch(() => undefined);
      await new Promise<void>((resolve) => window.setTimeout(resolve, 150));
    }
  };
  let idleHandle: number | undefined;
  const timer = window.setTimeout(() => {
    if (cancelled) return;
    if (window.requestIdleCallback) {
      idleHandle = window.requestIdleCallback(() => void run());
    } else {
      void run();
    }
  }, 1200);
  return () => {
    cancelled = true;
    window.clearTimeout(timer);
    if (idleHandle !== undefined && window.cancelIdleCallback) window.cancelIdleCallback(idleHandle);
  };
}
