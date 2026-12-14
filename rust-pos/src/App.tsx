import { Suspense, useCallback, useEffect, useRef, useState, useMemo } from "react";
import {
  AlertTriangle,
  BarChart3,
  ClipboardList,
  LayoutDashboard,
  LogOut,
  Package,
  RefreshCw,
  Settings as SettingsIcon,
  ShoppingCart,
  Tag,
  Users,
  Wallet,
} from "lucide-react";
import { api } from "./api";
import type { Bootstrap } from "./bindings";
import { ToastProvider, Button, LoadingScreen, cn } from "./components/ui";
import { ActivityToasts } from "./components/Activity";
import { MobileNav } from "./components/MobileNav";
import { moneyShort, roleLabel } from "./lib/format";
import { coalesce, keepUnchanged } from "./lib/loading";
import { invalidateScope, shouldReloadBootstrap, type ReloadScope } from "./lib/queryInvalidation";
import { rememberSection } from "./lib/settingsSection";
import { LinkBar } from "./features/link";
import { listen } from "@tauri-apps/api/event";
import { useQueryClient } from "@tanstack/react-query";
import { useAuth, LoginScreen, SetupWizard, StepUpHost } from "./features/auth";
import { SellScreen } from "./features/sell";
import { ScreenSkeleton } from "./components/Skeleton";
import { ScreenErrorBoundary } from "./components/ErrorBoundary";
import {
  CashScreen,
  CustomersScreen,
  DashboardScreen,
  InventoryScreen,
  OrdersScreen,
  PromotionsScreen,
  ReportsScreen,
  SettingsScreen,
  preloadScreen,
  preloadScreens,
} from "./screens";

type Tab = "panel" | "vender" | "inventario" | "pedidos" | "promociones" | "clientes" | "caja" | "reportes" | "ajustes";

/** `needs` es el permiso del rol que habilita la pantalla (solo para mostrarla; el backend valida de nuevo). */
const NAV: { id: Tab; label: string; short: string; icon: typeof ShoppingCart; needs: string }[] = [
  { id: "panel", label: "Panel", short: "Panel", icon: LayoutDashboard, needs: "vender" },
  { id: "vender", label: "Vender", short: "Vender", icon: ShoppingCart, needs: "vender" },
  { id: "inventario", label: "Inventario", short: "Inventario", icon: Package, needs: "alta_rapida_producto" },
  { id: "pedidos", label: "Pedidos", short: "Pedidos", icon: ClipboardList, needs: "vender" },
  { id: "promociones", label: "Promociones", short: "Promos", icon: Tag, needs: "cambiar_precio" },
  { id: "clientes", label: "Clientes", short: "Clientes", icon: Users, needs: "vender" },
  { id: "caja", label: "Caja", short: "Caja", icon: Wallet, needs: "abrir_caja" },
  { id: "reportes", label: "Reportes", short: "Reportes", icon: BarChart3, needs: "ver_reportes" },
  { id: "ajustes", label: "Ajustes", short: "Ajustes", icon: SettingsIcon, needs: "configuracion" },
];

export default function App() {
  const { user, needsSetup, loading: authLoading, logout } = useAuth();
  const [tab, setTab] = useState<Tab>("vender");
  const [data, setData] = useState<Bootstrap | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);

  const queryClient = useQueryClient();
  /** Cuándo empezó la última carga: un aviso recibido antes de eso ya quedó atendido. */
  const lastLoadStart = useRef(0);
  const hasData = useRef(false);
  const fetchBootstrap = useMemo(
    () =>
      coalesce(async () => {
        lastLoadStart.current = performance.now();
        try {
          const next = await api.bootstrap();
          hasData.current = true;
          // Lo que no cambió conserva su identidad: los carritos no se vuelven a cotizar ni
          // las listas a pintar por una recarga que trajo lo mismo.
          setData((prev) =>
            prev
              ? {
                  ...next,
                  products: keepUnchanged(prev.products, next.products),
                  customers: keepUnchanged(prev.customers, next.customers),
                }
              : next,
          );
          setError("");
        } catch (reason) {
          setError(String(reason));
        } finally {
          setLoading(false);
        }
      }),
    [],
  );
  const load = useCallback(
    async (scope: ReloadScope = "all") => {
      void invalidateScope(queryClient, scope);
      if (!hasData.current || shouldReloadBootstrap(scope)) {
        await fetchBootstrap();
      }
    },
    [queryClient, fetchBootstrap],
  );
  const reloaders = useMemo(
    () => ({
      sale: () => load("sale"),
      inventory: () => load("inventory"),
      customers: () => load("customers"),
      cash: () => load("cash"),
      orders: () => load("orders"),
      promotions: () => load("promotions"),
      settings: () => load("settings"),
    }),
    [load],
  );

  const userId = user?.id ?? null;

  // Los datos del negocio se piden solo con sesión: antes del PIN no se lee nada.
  useEffect(() => {
    if (!userId) {
      hasData.current = false;
      setData(null);
      setError("");
      setLoading(false);
      return;
    }
    setError("");
    setLoading(true);
    void load();
  }, [userId, load]);

  // Cuando cambian los datos (aquí o en otro equipo), la pantalla se recarga sola. El aviso
  // espera un instante: si la pantalla que guardó ya recargó después de recibirlo, esa carga
  // ya trae el cambio y no hace falta otra (antes cada venta cargaba todo dos y tres veces).
  useEffect(() => {
    if (!userId) return;
    const timers = new Set<number>();
    const unlisten = listen("data-changed", () => {
      const receivedAt = performance.now();
      const timer = window.setTimeout(() => {
        timers.delete(timer);
        if (lastLoadStart.current > receivedAt) return;
        void load();
      }, 120);
      timers.add(timer);
    });
    return () => {
      timers.forEach((timer) => window.clearTimeout(timer));
      void unlisten.then((stop) => stop());
    };
  }, [userId, load]);

  // Solo en desarrollo: el recorrido automático cambia de pantalla con una orden (ver devLog).
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const go = (event: Event) => {
      const next = (event as CustomEvent<{ tab?: string }>).detail?.tab;
      if (next && NAV.some((item) => item.id === next)) setTab(next as Tab);
    };
    window.addEventListener("zyra-dev", go);
    return () => window.removeEventListener("zyra-dev", go);
  }, []);

  // Solo se muestran las pantallas que el rol puede usar.
  const nav = useMemo(
    () => NAV.filter((item) => user?.permissions.includes(item.needs) ?? false),
    [user],
  );
  // Con sesión abierta y datos listos, el código y los datos iniciales se precargan en segundo plano.
  const hasBootstrapData = Boolean(data);
  const navIds = useMemo(() => nav.map((item) => item.id), [nav]);
  useEffect(() => {
    if (!userId || !hasBootstrapData) return;
    return preloadScreens(queryClient, navIds);
  }, [userId, hasBootstrapData, queryClient, navIds]);
  useEffect(() => {
    const first = nav[0];
    if (first && !nav.some((item) => item.id === tab)) {
      setTab(first.id);
    }
  }, [nav, tab]);

  // T4.5: Al volver a primer plano (especialmente en Android), forzar sincronización con los pares.
  useEffect(() => {
    if (!userId) return;
    const handleVisibility = () => {
      if (document.visibilityState === "visible") {
        void api.triggerSyncAll().catch(() => {});
        void load();
      }
    };
    document.addEventListener("visibilitychange", handleVisibility);
    return () => {
      document.removeEventListener("visibilitychange", handleVisibility);
    };
  }, [userId, load]);

  if (loading || authLoading || (user && !data && !error)) {
    return <LoadingScreen />;
  }

  if (needsSetup) {
    return <SetupWizard />;
  }

  if (!user) {
    return <LoginScreen />;
  }

  if (error || !data) {
    return (
      <div className="grid h-full place-items-center bg-ink px-6 text-paper">
        <div className="w-full max-w-md rounded-2xl border border-line bg-surface p-6 text-center">
          <div className="mx-auto grid h-12 w-12 place-items-center rounded-2xl border border-danger/30 bg-danger/10 text-danger">
            <AlertTriangle size={22} />
          </div>
          <h1 className="mt-3 text-base font-semibold">
            No se pudo abrir la app
          </h1>
          <p className="mt-1 text-xs leading-relaxed text-muted">
            {error || "No se pudo cargar la información de la tienda. Intente de nuevo."}
          </p>
          <Button className="mt-4" onClick={() => void load()}>
            <RefreshCw size={16} /> Reintentar
          </Button>
        </div>
      </div>
    );
  }

  const cashOpen = data.cash.open;
  const ticket = { businessName: data.business_name, footer: data.receipt_footer };
  const debt = data.customers.reduce(
    (sum, customer) => sum + Math.max(0, customer.balance_cents),
    0,
  );

  return (
    <ToastProvider>
      <ActivityToasts />
      <StepUpHost />
      <div className="flex h-full bg-ink text-paper">
        {/* Navegación de escritorio */}
        {/* Barra lateral oscura en ambos temas (marca): texto claro y el lima como acento. */}
        <aside className="hidden w-[220px] shrink-0 flex-col bg-rail text-white md:flex">
          <div className="flex items-center gap-2.5 px-5 py-5">
            <div className="grid h-9 w-9 place-items-center rounded-xl bg-accent text-rail">
              <ShoppingCart size={17} strokeWidth={2.5} />
            </div>
            <div>
              <div className="text-sm font-bold tracking-[0.14em]">ZYRA</div>
              <div className="text-xs uppercase tracking-wider text-rail-text">
                Punto de venta
              </div>
            </div>
          </div>

          <nav className="flex-1 space-y-1 px-3">
            {nav.map(({ id, label, icon: Icon }) => (
              <button
                key={id}
                onClick={() => setTab(id)}
                onMouseEnter={() => preloadScreen(id, queryClient)}
                onFocus={() => preloadScreen(id, queryClient)}
                className={cn(
                  "flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-[13px] font-semibold transition-colors",
                  tab === id ? "bg-white/10 text-white" : "text-rail-text hover:bg-white/5 hover:text-white",
                )}
              >
                <Icon size={17} className={tab === id ? "text-accent" : undefined} />
                {label}
                {id === "caja" && (
                  <span
                    className={cn(
                      "ml-auto h-1.5 w-1.5 rounded-full",
                      cashOpen ? "bg-accent" : "bg-white/25",
                    )}
                  />
                )}
                {id === "clientes" && debt > 0 && (
                  <span className="ml-auto text-xs tabular-nums text-amber-300" title="Total fiado por cobrar">
                    {moneyShort(debt)}
                  </span>
                )}
              </button>
            ))}
          </nav>

          <div className="border-t border-rail-line px-4 py-3.5">
            <div className="flex items-center justify-between">
              <div className="min-w-0 flex-1">
                <div className="truncate text-xs font-semibold text-white">
                  {user.name}
                </div>
                <div className="text-xs text-rail-text">
                  {roleLabel(user.role)} · {data.device.name}
                </div>
              </div>
              <button
                onClick={() => void logout()}
                title="Cerrar sesión"
                className="grid h-8 w-8 shrink-0 place-items-center rounded-lg text-rail-text hover:bg-white/5 hover:text-white"
              >
                <LogOut size={15} />
              </button>
            </div>
            <button
              type="button"
              onClick={() => setTab("caja")}
              onMouseEnter={() => preloadScreen("caja", queryClient)}
              onFocus={() => preloadScreen("caja", queryClient)}
              title="Ir a Caja"
              className="mt-2 flex w-full items-center gap-2 rounded-lg px-1 py-1 text-left text-xs font-semibold text-rail-text hover:bg-white/5 hover:text-white"
            >
              <span className={cn("h-2 w-2 shrink-0 rounded-full", cashOpen ? "bg-accent" : "bg-white/25")} aria-hidden="true" />
              {cashOpen ? "Caja abierta" : "Caja cerrada"}
              <span className="ml-auto font-mono font-normal">{data.device.short_code}</span>
            </button>
          </div>
        </aside>

        {/* Contenido */}
        <main className="safe-top flex min-w-0 flex-1 flex-col pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-0">
          <LinkBar
            onOpen={() => {
              rememberSection("equipos");
              setTab("ajustes");
            }}
          />
          {/* La llave reinicia la entrada suave en cada cambio de pestaña. */}
          <div key={tab} className="animate-screen-in flex min-h-0 flex-1 flex-col">
          <ScreenErrorBoundary>
          <Suspense fallback={<ScreenSkeleton />}>
          {tab === "vender" && (
            <SellScreen
              products={data.products}
              customers={data.customers}
              reload={reloaders.sale}
              ticket={ticket}
              canChangePrice={user.permissions.includes("cambiar_precio")}
            />
          )}
          {tab === "inventario" && (
            <InventoryScreen products={data.products} reload={reloaders.inventory} />
          )}
          {tab === "pedidos" && (
            <OrdersScreen
              products={data.products}
              customers={data.customers}
              reloadBootstrap={reloaders.orders}
            />
          )}
          {tab === "promociones" && (
            <PromotionsScreen
              products={data.products}
              customers={data.customers}
              reloadBootstrap={reloaders.promotions}
            />
          )}
          {tab === "clientes" && (
            <CustomersScreen customers={data.customers} reload={reloaders.customers} />
          )}
          {tab === "caja" && (
            <CashScreen cash={data.cash} reload={reloaders.cash} />
          )}
          {tab === "panel" && <DashboardScreen />}
          {tab === "reportes" && (
            <ReportsScreen customers={data.customers} reload={reloaders.sale} ticket={ticket} />
          )}
          {tab === "ajustes" && <SettingsScreen reload={reloaders.settings} />}
          </Suspense>
          </ScreenErrorBoundary>
          </div>
        </main>

        {/* Navegación móvil: lo de todos los días en la barra y Vender del lado del pulgar derecho;
            el resto en "Más". */}
        <MobileNav items={nav} primary={["inventario", "clientes", "caja", "vender"]} current={tab} onSelect={setTab} />
      </div>
    </ToastProvider>
  );
}
