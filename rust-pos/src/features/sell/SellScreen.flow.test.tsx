// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Customer, Product } from "../../bindings";
import { ToastProvider } from "../../components/ui";
import { SellScreen } from "./SellScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

/** El total de la venta (panel de cobro): las cifras se buscan ahí, no en cualquier parte. */
const total = () => screen.getByRole("group", { name: "Total a cobrar" }).textContent ?? "";

const coca: Product = {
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

type Call = { cmd: string; args: Record<string, unknown> | undefined };

/** Núcleo simulado: responde como Rust y anota cada orden que recibe. */
function fakeCore(calls: Call[], overrides: Record<string, (args: Record<string, unknown>) => unknown> = {}) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (overrides[cmd]) return overrides[cmd](a);
    switch (cmd) {
      case "get_pending_cart":
        return null;
      case "save_pending_cart":
        return { ok: true };
      case "matches_by_code":
        return a.code === "8431" || a.code === coca.barcode ? [coca] : [];
      case "list_products":
        return [coca];
      case "quote_cart": {
        const items = (a.input as { items: { productId: string; qtyMilli: number }[] }).items;
        const lines = items.map((i) => {
          const gross = Math.round((i.qtyMilli * 2200) / 1000);
          return {
            productId: i.productId,
            unit: "PIEZA",
            qtyMilli: i.qtyMilli,
            unitPriceCents: 2200,
            grossCents: gross,
            discountCents: 0,
            subtotalCents: gross,
            promoName: null,
            cartDiscountAllocatedCents: 0,
            netCents: gross,
          };
        });
        const total = lines.reduce((s, l) => s + l.netCents, 0);
        return { lines, grossCents: total, totalCents: total, subtotalCents: total };
      }
      case "create_sale":
        return { id: "S1", folio: "AB12-00001", total_cents: 2200, paid_cents: 10000, change_cents: 7800 };
      case "get_sale":
        return {
          id: "S1",
          folio: "AB12-00001",
          device_id: "D1",
          created_at: 1_799_928_000_000,
          subtotal_cents: 2200,
          discount_cents: 0,
          total_cents: 2200,
          paid_cents: 10000,
          change_cents: 7800,
          payment_method: "efectivo",
          customer_id: null,
          status: "cerrada",
          note: "",
          cancel_reason: "",
          items: [
            { id: "I1", product_id: "P1", code: "8431", name: coca.name, qty_milli: 1000, unit_price_cents: 2200, unit_cost_cents: 1600, discount_cents: 0, subtotal_cents: 2200, promo_id: null, promo_name: null },
          ],
        };
      default:
        return null;
    }
  });
}

const maria: Customer = { id: "C1", name: "María López", phone: "", note: "", balance_cents: 0, last_sale: null };

function pantalla(reload = vi.fn(async () => undefined), customers: Customer[] = []) {
  render(
    <ToastProvider>
      <SellScreen
        products={[coca]}
        customers={customers}
        reload={reload}
        ticket={{ businessName: "Tienda de Prueba", footer: "Vuelva pronto" }}
      />
    </ToastProvider>,
  );
  return reload;
}

describe("Vender: flujo completo con el núcleo simulado", () => {
  beforeEach(() => vi.mocked(invoke).mockReset());
  afterEach(cleanup);

  it("busca por código interno, cobra con cambio y muestra el ticket con el nombre del negocio", async () => {
    const calls: Call[] = [];
    fakeCore(calls);
    const user = userEvent.setup();
    const reload = pantalla();

    // 1. Código interno + Enter agrega el producto (la búsqueda por código se hace en el núcleo).
    await user.type(await screen.findByLabelText("Buscar producto"), "8431{Enter}");
    expect(await screen.findByText("COCA-COLA 600 ML")).not.toBeNull();
    await waitFor(() => expect(total()).toContain("$22.00"));
    expect(calls.some((c) => c.cmd === "matches_by_code" && c.args?.code === "8431")).toBe(true);

    // 2. Cobrar abre el cobro con lo exacto en efectivo; con $100 el cambio es $78.
    await user.click(screen.getByRole("button", { name: /Cobrar \(F5\)/ }));
    const recibido = await screen.findByLabelText("Efectivo recibido en mano");
    await user.clear(recibido);
    await user.type(recibido, "100");
    expect(await screen.findByText("$78.00")).not.toBeNull();

    // 3. Confirmar manda la venta al núcleo con el efectivo recibido en mano.
    await user.click(screen.getByRole("button", { name: "Cobrar $22.00" }));
    const venta = await waitFor(() => {
      const c = calls.find((x) => x.cmd === "create_sale");
      if (!c) throw new Error("aún no se cobra");
      return c;
    });
    const input = venta.args?.input as { items: unknown[]; payments: { method: string; amountCents: number }[]; paidCents: number };
    expect(input.items).toEqual([{ productId: "P1", qtyMilli: 1000, unitPriceCents: 2200 }]);
    expect(input.payments).toEqual([{ method: "efectivo", amountCents: 10000, reference: null }]);
    expect(input.paidCents).toBe(10000);

    // 4. El ticket usa el nombre del negocio y su pie; el catálogo se recarga.
    expect(await screen.findByText("Tienda de Prueba")).not.toBeNull();
    expect(screen.getByText("Vuelva pronto")).not.toBeNull();
    expect(screen.getByText("$78.00")).not.toBeNull();
    expect(reload).toHaveBeenCalled();
  });

  it("sin caja abierta ofrece abrirla en vez de mostrar un error técnico", async () => {
    const calls: Call[] = [];
    fakeCore(calls, {
      create_sale: () => {
        throw { code: "cash_closed", message: "No hay una caja abierta. Abra la caja con el fondo inicial." };
      },
    });
    const user = userEvent.setup();
    pantalla();

    await user.type(await screen.findByLabelText("Buscar producto"), "8431{Enter}");
    await screen.findByText("COCA-COLA 600 ML");
    await waitFor(() => expect(total()).toContain("$22.00"));
    await user.click(screen.getByRole("button", { name: /Cobrar \(F5\)/ }));
    await user.click(await screen.findByRole("button", { name: "Cobrar $22.00" }));

    expect(await screen.findByText("Fondo inicial en efectivo para el turno")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Abrir caja" })).not.toBeNull();
    expect(screen.queryByText(/AppError/)).toBeNull();
  });

  it("un código que no existe avisa y no agrega nada", async () => {
    const calls: Call[] = [];
    fakeCore(calls);
    const user = userEvent.setup();
    pantalla();

    await user.type(await screen.findByLabelText("Buscar producto"), "99999999{Enter}");
    expect(await screen.findByText("Sin producto para: 99999999")).not.toBeNull();
    expect(screen.getByText("Carrito vacío")).not.toBeNull();
    expect(screen.getByRole("button", { name: /Cobrar \(F5\)/ }).hasAttribute("disabled")).toBe(true);
  });

  it("el cliente del carrito va en la cotización, se guarda con el carrito y llega a la venta (R71)", async () => {
    const calls: Call[] = [];
    fakeCore(calls);
    const user = userEvent.setup();
    pantalla(undefined, [maria]);

    await user.type(await screen.findByLabelText("Buscar producto"), "8431{Enter}");
    await screen.findByText("COCA-COLA 600 ML");
    await user.click(screen.getByRole("combobox", { name: "Cliente de la venta" }));
    await user.click(screen.getByRole("option", { name: /María López/ }));

    await waitFor(() => {
      const quotes = calls.filter((c) => c.cmd === "quote_cart");
      expect((quotes[quotes.length - 1]?.args?.input as { customerId: string | null }).customerId).toBe("C1");
    });
    const saves = calls.filter((c) => c.cmd === "save_pending_cart");
    const saved = saves[saves.length - 1];
    expect(JSON.parse(saved?.args?.cartJson as string).customerId).toBe("C1");

    await user.click(screen.getByRole("button", { name: /Cobrar \(F5\)/ }));
    await user.click(await screen.findByRole("button", { name: "Cobrar $22.00" }));
    const venta = await waitFor(() => {
      const c = calls.find((x) => x.cmd === "create_sale");
      if (!c) throw new Error("aún no se cobra");
      return c;
    });
    expect((venta.args?.input as { customerId: string | null }).customerId).toBe("C1");
  });

  it("la cantidad se escribe tocándola; una pieza no acepta decimales", async () => {
    const calls: Call[] = [];
    fakeCore(calls);
    const user = userEvent.setup();
    pantalla();

    await user.type(await screen.findByLabelText("Buscar producto"), "8431{Enter}");
    await user.click(await screen.findByRole("button", { name: /Cambiar cantidad de COCA-COLA 600 ML/ }));
    const campo = screen.getByLabelText("Cantidad de COCA-COLA 600 ML en PIEZA");
    await user.clear(campo);
    await user.type(campo, "12{Enter}");
    expect(await screen.findByRole("button", { name: /Cambiar cantidad de COCA-COLA 600 ML: 12 PIEZA/ })).not.toBeNull();
    await waitFor(() => expect(total()).toContain("$264.00"));

    await user.click(screen.getByRole("button", { name: /Cambiar cantidad de COCA-COLA 600 ML/ }));
    const otraVez = screen.getByLabelText("Cantidad de COCA-COLA 600 ML en PIEZA");
    await user.clear(otraVez);
    await user.type(otraVez, "1.5{Enter}");
    expect(await screen.findByRole("button", { name: /: 12 PIEZA/ })).not.toBeNull();
  });

  it("lo que se teclea en el buscador con pausas no se cambia por la última ráfaga", async () => {
    const calls: Call[] = [];
    fakeCore(calls);
    const user = userEvent.setup();
    pantalla();

    const buscador = (await screen.findByLabelText("Buscar producto")) as HTMLInputElement;
    await user.type(buscador, "co");
    await new Promise((done) => setTimeout(done, 250));
    await user.type(buscador, "ca");
    await new Promise((done) => setTimeout(done, 250));
    expect(buscador.value).toBe("coca");
  });
});

describe("Vender: búsqueda con teclado", () => {
  beforeEach(() => vi.mocked(invoke).mockReset());
  afterEach(cleanup);

  const leche: Product = { ...coca, id: "P2", name: "COCA-COLA 2 L", barcode: "7501055300099", internal_code: "8432", price_cents: 4200 };

  it("las flechas mueven el resaltado, Enter agrega el resaltado y Esc cierra la lista", async () => {
    const calls: Call[] = [];
    fakeCore(calls, { list_products: () => [coca, leche] });
    const user = userEvent.setup();
    pantalla();

    const buscador = await screen.findByLabelText("Buscar producto");
    await user.type(buscador, "coca");
    const opciones = await screen.findAllByRole("button", { name: /COCA-COLA/ });
    expect(opciones[0]!.getAttribute("aria-current")).toBe("true");

    await user.keyboard("{ArrowDown}");
    expect(opciones[1]!.getAttribute("aria-current")).toBe("true");
    expect(opciones[0]!.getAttribute("aria-current")).toBe("false");
    await user.keyboard("{ArrowUp}{ArrowUp}");
    expect(opciones[0]!.getAttribute("aria-current")).toBe("true");

    await user.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => expect(screen.getByRole("button", { name: /Quitar COCA-COLA 2 L del carrito/ })).toBeTruthy());

    await user.type(buscador, "coca");
    await screen.findAllByRole("button", { name: /COCA-COLA/ });
    await user.keyboard("{Escape}");
    expect(screen.queryAllByRole("button", { name: /existencia/ })).toHaveLength(0);
    expect((buscador as HTMLInputElement).value).toBe("");
  });
});
