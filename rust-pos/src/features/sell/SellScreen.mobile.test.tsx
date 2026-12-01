// @vitest-environment jsdom
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Customer, Product } from "../../bindings";
import { ToastProvider } from "../../components/ui";
import { SellScreen } from "./SellScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("../../lib/usePhone", () => ({ usePhone: () => true, isPhone: () => true }));

const producto: Product = {
  id: "P1",
  barcode: "7501055300013",
  internal_code: "8431",
  name: "COCA-COLA 600 ML",
  category: "BEBIDAS",
  price_cents: 2200,
  cost_cents: 1600,
  unit: "PIEZA",
  stock_min_milli: 5000,
  stock_milli: 20000,
  active: true,
  barcodes: [],
};

const maria: Customer = {
  id: "C1",
  name: "María López",
  phone: "",
  note: "",
  balance_cents: 0,
  last_sale: null,
};

describe("Vender en teléfono: zona del pulgar y sin atajos de teclado", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_pending_cart") return null;
      if (cmd === "save_pending_cart") return { ok: true };
      return null;
    });
  });

  afterEach(cleanup);

  it("muestra carritos 1-4 y selector de cliente en la barra inferior y oculta F1-F5", async () => {
    const user = userEvent.setup();
    render(
      <ToastProvider>
        <SellScreen products={[producto]} customers={[maria]} reload={vi.fn(async () => undefined)} />
      </ToastProvider>,
    );

    const barraInferior = screen.getByRole("region", { name: "Controles de venta móvil" });

    for (const slot of [1, 2, 3, 4]) {
      expect(within(barraInferior).getByRole("button", { name: new RegExp(`^Carrito ${slot}`) })).not.toBeNull();
    }

    const selectorCliente = within(barraInferior).getByRole("combobox", { name: "Cliente de la venta" });
    expect(selectorCliente).not.toBeNull();
    await user.click(selectorCliente);
    await user.click(within(barraInferior).getByRole("option", { name: /María López/ }));
    expect(selectorCliente.textContent).toContain("María López");

    await user.click(within(barraInferior).getByRole("button", { name: /^Carrito 2/ }));
    expect(within(barraInferior).getByRole("button", { name: /^Carrito 2/ }).getAttribute("aria-pressed")).toBe("true");

    const cobrar = within(barraInferior).getByRole("button", { name: "Cobrar" });
    expect(cobrar.textContent).toBe("Cobrar");
    expect(cobrar.textContent).not.toContain("F5");
    expect(screen.queryByText(/\bF[1-5]\b/)).toBeNull();
  });
});
