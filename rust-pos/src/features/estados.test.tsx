// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { ReactElement } from "react";
import { ToastProvider } from "../components/ui";
import { CashScreen } from "./cash/CashScreen";
import { DashboardScreen } from "./dashboard/DashboardScreen";
import { InventoryScreen } from "./inventory/InventoryScreen";
import { OrdersScreen } from "./orders/OrdersScreen";
import { PromotionsScreen } from "./promotions/PromotionsScreen";
import { SellScreen } from "./sell/SellScreen";
import { ReportsScreen } from "./reports/ReportsScreen";
import { SettingsScreen } from "./settings/SettingsScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("./auth/AuthContext", () => ({
  useAuth: () => ({ user: { id: "U1", username: "D", displayName: "D", role: "owner", permissions: ["gestionar_usuarios"] } }),
}));

const nada = async () => undefined;
const producto = {
  id: "1001", barcode: "7501", internal_code: "1001", name: "REFRESCO", category: "VARIOS", price_cents: 1800,
  cost_cents: null, unit: "PIEZA", stock_min_milli: 0, stock_milli: 10000, active: true, barcodes: [],
};
const PANTALLAS: [string, () => ReactElement][] = [
  ["Panel", () => <DashboardScreen />],
  ["Reportes", () => <ReportsScreen customers={[]} reload={nada} />],
  ["Pedidos", () => <OrdersScreen products={[]} customers={[]} reloadBootstrap={nada} />],
  ["Promociones", () => <PromotionsScreen products={[]} customers={[]} reloadBootstrap={nada} />],
  ["Inventario", () => <InventoryScreen products={[]} reload={nada} />],
  ["Ajustes", () => <SettingsScreen reload={nada} />],
];

const conProveedores = (hijo: ReactElement) => (
  <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
    <ToastProvider>{hijo}</ToastProvider>
  </QueryClientProvider>
);

const MOTIVO = "No se pudo leer la base de datos de la tienda.";
const PROHIBIDO = /TypeError|undefined|AppError|\[object Object\]|NaN/;

beforeEach(() => {
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("estados de carga y de error de cada pantalla", () => {
  for (const [nombre, pantalla] of PANTALLAS) {
    it(`${nombre}: mientras el núcleo tarda, la pantalla se pinta sin romperse`, async () => {
      // El núcleo responde tarde y vacío: antes de que llegue, ya hay algo en pantalla.
      vi.mocked(invoke).mockImplementation(() => new Promise((resolver) => setTimeout(() => resolver([]), 60)));
      const vista = render(conProveedores(pantalla()));
      expect(vista.container.textContent?.length ?? 0).toBeGreaterThan(0);
      expect(vista.container.textContent).not.toMatch(PROHIBIDO);
      // Se desmonta antes de que llegue la respuesta: aquí solo importa el primer pintado.
      vista.unmount();
      await act(async () => {
        await new Promise((r) => setTimeout(r, 120));
      });
    });

    it(`${nombre}: si el núcleo falla, el motivo se ve en español y la pantalla sigue en pie`, async () => {
      vi.mocked(invoke).mockImplementation(async () => {
        throw { code: "unknown_error", message: MOTIVO };
      });
      const vista = render(conProveedores(pantalla()));
      // Sea en el cuerpo de la pantalla o en un aviso flotante, el motivo tiene que leerse.
      await waitFor(() => expect(document.body.textContent).toContain(MOTIVO), { timeout: 2000 });
      expect(document.body.textContent).not.toMatch(PROHIBIDO);
      expect(vista.container.textContent?.length ?? 0).toBeGreaterThan(0);
    });
  }
});

describe("Inventario: una carga fallida no se confunde con una tienda vacía", () => {
  it("muestra el motivo, totales en «—» y se recupera al reintentar", async () => {
    let falla = true;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (falla && (cmd === "list_products" || cmd === "inventory_summary")) {
        throw { code: "unknown_error", message: MOTIVO };
      }
      if (cmd === "inventory_summary") return { count: 3, value_cents: 12_300, low: 0, oversold: 0 };
      return [];
    });
    const user = userEvent.setup();
    render(conProveedores(<InventoryScreen products={[]} reload={nada} />));
    const alerta = await screen.findByRole("alert");
    expect(alerta.textContent).toContain("No se pudo cargar el inventario");
    expect(alerta.textContent).toContain(MOTIVO);
    expect(screen.queryByText("Sin productos que mostrar")).toBeNull();
    expect(screen.queryByText("$0.00")).toBeNull();

    falla = false;
    await user.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByText("Sin productos que mostrar")).not.toBeNull();
    expect(await screen.findByText("$123.00")).not.toBeNull();
  });
});

describe("Caja: un historial que no carga no se confunde con «sin cortes»", () => {
  it("muestra el motivo y se recupera al reintentar", async () => {
    let falla = true;
    const corte = { session_id: "S1", device_id: "D", opened_at: 1_799_900_000_000, closed_at: 1_799_928_000_000, opening_cents: 50_000, declared_cents: 60_000, expected_cents: 60_000, difference_cents: 0, note: null };
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd !== "list_cash_closes") return null;
      if (falla) throw { code: "unknown_error", message: MOTIVO };
      return [corte];
    });
    const user = userEvent.setup();
    render(conProveedores(<CashScreen cash={{ open: false, last: null }} reload={nada} />));
    await user.click(screen.getByRole("button", { name: /Historial de cortes/ }));
    const alerta = await screen.findByRole("alert");
    expect(alerta.textContent).toContain("No se pudo cargar el historial de cortes");
    expect(alerta.textContent).toContain(MOTIVO);
    expect(screen.queryByText("Sin cortes registrados")).toBeNull();

    falla = false;
    await user.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByText(/Corte cerrado/)).not.toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("sin cortes y sin fallo sí dice que no hay ninguno", async () => {
    vi.mocked(invoke).mockImplementation(async () => []);
    const user = userEvent.setup();
    render(conProveedores(<CashScreen cash={{ open: false, last: null }} reload={nada} />));
    await user.click(screen.getByRole("button", { name: /Historial de cortes/ }));
    expect(await screen.findByText("Sin cortes registrados")).not.toBeNull();
  });
});

describe("Vender: si falla la búsqueda de un código, se dice por qué", () => {
  it("el aviso trae el motivo del núcleo y no deja producto en el carrito", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "matches_by_code") throw { code: "unknown_error", message: MOTIVO };
      return null;
    });
    const user = userEvent.setup();
    render(conProveedores(<SellScreen products={[]} customers={[]} reload={nada} ticket={{ businessName: "T", footer: "G" }} />));
    await user.type(await screen.findByLabelText("Buscar producto"), "8431{Enter}");
    expect(await screen.findByText(`No se pudo buscar el código: ${MOTIVO}`)).not.toBeNull();
    expect(screen.queryByText("Sin producto para: 8431")).toBeNull();
  });
});

describe("Vender: si no se pueden leer los carritos guardados, no se pisan", () => {
  it("avisa, deja vender y no guarda encima de lo que había", async () => {
    const guardados: string[] = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_pending_cart") throw { code: "unknown_error", message: MOTIVO };
      if (cmd === "save_pending_cart") {
        guardados.push(JSON.stringify(args));
        return { ok: true };
      }
      if (cmd === "matches_by_code") return [producto];
      if (cmd === "quote_cart") {
        return { lines: [{ productId: "1001", unit: "PIEZA", qtyMilli: 1000, unitPriceCents: 1800, grossCents: 1800, discountCents: 0, subtotalCents: 1800, promoName: null, cartDiscountAllocatedCents: 0, netCents: 1800 }], grossCents: 1800, totalCents: 1800, subtotalCents: 1800 };
      }
      return null;
    });
    const user = userEvent.setup();
    render(conProveedores(<SellScreen products={[producto]} customers={[]} reload={nada} ticket={{ businessName: "T", footer: "G" }} />));
    expect(await screen.findByText(/No se pudieron recuperar los carritos guardados/)).not.toBeNull();

    // Se puede seguir vendiendo: el producto entra y se cotiza.
    await user.type(await screen.findByLabelText("Buscar producto"), "1001{Enter}");
    expect((await screen.findAllByText("REFRESCO")).length).toBeGreaterThan(0);
    await waitFor(() => expect(screen.getByRole("group", { name: "Total a cobrar" }).textContent).toContain("$18.00"));
    // Pero nada se guarda sobre el carrito que no se pudo leer.
    expect(guardados).toEqual([]);
  });
});

describe("Inventario: si no se pueden revisar los conflictos, no se afirma que no hay", () => {
  it("muestra el motivo en la pestaña de conflictos y se recupera al reintentar", async () => {
    let falla = true;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "list_code_conflicts") {
        if (falla) throw { code: "unknown_error", message: MOTIVO };
        return [{ barcode: "7501", product_count: 2 }];
      }
      if (cmd === "inventory_summary") return { count: 1, value_cents: 0, low: 0, oversold: 0 };
      return [];
    });
    const user = userEvent.setup();
    render(conProveedores(<InventoryScreen products={[]} reload={nada} />));
    await user.click(await screen.findByRole("button", { name: /Conflictos/ }));
    const alerta = await screen.findByRole("alert");
    expect(alerta.textContent).toContain("No se pudieron revisar los códigos en conflicto");
    expect(alerta.textContent).toContain(MOTIVO);
    expect(screen.queryByText("Sin conflictos")).toBeNull();

    falla = false;
    await user.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByText("7501")).not.toBeNull();
  });
});
