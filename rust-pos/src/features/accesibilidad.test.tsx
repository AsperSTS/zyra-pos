// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Customer, Product } from "../bindings";
import { ToastProvider } from "../components/ui";
import { DashboardScreen } from "./dashboard/DashboardScreen";
import { PromotionsScreen } from "./promotions/PromotionsScreen";
import { ReportsScreen } from "./reports/ReportsScreen";
import { CashScreen } from "./cash/CashScreen";
import { CustomersScreen } from "./customers/CustomersScreen";
import { InventoryScreen } from "./inventory/InventoryScreen";
import { OrdersScreen } from "./orders/OrdersScreen";
import { NewPromotionModal } from "./promotions/NewPromotionModal";
import { SellScreen } from "./sell/SellScreen";
import { SettingsScreen } from "./settings/SettingsScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("./auth/AuthContext", () => ({
  useAuth: () => ({ user: { id: "U1", username: "dueño", displayName: "Dueño", role: "owner", permissions: ["gestionar_usuarios"] } }),
}));

const cliente: Customer = { id: "C1", name: "María López", phone: "5551234567", note: "", balance_cents: 15000, last_sale: null };
const producto: Product = {
  id: "1001", barcode: "7501", internal_code: "1001", name: "REFRESCO", category: "VARIOS", price_cents: 1800,
  cost_cents: null, unit: "PIEZA", stock_min_milli: 0, stock_milli: 10000, active: true, barcodes: [],
};

const metrica = (value: number, previous: number) => ({ value, previous, changePct: previous > 0 ? ((value - previous) / previous) * 100 : null });
const panel = {
  window: { start: 0, end: 1, previousStart: 0, previousEnd: 1 },
  revenue: metrica(120000, 100000), tickets: metrica(12, 10), avgTicket: metrica(10000, 10000), itemsMilli: 30000,
  profit: metrica(40000, 30000), marginPct: 33, costCoveragePct: 100, grossRevenueCents: 125000, refundsCents: 5000, comparable: true,
  series: [{ label: "Lun", valueCents: 50000, isCurrent: false }, { label: "Mar", valueCents: 70000, isCurrent: true }],
  categories: [{ name: "BEBIDAS", revenueCents: 90000, sharePct: 75 }],
  topProducts: [{ productId: "1001", name: "REFRESCO", qtyMilli: 20000, revenueCents: 36000, profitCents: 10000 }],
  payments: [{ method: "efectivo", totalCents: 100000, sharePct: 83 }, { method: "tarjeta", totalCents: 20000, sharePct: 17 }],
  busiestHour: "13:00", alerts: [{ key: "low", severity: "warn", title: "Stock bajo", detail: "2 productos bajo mínimo" }],
};
const informe = {
  tickets: 12, total_cents: 120000, discount_cents: 0, paid_cents: 120000, profit_cents: 40000, expenses_cents: 10000, net_cents: 30000, average_ticket_cents: 10000,
  top_products: [{ product_id: "1001", name: "REFRESCO", qty_milli: 20000, total_cents: 36000 }],
  by_method: [{ method: "efectivo", count: 10, total_cents: 100000 }],
  by_day: [{ day: "2026-11-10", count: 12, total_cents: 120000 }],
};
const promociones = [
  { id: "PR1", name: "2x1 Refrescos", kind: "n_por_m", rulePayload: { buy: 2, pay: 1 }, startAt: null, endAt: null, endedAt: null, isActive: true, createdAt: 1_799_928_000_000, productIds: ["1001"] },
  { id: "PR2", name: "Mayoreo viejo", kind: "wholesale", rulePayload: { min_qty_milli: 5000, wholesale_price_cents: 1500 }, startAt: null, endAt: null, endedAt: 1_799_999_000_000, isActive: false, createdAt: 1_799_900_000_000, productIds: [] },
];

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd === "sync_status")
      return { device: { id: "D1", name: "Caja 1", short_code: "A1B2", events: 1, data_dir: "/d" }, port: 1, ip: "1.1.1.1", token: "t", peers: [], heads: [], conflicts: 0 };
    if (cmd === "get_printer_settings")
      return { enabled: false, connectionType: "none", ip: "", port: 9100, paperWidth: "58mm", openDrawerOnSale: false, autoPrintOnSale: false };
    if (cmd === "inventory_summary") return { count: 1, value_cents: 0, low: 0, oversold: 0 };
    if (cmd === "matches_by_code") return [producto];
    if (cmd === "quote_cart") {
      return {
        lines: [{ productId: "1001", unit: "PIEZA", qtyMilli: 1000, unitPriceCents: 1800, grossCents: 1800, discountCents: 0, subtotalCents: 1800, promoName: null, cartDiscountAllocatedCents: 0, netCents: 1800 }],
        grossCents: 1800, totalCents: 1800, subtotalCents: 1800,
      };
    }
    if (cmd === "list_cash_closes") return [];
    if (cmd === "dashboard") return panel;
    if (cmd === "insights") return [{ title: "Quedan pocas piezas", detail: "REFRESCO se acaba en 2 días", action: "Reponer", severity: "atencion", icon: "box", impactCents: 5000 }];
    if (cmd === "seasons") return { months: [], completeMonths: 0, normalMonthCents: 0, notes: ["Todavía no hay un mes completo de ventas para comparar."] };
    if (cmd === "report") return informe;
    if (cmd === "list_sales") return [];
    if (cmd === "list_promotions") return promociones;
    if (cmd === "list_orders" || cmd === "list_products" || cmd === "list_code_conflicts") return [];
    return null;
  });
});
afterEach(cleanup);

const conProveedores = (children: ReactNode) => (
  <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
    <ToastProvider>{children}</ToastProvider>
  </QueryClientProvider>
);

/** Reglas que jsdom no puede evaluar (necesitan estilos calculados o la página completa). */
const SIN_LAYOUT = ["color-contrast", "region", "scrollable-region-focusable", "landmark-one-main", "page-has-heading-one"];

async function violaciones(): Promise<string[]> {
  const result = await axe.run(document.body, { rules: Object.fromEntries(SIN_LAYOUT.map((id) => [id, { enabled: false }])) });
  return result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`);
}

describe("accesibilidad (axe-core sobre las pantallas)", () => {
  it("la guarda detecta un botón sin nombre y un campo sin etiqueta", async () => {
    render(
      <div>
        <button type="button" />
        <input type="text" />
        <img src="x.png" />
      </div>,
    );
    const encontradas = (await violaciones()).map((v) => v.split(":")[0]);
    expect(encontradas).toEqual(expect.arrayContaining(["button-name", "label", "image-alt"]));
  });

  it("Clientes y su formulario", async () => {
    const user = userEvent.setup();
    render(conProveedores(<CustomersScreen customers={[cliente]} reload={async () => undefined} />));
    expect(await violaciones()).toEqual([]);
    await user.click(screen.getAllByRole("button", { name: /Nuevo cliente/ })[0]!);
    expect(await violaciones()).toEqual([]);
  });

  it("Abono de un cliente", async () => {
    const user = userEvent.setup();
    render(conProveedores(<CustomersScreen customers={[cliente]} reload={async () => undefined} />));
    await user.click(screen.getByRole("button", { name: /Abonar/ }));
    expect(await violaciones()).toEqual([]);
  });

  it("Inventario", async () => {
    render(conProveedores(<InventoryScreen products={[producto]} reload={async () => undefined} />));
    await screen.findByText("Inventario");
    expect(await violaciones()).toEqual([]);
  });

  it("Pedidos", async () => {
    render(conProveedores(<OrdersScreen products={[producto]} customers={[cliente]} reloadBootstrap={async () => undefined} />));
    await screen.findByText("Sin pedidos registrados");
    expect(await violaciones()).toEqual([]);
  });

  it("Asistente de promociones", async () => {
    render(conProveedores(<NewPromotionModal open products={[producto]} customers={[cliente]} onClose={() => undefined} onCreated={async () => undefined} />));
    expect(await violaciones()).toEqual([]);
  });

  it("Ajustes, todas las secciones", async () => {
    const user = userEvent.setup();
    render(conProveedores(<SettingsScreen reload={async () => undefined} />));
    for (const nombre of ["General", "Equipos", "Impresión", "Datos y respaldo", "Mantenimiento"]) {
      await user.click(screen.getByRole("tab", { name: nombre }));
      expect(await violaciones(), nombre).toEqual([]);
    }
  });

  it("Vender con un producto en el carrito y con el cobro abierto", async () => {
    const user = userEvent.setup();
    render(
      conProveedores(
        <SellScreen products={[producto]} customers={[cliente]} reload={async () => undefined} ticket={{ businessName: "Tienda", footer: "Gracias" }} />,
      ),
    );
    expect(await violaciones()).toEqual([]);
    await user.type(await screen.findByLabelText("Buscar producto"), "1001{Enter}");
    await screen.findAllByText("REFRESCO");
    expect(await violaciones()).toEqual([]);
    await user.click(screen.getByRole("button", { name: /Cobrar \(F5\)/ }));
    await screen.findByLabelText("Efectivo recibido en mano");
    expect(await violaciones()).toEqual([]);
  });

  it("Caja abierta y cerrada, con sus ventanas", async () => {
    const user = userEvent.setup();
    const cerrada = { open: false as const, last: null };
    render(conProveedores(<CashScreen cash={cerrada} reload={async () => undefined} />));
    expect(await violaciones()).toEqual([]);
    await user.click(screen.getAllByRole("button", { name: /Abrir caja/ })[0]!);
    expect(await violaciones()).toEqual([]);
    cleanup();

    const abierta = {
      open: true as const,
      session: { id: "S1", opened_at: 1_799_928_000_000, opening_cents: 50000 },
      cash_sales_cents: 0, moves_in_cents: 0, moves_out_cents: 0, expected_cents: 50000, sales_count: 0, moves: [],
    };
    render(conProveedores(<CashScreen cash={abierta} reload={async () => undefined} />));
    expect(await violaciones()).toEqual([]);
    await user.click(screen.getByRole("button", { name: /Cerrar caja|Cerrar turno/ }));
    expect(await violaciones()).toEqual([]);
  });

  it("Panel con datos, avisos y sin temporadas", async () => {
    render(conProveedores(<DashboardScreen />));
    await screen.findByText("Stock bajo");
    // La severidad del aviso sale traducida, con su acento.
    expect(await screen.findByText("Atención")).not.toBeNull();
    expect(screen.queryByText("atencion")).toBeNull();
    expect(await violaciones()).toEqual([]);
  });

  it("Reportes con datos", async () => {
    render(conProveedores(<ReportsScreen customers={[cliente]} reload={async () => undefined} />));
    await screen.findAllByText("REFRESCO");
    expect(await violaciones()).toEqual([]);
  });

  it("Promociones activas y finalizadas, con el asistente de finalizar", async () => {
    const user = userEvent.setup();
    render(conProveedores(<PromotionsScreen products={[producto]} customers={[cliente]} reloadBootstrap={async () => undefined} />));
    await screen.findByText("2x1 Refrescos");
    expect(await violaciones()).toEqual([]);
    await user.click(screen.getByRole("button", { name: "finalizadas" }));
    expect(await screen.findByText("Mayoreo viejo")).not.toBeNull();
    expect(screen.queryByText("2x1 Refrescos")).toBeNull();
    expect(await violaciones()).toEqual([]);
  });
});
