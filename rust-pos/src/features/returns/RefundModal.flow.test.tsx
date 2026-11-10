// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ToastProvider } from "../../components/ui";
import { RefundModal } from "./RefundModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

const venta = {
  saleId: "S1",
  folio: "AB12-00007",
  createdAt: 1_799_928_000_000,
  totalCents: 7_000,
  paymentMethod: "efectivo",
  customerId: null,
  customerName: "",
  refundedTotalCents: 0,
  lines: [
    { saleItemId: "I1", productId: "P1", name: "COCA-COLA 600 ML", qtyMilli: 2_000, availableQtyMilli: 2_000, unitPriceCents: 2_200, paidCents: 4_400, availableAmountCents: 4_400 },
    { saleItemId: "I2", productId: "P2", name: "GALLETAS", qtyMilli: 1_000, availableQtyMilli: 0, unitPriceCents: 2_600, paidCents: 2_600, availableAmountCents: 0 },
  ],
};

function abrir(onSaved = vi.fn(), onClose = vi.fn()) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "get_sale_for_return") return venta;
    if (cmd === "register_refund") return { refundId: "R1", saleId: "S1", totalCents: 2_200, creditCents: 0, cashCents: 2_200, method: "efectivo" };
    return null;
  });
  const vista = render(
    <ToastProvider>
      <RefundModal open saleId="S1" onClose={onClose} onSaved={onSaved} />
    </ToastProvider>,
  );
  return { onSaved, onClose, vista };
}

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Devolución de mercancía: flujo completo", () => {
  it("muestra la venta, marca lo ya devuelto y no deja reembolsar sin elegir cantidad", async () => {
    abrir();
    expect(await screen.findByText("COCA-COLA 600 ML")).not.toBeNull();
    expect(screen.getByText("Ticket AB12-00007 · Total original $70.00")).not.toBeNull();
    expect(screen.getByText("GALLETAS (Devuelto en su totalidad)")).not.toBeNull();
    expect((screen.getByRole("button", { name: /Reembolsar \$0\.00/ }) as HTMLButtonElement).disabled).toBe(true);
    // Sin claves de regla ni jerga interna en el título.
    expect(screen.queryByText(/R3\d/)).toBeNull();
  });

  it("devolver una pieza reembolsa lo proporcional y reingresa al inventario", async () => {
    const user = userEvent.setup();
    const { onSaved, onClose } = abrir();
    await screen.findByText("COCA-COLA 600 ML");
    await user.type(screen.getByLabelText("Devolver COCA-COLA 600 ML"), "1");
    // $44.00 pagados por 2 piezas: una pieza son $22.00.
    expect(await screen.findByText("Reembolso: $22.00")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Reembolsar $22.00" }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "register_refund")).toBe(true));
    expect(calls.find((c) => c.cmd === "register_refund")?.args.input).toEqual({
      saleId: "S1",
      items: [{ saleItemId: "I1", qtyMilli: 1_000, restock: true }],
      reason: "arrepentimiento",
      reasonCode: "arrepentimiento",
    });
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(onClose).toHaveBeenCalled();
    expect(await screen.findByText("Devolución por $22.00 registrada")).not.toBeNull();
  });

  it("no deja devolver más de lo que queda por devolver", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("COCA-COLA 600 ML");
    await user.type(screen.getByLabelText("Devolver COCA-COLA 600 ML"), "5");
    expect(await screen.findByRole("button", { name: "Reembolsar $44.00" })).not.toBeNull();
  });

  it("si es producto dañado se puede no reingresar y el motivo viaja al núcleo", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("COCA-COLA 600 ML");
    await user.type(screen.getByLabelText("Devolver COCA-COLA 600 ML"), "1");
    await user.click(await screen.findByRole("checkbox", { name: /Reingresar al inventario/ }));
    await user.selectOptions(screen.getByLabelText("Motivo de la devolución"), "defecto");
    await user.type(screen.getByPlaceholderText("Detalles de la devolución"), "Botella rota");
    await user.click(screen.getByRole("button", { name: /Reembolsar/ }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "register_refund")).toBe(true));
    expect(calls.find((c) => c.cmd === "register_refund")?.args.input).toMatchObject({
      items: [{ saleItemId: "I1", qtyMilli: 1_000, restock: false }],
      reason: "Botella rota",
      reasonCode: "defecto",
    });
  });

  it("si el núcleo rechaza la devolución, muestra el motivo y deja la ventana abierta", async () => {
    const user = userEvent.setup();
    const { onClose, onSaved } = abrir();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_sale_for_return") return venta;
      // Así rechaza el núcleo real: un objeto con código y mensaje.
      throw { code: "unknown_error", message: "Se requiere una caja abierta para devolver efectivo." };
    });
    await screen.findByText("COCA-COLA 600 ML");
    await user.type(screen.getByLabelText("Devolver COCA-COLA 600 ML"), "1");
    await user.click(screen.getByRole("button", { name: /Reembolsar/ }));
    expect(await screen.findByText("Se requiere una caja abierta para devolver efectivo.")).not.toBeNull();
    expect(onSaved).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("sin problemas de accesibilidad", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("COCA-COLA 600 ML");
    await user.type(screen.getByLabelText("Devolver COCA-COLA 600 ML"), "1");
    const resultado = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
    expect(resultado.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
  });
});

describe("Historial de devoluciones", () => {
  it("lista cada devolución con la forma de pago en español y sin símbolos técnicos", async () => {
    const { RefundsListModal } = await import("./RefundsListModal");
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "list_refunds"
        ? [
            { refundId: "R1", saleId: "S1", folio: "AB12-00007", createdAt: 1_799_928_000_000, amountCents: 2_200, method: "efectivo", note: "" },
            { refundId: "R2", saleId: "S2", folio: "", createdAt: 1_799_928_100_000, amountCents: 5_000, method: "mixto", note: "Botella rota" },
          ]
        : null,
    );
    render(<RefundsListModal open onClose={() => undefined} />);
    expect(await screen.findByText("Ticket AB12-00007")).not.toBeNull();
    expect(screen.getByText("-$22.00")).not.toBeNull();
    expect(screen.getByText("Efectivo")).not.toBeNull();
    expect(screen.getByText("Pago mixto")).not.toBeNull();
    expect(screen.getByText("Ticket S2")).not.toBeNull();
    const resultado = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
    expect(resultado.violations.map((v) => v.id)).toEqual([]);
  });

  it("sin devoluciones lo dice, y si falla la carga muestra el motivo", async () => {
    const { RefundsListModal } = await import("./RefundsListModal");
    vi.mocked(invoke).mockImplementation(async () => []);
    const vista = render(<RefundsListModal open onClose={() => undefined} />);
    expect(await screen.findByText("No hay devoluciones registradas.")).not.toBeNull();
    vista.unmount();
    vi.mocked(invoke).mockImplementation(async () => {
      throw { code: "unknown_error", message: "No hay permiso para ver devoluciones." };
    });
    render(<RefundsListModal open onClose={() => undefined} />);
    expect(await screen.findByText("No hay permiso para ver devoluciones.")).not.toBeNull();
  });
});
