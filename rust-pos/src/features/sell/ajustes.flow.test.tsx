// @vitest-environment jsdom
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Product } from "../../bindings";
import { ToastProvider } from "../../components/ui";
import { SellScreen } from "./SellScreen";
import { cleanDiscount, readSavedCart } from "./useCarts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

/** El total de la venta (panel de cobro): las cifras se buscan ahí, no en cualquier parte. */
const total = () => screen.getByRole("group", { name: "Total a cobrar" }).textContent ?? "";

const coca: Product = {
  id: "P1", barcode: "7501055300013", internal_code: "8431", name: "COCA-COLA 600 ML", category: "BEBIDAS",
  price_cents: 2000, cost_cents: 1500, unit: "PIEZA", stock_min_milli: 5000, stock_milli: 20000, active: true, barcodes: [],
};

type Call = { cmd: string; args: Record<string, unknown> };
type QuoteItem = { productId: string; qtyMilli: number; priceOverrideCents?: number | null; discount?: { percent?: number; amountCents?: number } | null };
type QuoteInput = { items: QuoteItem[]; cartDiscount?: { percent?: number; amountCents?: number } | null };

/** Núcleo simulado que respeta descuentos por renglón, precio manual y descuento a la venta. */
function nucleo(calls: Call[]) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    switch (cmd) {
      case "matches_by_code":
        return a.code === "8431" ? [coca] : [];
      case "list_products":
        return [coca];
      case "quote_cart": {
        const input = a.input as QuoteInput;
        const lines = input.items.map((i) => {
          const unit = i.priceOverrideCents ?? coca.price_cents;
          const gross = Math.round((i.qtyMilli * unit) / 1000);
          const disc = i.discount?.percent ? Math.round((gross * i.discount.percent) / 100) : (i.discount?.amountCents ?? 0);
          return { productId: i.productId, unit: "PIEZA", qtyMilli: i.qtyMilli, unitPriceCents: unit, grossCents: gross, discountCents: disc, subtotalCents: gross - disc, promoName: null, cartDiscountAllocatedCents: 0, netCents: gross - disc };
        });
        const subtotal = lines.reduce((s, l) => s + l.subtotalCents, 0);
        const cd = input.cartDiscount?.percent ? Math.round((subtotal * input.cartDiscount.percent) / 100) : (input.cartDiscount?.amountCents ?? 0);
        return {
          lines, grossCents: lines.reduce((s, l) => s + l.grossCents, 0), lineDiscountCents: lines.reduce((s, l) => s + l.discountCents, 0),
          cartDiscountCents: cd, totalDiscountCents: lines.reduce((s, l) => s + l.discountCents, 0) + cd, subtotalCents: subtotal, totalCents: subtotal - cd,
        };
      }
      case "get_pending_cart":
        return null;
      case "save_pending_cart":
        return { ok: true };
      case "create_sale":
        return { id: "S1", folio: "AB12-00001" };
      default:
        return null;
    }
  });
}

function pantalla(canChangePrice = false) {
  render(
    <ToastProvider>
      <SellScreen products={[coca]} customers={[]} reload={async () => undefined} canChangePrice={canChangePrice} />
    </ToastProvider>,
  );
}

const ultimaCotizacion = (calls: Call[]) => [...calls].reverse().find((c) => c.cmd === "quote_cart")!.args.input as QuoteInput;

async function conUnProducto(user: ReturnType<typeof userEvent.setup>) {
  await user.type(await screen.findByLabelText("Buscar producto"), "8431{Enter}");
  await screen.findByText("COCA-COLA 600 ML");
}

describe("Vender: descuentos y precio manual", () => {
  beforeEach(() => vi.mocked(invoke).mockReset());
  afterEach(cleanup);

  // R21
  it("un descuento por porcentaje en el renglón se cotiza en el núcleo y se muestra en el renglón", async () => {
    const calls: Call[] = [];
    nucleo(calls);
    const user = userEvent.setup();
    pantalla();
    await conUnProducto(user);

    await user.click(screen.getByRole("button", { name: "Ajustar descuento o precio de COCA-COLA 600 ML" }));
    const ventana = screen.getByRole("dialog", { name: "Ajustar renglón" });
    await user.click(within(ventana).getByRole("radio", { name: "Porcentaje" }));
    await user.type(within(ventana).getByLabelText(/Porcentaje de descuento/), "10{Enter}");

    await waitFor(() => expect(ultimaCotizacion(calls).items[0]?.discount).toEqual({ percent: 10 }));
    expect(await screen.findByText(/Descuento 10 % \(-\$2\.00\)/)).toBeTruthy();
    // El renglón muestra su importe con descuento y el total lo refleja.
    expect(within(screen.getByRole("group", { name: "COCA-COLA 600 ML" })).getByText("$18.00")).not.toBeNull();
    expect(total()).toContain("$18.00");
  });

  it("un descuento que dejaría el renglón en cero no se aplica y dice por qué", async () => {
    const calls: Call[] = [];
    nucleo(calls);
    const user = userEvent.setup();
    pantalla();
    await conUnProducto(user);

    await user.click(screen.getByRole("button", { name: "Ajustar descuento o precio de COCA-COLA 600 ML" }));
    const ventana = screen.getByRole("dialog");
    await user.click(within(ventana).getByRole("radio", { name: "Monto" }));
    await user.type(within(ventana).getByLabelText(/Monto de descuento/), "20.00");
    await user.click(within(ventana).getByRole("button", { name: "Aplicar" }));
    expect((await within(ventana).findByRole("alert")).textContent).toContain("menor al importe");
    expect(ultimaCotizacion(calls).items[0]?.discount ?? null).toBeNull();
  });

  // R25, R60
  it("el precio manual pide motivo, muestra antes y después, y el cobro lleva el motivo", async () => {
    const calls: Call[] = [];
    nucleo(calls);
    const user = userEvent.setup();
    pantalla(true);
    await conUnProducto(user);

    await user.click(screen.getByRole("button", { name: "Ajustar descuento o precio de COCA-COLA 600 ML" }));
    const ventana = screen.getByRole("dialog");
    await user.type(within(ventana).getByLabelText(/Precio nuevo/), "15.00");
    expect(within(ventana).getByText(/Precio anterior/).textContent).toContain("$20.00");
    expect(within(ventana).getByText(/Precio anterior/).textContent).toContain("$15.00");

    await user.click(within(ventana).getByRole("button", { name: "Aplicar" }));
    expect((await within(ventana).findByRole("alert")).textContent).toContain("motivo");
    await user.type(within(ventana).getByLabelText("Motivo del cambio"), "Producto dañado");
    await user.click(within(ventana).getByRole("button", { name: "Aplicar" }));
    await waitFor(() => expect(ultimaCotizacion(calls).items[0]?.priceOverrideCents).toBe(1500));
    expect(await screen.findByText("Precio manual")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: /Cobrar \(F5\)/ }));
    await user.click(await screen.findByRole("button", { name: "Cobrar $15.00" }));
    const venta = await waitFor(() => {
      const c = calls.find((x) => x.cmd === "create_sale");
      if (!c) throw new Error("aún no se cobra");
      return c;
    });
    const items = (venta.args.input as { items: Record<string, unknown>[] }).items;
    expect(items[0]).toMatchObject({ unitPriceCents: 1500, priceOverrideReason: "Producto dañado" });
  });

  it("sin permiso de cambiar precio la ventana solo ofrece descuento", async () => {
    nucleo([]);
    const user = userEvent.setup();
    pantalla(false);
    await conUnProducto(user);
    await user.click(screen.getByRole("button", { name: "Ajustar descuento o precio de COCA-COLA 600 ML" }));
    expect(screen.queryByLabelText(/Precio nuevo/)).toBeNull();
    expect(screen.getByRole("radio", { name: "Porcentaje" })).toBeTruthy();
  });

  it("el descuento a la venta se cotiza y viaja en el cobro", async () => {
    const calls: Call[] = [];
    nucleo(calls);
    const user = userEvent.setup();
    pantalla();
    await conUnProducto(user);

    await user.click(screen.getByRole("button", { name: "Descuento a la venta" }));
    const ventana = screen.getByRole("dialog", { name: "Descuento a la venta" });
    await user.click(within(ventana).getByRole("radio", { name: "Monto" }));
    await user.type(within(ventana).getByLabelText(/Monto de descuento/), "5.00{Enter}");
    await waitFor(() => expect(ultimaCotizacion(calls).cartDiscount).toEqual({ amountCents: 500 }));
    await waitFor(() => expect(total()).toContain("$15.00"));

    await user.click(screen.getByRole("button", { name: /Cobrar \(F5\)/ }));
    await user.click(await screen.findByRole("button", { name: "Cobrar $15.00" }));
    const venta = await waitFor(() => {
      const c = calls.find((x) => x.cmd === "create_sale");
      if (!c) throw new Error("aún no se cobra");
      return c;
    });
    expect((venta.args.input as { discountCents: number }).discountCents).toBe(500);
  });
});

describe("Carritos guardados con descuento", () => {
  it("se lee el descuento guardado y se descartan los valores inválidos", () => {
    const guardado = {
      items: [{ product: coca, qtyMilli: 1000, discount: { percent: 10 } }, { product: coca, qtyMilli: 1000, discount: { percent: 150 } }],
      customerId: null,
      discount: { amountCents: 500 },
    };
    const leido = readSavedCart(guardado);
    expect(leido.items[0]?.discount).toEqual({ percent: 10 });
    expect(leido.items[1]?.discount).toBeUndefined();
    expect(leido.discount).toEqual({ amountCents: 500 });
    expect(readSavedCart([{ product: coca, qtyMilli: 1000 }]).discount).toBeNull();
    expect(cleanDiscount({ percent: 0 })).toBeUndefined();
    expect(cleanDiscount({ percent: 100 })).toBeUndefined();
    expect(cleanDiscount({ amountCents: 250.4 })).toEqual({ amountCents: 250 });
  });
});
