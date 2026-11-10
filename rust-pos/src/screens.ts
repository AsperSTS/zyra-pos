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

/** Baja el código de todas las pantallas en segundo plano, una por una. */
export function preloadScreens(): () => void {
  let cancelled = false;
  const run = async () => {
    for (const load of Object.values(loaders)) {
      if (cancelled) return;
      await load().catch(() => undefined);
    }
  };
  const idle = window.requestIdleCallback ?? ((cb: () => void) => window.setTimeout(cb, 800));
  const handle = idle(() => void run());
  return () => {
    cancelled = true;
    if (window.cancelIdleCallback && typeof handle === "number") window.cancelIdleCallback(handle);
  };
}
