// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ToastProvider } from "../../components/ui";
import { ReportsScreen } from "./ReportsScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

const informe = {
  tickets: 2, total_cents: 30_000, discount_cents: 0, paid_cents: 30_000, profit_cents: 9_000, expenses_cents: 4_000,
  net_cents: 5_000, average_ticket_cents: 15_000,
  top_products: [{ product_id: "P1", name: "REFRESCO", qty_milli: 20_000, total_cents: 36_000 }],
  by_method: [{ method: "efectivo", count: 1, total_cents: 20_000 }, { method: "mixto", count: 1, total_cents: 10_000 }],
  by_day: [{ day: "2026-11-10", count: 2, total_cents: 30_000 }],
};
const ventas = [
  { id: "S1", folio: "AB12-00001", device_id: "D", created_at: 1_799_928_000_000, subtotal_cents: 20_000, discount_cents: 0, total_cents: 20_000, paid_cents: 20_000, change_cents: 0, payment_method: "efectivo", customer_id: null, status: "cerrada", note: "", cancel_reason: "", items: 2, summary: null },
  { id: "S2", folio: "AB12-00002", device_id: "D", created_at: 1_799_928_100_000, subtotal_cents: 10_000, discount_cents: 0, total_cents: 10_000, paid_cents: 10_000, change_cents: 0, payment_method: "mixto", customer_id: null, status: "cancelada", note: "", cancel_reason: "error", items: 1, summary: null },
];
const detalle = {
  id: "S1", folio: "AB12-00001", device_id: "D", created_at: 1_799_928_000_000, subtotal_cents: 20_000, discount_cents: 0, total_cents: 20_000,
  paid_cents: 20_000, change_cents: 0, payment_method: "efectivo", customer_id: null, status: "cerrada", note: "", cancel_reason: "",
  items: [{ id: "I1", product_id: "P1", code: "1", name: "REFRESCO", qty_milli: 2_000, unit_price_cents: 10_000, unit_cost_cents: null, discount_cents: 0, subtotal_cents: 20_000, promo_id: null, promo_name: null }],
};

function abrir(respuestas: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (respuestas[cmd]) return respuestas[cmd](a);
    if (cmd === "report") return informe;
    if (cmd === "list_sales") return ventas;
    if (cmd === "get_sale") return detalle;
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ToastProvider>
        <ReportsScreen customers={[]} reload={async () => undefined} ticket={{ businessName: "Tienda de Prueba", footer: "Vuelva pronto" }} />
      </ToastProvider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Reportes: periodo, tickets y detalle", () => {
  it("muestra las cifras del núcleo y los tickets con su forma de pago traducida", async () => {
    abrir();
    expect(await screen.findByText("$300.00")).not.toBeNull(); // total vendido
    expect(screen.getByText("Gastos: $40.00")).not.toBeNull();
    expect(screen.getByText("AB12-00001")).not.toBeNull();
    expect(screen.getByText("Cancelada")).not.toBeNull();
    expect(screen.getAllByText("Pago mixto").length).toBeGreaterThan(0);
    expect(screen.queryByText(/NaN|undefined/)).toBeNull();
  });

  it("cada periodo pide al núcleo su propio rango y marca el elegido", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("$300.00");
    const hoy = calls.filter((c) => c.cmd === "report").slice(-1)[0]?.args as { from: number; to: number };
    expect(hoy.to - hoy.from).toBeLessThan(86_400_000);

    await user.click(screen.getByRole("button", { name: "7 días" }));
    await waitFor(() => {
      const ultimo = calls.filter((c) => c.cmd === "report").slice(-1)[0]?.args as { from: number; to: number };
      expect(ultimo.to - ultimo.from).toBeGreaterThan(5 * 86_400_000);
    });
    expect(screen.getByRole("button", { name: "7 días" }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("button", { name: "Hoy" }).getAttribute("aria-pressed")).toBe("false");

    await user.click(screen.getByRole("button", { name: "Todo" }));
    await waitFor(() => {
      const ultimo = calls.filter((c) => c.cmd === "report").slice(-1)[0]?.args as { from: number };
      expect(ultimo.from).toBe(0);
    });
  });

  it("abrir un ticket muestra su detalle con el nombre del negocio", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(await screen.findByRole("button", { name: /AB12-00001/ }));
    expect(await screen.findByText("Tienda de Prueba")).not.toBeNull();
    expect(calls.find((c) => c.cmd === "get_sale")?.args).toEqual({ id: "S1" });
  });

  it("si no se puede abrir el ticket, lo dice", async () => {
    const user = userEvent.setup();
    abrir({ get_sale: () => { throw { code: "unknown_error", message: "No se pudo leer el ticket." }; } });
    await user.click(await screen.findByRole("button", { name: /AB12-00001/ }));
    expect(await screen.findByText("No se pudo leer el ticket.")).not.toBeNull();
  });

  it("si el reporte no carga, lo dice en la pantalla y deja reintentar", async () => {
    let falla = true;
    const user = userEvent.setup();
    abrir({
      report: () => {
        if (falla) throw { code: "unknown_error", message: "No se pudo calcular el reporte." };
        return informe;
      },
    });
    const alerta = await screen.findByRole("alert");
    expect(alerta.textContent).toContain("No se pudo calcular el reporte.");
    falla = false;
    await user.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByText("$300.00")).not.toBeNull();
  });
});

describe("Reportes: periodo sin ventas", () => {
  beforeEach(() => vi.mocked(invoke).mockReset());
  afterEach(cleanup);

  it("con historia anterior ofrece ir al último mes con ventas y lo abre", async () => {
    const user = userEvent.setup();
    const vacio = { ...informe, tickets: 0, total_cents: 0, profit_cents: 0, expenses_cents: 0, net_cents: 0, average_ticket_cents: 0, top_products: [], by_method: [], by_day: [] };
    abrir({
      sales_months: () => [{ month: "2026-03", tickets: 40 }, { month: "2026-04", tickets: 17 }],
      // Hoy (un día) no tiene ventas; un mes completo sí.
      report: (a) => ((a.to as number) - (a.from as number) > 20 * 86_400_000 ? informe : vacio),
    });
    // Hoy no hay ventas: en lugar de tarjetas en cero se ofrece el último mes con ventas.
    const boton = await screen.findByRole("button", { name: "Ver el último mes con ventas" });
    expect(screen.queryByText("Utilidad neta")).toBeNull();
    await user.click(boton);
    await waitFor(() => expect(calls.some((c) => c.cmd === "report" && new Date(c.args.from as number).getMonth() === 3)).toBe(true));
  });
});
