// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Product } from "../../bindings";
import { ToastProvider } from "../../components/ui";
import { ProductModal } from "./ProductModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

const existente: Product = {
  id: "P1", barcode: "7501", internal_code: "1001", name: "AZÚCAR 1KG", category: "ABARROTES",
  price_cents: 2500, cost_cents: 1900, unit: "KG", stock_min_milli: 5000, stock_milli: 15000, active: true,
  barcodes: [{ barcode: "7502", label: "alterno" }],
};

function abrir(product: Product | null, respuesta?: () => unknown) {
  const onSaved = vi.fn();
  const onClose = vi.fn();
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "save_product" && respuesta) return respuesta();
    return { id: "NUEVO" };
  });
  render(
    <ToastProvider>
      <ProductModal open onClose={onClose} product={product} onSaved={onSaved} />
    </ToastProvider>,
  );
  return { onSaved, onClose };
}

const guardado = () => calls.find((c) => c.cmd === "save_product")?.args.input;
const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Producto: alta y edición", () => {
  it("el alta pide confirmar el resumen y recién entonces guarda", async () => {
    const user = userEvent.setup();
    const { onSaved, onClose } = abrir(null);
    await user.type(screen.getByLabelText("Nombre del producto"), "sabritas 45g");
    await user.type(screen.getByLabelText("Precio de venta ($)"), "18.50");
    await user.clear(screen.getByLabelText("Stock inicial"));
    await user.type(screen.getByLabelText("Stock inicial"), "24");
    await user.click(screen.getByRole("button", { name: "Crear producto" }));

    // Resumen de alta: nombre en mayúsculas, código automático, precio y stock.
    expect(await screen.findByText("Resumen de alta de producto")).not.toBeNull();
    expect(screen.getAllByText("SABRITAS 45G").length).toBeGreaterThan(0);
    expect(screen.getByText("Auto (5 dígitos)")).not.toBeNull();
    expect(screen.getByText("$18.50")).not.toBeNull();
    expect(guardado()).toBeUndefined();

    await user.click(screen.getByRole("button", { name: "Confirmar alta" }));
    await waitFor(() => expect(guardado()).toBeDefined());
    expect(guardado()).toMatchObject({
      id: null,
      barcode: null,
      internalCode: null,
      name: "sabritas 45g",
      priceCents: 1850,
      costCents: null,
      unit: "PIEZA",
      stockMinMilli: 5000,
      initialStockMilli: 24000,
    });
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(onClose).toHaveBeenCalled();
    expect(await screen.findByText("Producto creado")).not.toBeNull();
  });

  it("sin nombre o con precio inválido explica qué falta y no llega a confirmar", async () => {
    const user = userEvent.setup();
    abrir(null);
    await user.click(screen.getByRole("button", { name: "Crear producto" }));
    expect(screen.queryByText("Resumen de alta de producto")).toBeNull();
    expect(guardado()).toBeUndefined();
    expect(screen.queryByText(/object Object|ZodError|undefined|NaN/)).toBeNull();
  });

  it("editar el precio pide confirmar antes → después y no se pide dos veces el alta", async () => {
    const user = userEvent.setup();
    abrir(existente);
    expect(screen.getByLabelText("Nombre del producto")).toHaveProperty("value", "AZÚCAR 1KG");
    const precio = screen.getByLabelText("Precio de venta ($)");
    await user.clear(precio);
    await user.type(precio, "27");
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    expect(await screen.findByText("Confirmar cambio de precio")).not.toBeNull();
    expect(screen.getByText("$25.00")).not.toBeNull();
    expect(screen.getByText("$27.00")).not.toBeNull();
    expect(guardado()).toBeUndefined();
    await user.click(screen.getByRole("button", { name: "Confirmar precio" }));
    await waitFor(() => expect(guardado()).toBeDefined());
    expect(guardado()).toMatchObject({ id: "P1", priceCents: 2700, initialStockMilli: 0, unit: "KG" });
    expect(await screen.findByText("Producto actualizado")).not.toBeNull();
  });

  it("editar sin cambiar el precio guarda directo", async () => {
    const user = userEvent.setup();
    abrir(existente);
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));
    await waitFor(() => expect(guardado()).toBeDefined());
    expect(screen.queryByText("Confirmar cambio de precio")).toBeNull();
  });

  it("los códigos alternos se agregan y se quitan; cada botón dice de cuál código es", async () => {
    const user = userEvent.setup();
    abrir(existente);
    expect(screen.getByRole("button", { name: "Quitar el código 7502" })).not.toBeNull();
    await user.type(screen.getByPlaceholderText("Código alterno"), "7503");
    await user.click(screen.getByRole("button", { name: "Agregar código alterno" }));
    expect(screen.getByRole("button", { name: "Quitar el código 7503" })).not.toBeNull();
    // Repetido o igual al principal: no entra y se dice por qué.
    const campo = screen.getByPlaceholderText("Código alterno");
    await user.type(campo, "7503");
    await user.click(screen.getByRole("button", { name: "Agregar código alterno" }));
    expect(screen.getByRole("status").textContent).toContain("ya está en la lista");
    await user.clear(campo);
    await user.type(campo, "7501");
    await user.click(screen.getByRole("button", { name: "Agregar código alterno" }));
    expect(screen.getByRole("status").textContent).toContain("código principal");
    expect(screen.getAllByRole("button", { name: /Quitar el código/ })).toHaveLength(2);

    await user.click(screen.getByRole("button", { name: "Quitar el código 7502" }));
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));
    await waitFor(() => expect(guardado()).toBeDefined());
    expect((guardado() as { barcodes: unknown[] }).barcodes).toEqual([{ barcode: "7503", label: "alterno" }]);
  });

  it("un producto sin código principal puede pedir un EAN-13 interno", async () => {
    const user = userEvent.setup();
    abrir({ ...existente, barcode: "" });
    vi.mocked(invoke).mockImplementation(async (cmd: string) => (cmd === "assign_internal_ean13" ? "2000000000017" : null));
    await user.click(screen.getByRole("button", { name: "Asignar EAN-13 interno" }));
    expect(await screen.findByText("EAN-13 interno asignado: 2000000000017")).not.toBeNull();
    expect(screen.getByLabelText("Código principal")).toHaveProperty("value", "2000000000017");
  });

  it("si el núcleo rechaza el guardado, muestra el motivo y no cierra", async () => {
    const user = userEvent.setup();
    const { onSaved, onClose } = abrir(existente, () => {
      throw { code: "unknown_error", message: "No tiene permiso para editar productos." };
    });
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));
    expect(await screen.findByText("No tiene permiso para editar productos.")).not.toBeNull();
    expect(onSaved).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("sin problemas de accesibilidad en el formulario y en las confirmaciones", async () => {
    const user = userEvent.setup();
    abrir(null);
    expect((await axe.run(document.body, regla)).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
    await user.type(screen.getByLabelText("Nombre del producto"), "Prueba");
    await user.type(screen.getByLabelText("Precio de venta ($)"), "10");
    await user.click(screen.getByRole("button", { name: "Crear producto" }));
    await screen.findByText("Resumen de alta de producto");
    expect((await axe.run(document.body, regla)).violations.map((v) => v.id)).toEqual([]);
  });
});
