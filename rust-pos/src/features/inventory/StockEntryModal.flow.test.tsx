// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Product } from "../../bindings";
import { ToastProvider } from "../../components/ui";
import { StockEntryModal } from "./StockEntryModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

const refresco: Product = {
  id: "P1", barcode: "7501", internal_code: "1001", name: "REFRESCO 600 ML", category: "BEBIDAS",
  price_cents: 1800, cost_cents: 1200, unit: "PIEZA", stock_min_milli: 2000, stock_milli: 5000, active: true, barcodes: [],
};

function abrir(respuesta?: () => unknown) {
  const onSaved = vi.fn();
  const onClose = vi.fn();
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "receive_stock" && respuesta) return respuesta();
    return { ok: true };
  });
  render(
    <ToastProvider>
      <StockEntryModal open onClose={onClose} product={refresco} onSaved={onSaved} />
    </ToastProvider>,
  );
  return { onSaved, onClose };
}

const recibida = () => calls.find((c) => c.cmd === "receive_stock")?.args.input;

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Entrada de mercancía: flujo", () => {
  it("muestra el stock antes → después y manda la entrada en milésimas y centavos", async () => {
    const user = userEvent.setup();
    const { onSaved, onClose } = abrir();
    expect(screen.getByText("REFRESCO 600 ML")).not.toBeNull();

    const cantidad = screen.getByLabelText("Cantidad (PIEZA)");
    await user.clear(cantidad);
    await user.type(cantidad, "12.5");
    // 5 + 12.5 = 17.5 piezas.
    expect(screen.getByText("17.5")).not.toBeNull();
    const costo = screen.getByLabelText(/Costo unitario/);
    await user.clear(costo);
    await user.type(costo, "13.25");
    await user.type(screen.getByLabelText(/Proveedor/), "  Coca Cola  ");
    await user.click(screen.getByRole("button", { name: "Recibir mercancía" }));

    await waitFor(() => expect(recibida()).toBeDefined());
    expect(recibida()).toMatchObject({
      productId: "P1",
      qtyMilli: 12_500,
      unitCostCents: 1_325,
      priceStrategy: "KEEP",
      newPriceCents: null,
      supplier: "Coca Cola",
      reference: null,
      reason: "compra",
    });
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(onClose).toHaveBeenCalled();
    expect(await screen.findByText("Mercancía recibida correctamente")).not.toBeNull();
  });

  it("si cambia el precio pide confirmar antes → después y no guarda hasta confirmar", async () => {
    const user = userEvent.setup();
    abrir();
    await user.selectOptions(screen.getByLabelText("Estrategia de precio"), "ALL");
    const nuevo = screen.getByLabelText("Nuevo precio de venta ($)");
    await user.clear(nuevo);
    await user.type(nuevo, "21.00");
    await user.click(screen.getByRole("button", { name: "Recibir mercancía" }));

    expect(await screen.findByText("Confirmar cambio de precio")).not.toBeNull();
    expect(screen.getByText("$18.00")).not.toBeNull();
    expect(screen.getByText("$21.00")).not.toBeNull();
    expect(recibida()).toBeUndefined();

    // Cancelar vuelve al formulario sin guardar.
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByText("Entrada de mercancía")).not.toBeNull();
    expect(recibida()).toBeUndefined();

    await user.click(screen.getByRole("button", { name: "Recibir mercancía" }));
    await user.click(await screen.findByRole("button", { name: "Confirmar entrada y precio" }));
    await waitFor(() => expect(recibida()).toBeDefined());
    expect(recibida()).toMatchObject({ priceStrategy: "ALL", newPriceCents: 2_100 });
  });

  it("un precio nuevo igual al actual no pide confirmación", async () => {
    const user = userEvent.setup();
    abrir();
    await user.selectOptions(screen.getByLabelText("Estrategia de precio"), "NEW_ONLY");
    await user.click(screen.getByRole("button", { name: "Recibir mercancía" }));
    await waitFor(() => expect(recibida()).toBeDefined());
    expect(screen.queryByText("Confirmar cambio de precio")).toBeNull();
  });

  it("una cantidad en cero o vacía se rechaza con motivo y sin llamar al núcleo", async () => {
    const user = userEvent.setup();
    abrir();
    const cantidad = screen.getByLabelText("Cantidad (PIEZA)");
    await user.clear(cantidad);
    await user.type(cantidad, "0");
    await user.click(screen.getByRole("button", { name: "Recibir mercancía" }));
    expect(recibida()).toBeUndefined();
    expect(screen.queryByText(/object Object|ZodError|undefined|NaN/)).toBeNull();
    expect(document.body.textContent).toMatch(/cantidad|mayor/i);
  });

  it("si el núcleo rechaza la entrada, muestra el motivo y deja la ventana abierta", async () => {
    const user = userEvent.setup();
    const { onSaved, onClose } = abrir(() => {
      throw { code: "unknown_error", message: "No tiene permiso para recibir mercancía." };
    });
    await user.click(screen.getByRole("button", { name: "Recibir mercancía" }));
    expect(await screen.findByText("No tiene permiso para recibir mercancía.")).not.toBeNull();
    expect(onSaved).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("sin problemas de accesibilidad, en el formulario y en la confirmación", async () => {
    const user = userEvent.setup();
    abrir();
    const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };
    expect((await axe.run(document.body, regla)).violations.map((v) => v.id)).toEqual([]);
    await user.selectOptions(screen.getByLabelText("Estrategia de precio"), "ALL");
    const nuevo = screen.getByLabelText("Nuevo precio de venta ($)");
    await user.clear(nuevo);
    await user.type(nuevo, "25");
    await user.click(screen.getByRole("button", { name: "Recibir mercancía" }));
    await screen.findByText("Confirmar cambio de precio");
    expect((await axe.run(document.body, regla)).violations.map((v) => v.id)).toEqual([]);
  });
});
