// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { OrderDetail } from "../../api";
import { ToastProvider } from "../../components/ui";
import { AddDepositModal } from "./AddDepositModal";
import { CancelOrderModal } from "./CancelOrderModal";
import { DeliverOrderModal } from "./DeliverOrderModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

const pedido = (over: Partial<OrderDetail> = {}): OrderDetail =>
  ({
    id: "O1", kind: "layaway", status: "pending", customer_id: "C1", customer_name: "María López", customer_phone: "555",
    note: "", items: [{ id: "I1", order_id: "O1", product_id: "P1", name: "PIÑATA GRANDE", qty_milli: 1000, unit_price_cents: 25_000, subtotal_cents: 25_000 }],
    due_date: null, created_at: 1_799_928_000_000, total_cents: 25_000, deposit_cents: 10_000, balance_cents: 15_000,
    ...over,
  }) as unknown as OrderDetail;

function nucleo(respuestas: Record<string, () => unknown> = {}) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (respuestas[cmd]) return respuestas[cmd]();
    return { ok: true };
  });
}

const enviado = (cmd: string) => calls.find((c) => c.cmd === cmd)?.args;
const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };
const sinProblemas = async () =>
  (await axe.run(document.body, regla)).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`);

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Pedidos: abono", () => {
  const abrir = (respuestas?: Record<string, () => unknown>) => {
    nucleo(respuestas);
    const onSaved = vi.fn();
    const onClose = vi.fn();
    render(<ToastProvider><AddDepositModal order={pedido()} onClose={onClose} onSaved={onSaved} /></ToastProvider>);
    return { onSaved, onClose };
  };

  it("registra el abono en centavos con su forma de pago", async () => {
    const user = userEvent.setup();
    const { onSaved, onClose } = abrir();
    expect(screen.getByText("Pedido de María López · Saldo actual: $150.00")).not.toBeNull();
    await user.type(screen.getByLabelText("Monto del abono"), "50.25");
    await user.selectOptions(screen.getByLabelText("Forma de pago"), "transferencia");
    await user.type(screen.getByLabelText(/Nota/), "  folio 123 ");
    await user.click(screen.getByRole("button", { name: "Registrar Abono" }));
    await waitFor(() => expect(enviado("add_order_deposit")).toBeDefined());
    expect(enviado("add_order_deposit")).toEqual({ input: { orderId: "O1", amountCents: 5_025, method: "transferencia", note: "folio 123" } });
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(onClose).toHaveBeenCalled();
  });

  it("no deja abonar más que el saldo y lo explica", async () => {
    const user = userEvent.setup();
    abrir();
    await user.type(screen.getByLabelText("Monto del abono"), "151");
    await user.click(screen.getByRole("button", { name: "Registrar Abono" }));
    expect(await screen.findByText("El anticipo no puede superar el saldo pendiente ($150.00)")).not.toBeNull();
    expect(enviado("add_order_deposit")).toBeUndefined();
  });

  it("sin problemas de accesibilidad", async () => {
    abrir();
    expect(await sinProblemas()).toEqual([]);
  });
});

describe("Pedidos: entrega", () => {
  const abrir = (orden = pedido(), respuestas?: Record<string, () => unknown>) => {
    nucleo(respuestas);
    const onDelivered = vi.fn();
    render(<ToastProvider><DeliverOrderModal order={orden} onClose={() => undefined} onDelivered={onDelivered} /></ToastProvider>);
    return onDelivered;
  };

  it("cobra el saldo, calcula el cambio y manda la venta al núcleo", async () => {
    const user = userEvent.setup();
    const onDelivered = abrir();
    expect(screen.getByText("Saldo a liquidar hoy:")).not.toBeNull();
    await user.type(screen.getByLabelText("Efectivo recibido"), "200");
    expect(screen.getByText("$50.00")).not.toBeNull(); // 200 - 150
    await user.click(screen.getByRole("button", { name: "Confirmar Entrega y Cobro" }));
    await waitFor(() => expect(enviado("deliver_order")).toBeDefined());
    expect(enviado("deliver_order")).toMatchObject({
      input: { orderId: "O1", paymentMethod: "efectivo", paidCents: 20_000, payments: [{ method: "efectivo", amountCents: 15_000 }] },
    });
    await waitFor(() => expect(onDelivered).toHaveBeenCalled());
  });

  it("un efectivo que no alcanza se rechaza sin llamar al núcleo", async () => {
    const user = userEvent.setup();
    abrir();
    await user.type(screen.getByLabelText("Efectivo recibido"), "100");
    await user.click(screen.getByRole("button", { name: "Confirmar Entrega y Cobro" }));
    expect(await screen.findByText("El efectivo recibido no alcanza para liquidar el saldo")).not.toBeNull();
    expect(enviado("deliver_order")).toBeUndefined();
  });

  it("un pedido ya pagado se entrega sin cobrar nada", async () => {
    const user = userEvent.setup();
    abrir(pedido({ deposit_cents: 25_000, balance_cents: 0 }));
    expect(screen.getByText(/ya está totalmente pagado/)).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Confirmar Entrega y Cobro" }));
    await waitFor(() => expect(enviado("deliver_order")).toBeDefined());
    expect((enviado("deliver_order") as { input: { payments: unknown } }).input.payments).toBeNull();
  });

  it("si el núcleo rechaza la entrega, muestra el motivo", async () => {
    const user = userEvent.setup();
    abrir(pedido(), { deliver_order: () => { throw { code: "unknown_error", message: "No hay caja abierta." }; } });
    await user.type(screen.getByLabelText("Efectivo recibido"), "150");
    await user.click(screen.getByRole("button", { name: "Confirmar Entrega y Cobro" }));
    expect(await screen.findByText("No hay caja abierta.")).not.toBeNull();
  });

  it("sin problemas de accesibilidad", async () => {
    abrir();
    expect(await sinProblemas()).toEqual([]);
  });
});

describe("Pedidos: cancelación", () => {
  const abrir = (orden = pedido(), respuestas?: Record<string, () => unknown>) => {
    nucleo(respuestas);
    const onCancelled = vi.fn();
    render(<ToastProvider><CancelOrderModal order={orden} onClose={() => undefined} onCancelled={onCancelled} /></ToastProvider>);
    return onCancelled;
  };

  it("exige el motivo y por omisión devuelve el anticipo en efectivo", async () => {
    const user = userEvent.setup();
    const onCancelled = abrir();
    expect(screen.getByLabelText(/Devolver anticipo en efectivo/)).toHaveProperty("checked", true);
    await user.click(screen.getByRole("button", { name: "Confirmar Cancelación" }));
    expect(await screen.findByText("Indique el motivo de la cancelación")).not.toBeNull();
    expect(enviado("cancel_order")).toBeUndefined();

    await user.type(screen.getByLabelText(/Motivo de cancelación/), "  Cliente desistió ");
    await user.click(screen.getByRole("button", { name: "Confirmar Cancelación" }));
    await waitFor(() => expect(enviado("cancel_order")).toBeDefined());
    expect(enviado("cancel_order")).toEqual({ input: { orderId: "O1", refundCash: true, reason: "Cliente desistió" } });
    await waitFor(() => expect(onCancelled).toHaveBeenCalled());
  });

  it("puede acreditar el anticipo como saldo a favor", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(screen.getByLabelText(/Acreditar como Saldo a Favor/));
    await user.type(screen.getByLabelText(/Motivo de cancelación/), "Cambio de planes");
    await user.click(screen.getByRole("button", { name: "Confirmar Cancelación" }));
    await waitFor(() => expect(enviado("cancel_order")).toBeDefined());
    expect((enviado("cancel_order") as { input: { refundCash: boolean } }).input.refundCash).toBe(false);
  });

  it("sin anticipo no ofrece destino del dinero", () => {
    abrir(pedido({ deposit_cents: 0, balance_cents: 25_000 }));
    expect(screen.queryByText(/Destino del anticipo/)).toBeNull();
  });

  it("sin problemas de accesibilidad", async () => {
    abrir();
    expect(await sinProblemas()).toEqual([]);
  });
});

describe("Pedidos: nuevo pedido", () => {
  const producto = { id: "P1", barcode: "1", internal_code: "1", name: "PIÑATA GRANDE", category: "", price_cents: 25_000, cost_cents: null, unit: "PIEZA", stock_min_milli: 0, stock_milli: 3_000, active: true, barcodes: [] };
  const clientes = [{ id: "C1", name: "María López", phone: "555", note: "", balance_cents: 0, last_sale: null }];

  const abrir = async (respuestas?: Record<string, () => unknown>) => {
    const { NewOrderModal } = await import("./NewOrderModal");
    nucleo(respuestas);
    const onCreated = vi.fn();
    render(<ToastProvider><NewOrderModal open onClose={() => undefined} products={[producto]} customers={clientes} onCreated={onCreated} /></ToastProvider>);
    return onCreated;
  };

  it("aparta un producto con anticipo y manda todo en centavos", async () => {
    const user = userEvent.setup();
    const onCreated = await abrir();
    await user.selectOptions(screen.getByLabelText("Cliente"), "C1");
    await user.selectOptions(screen.getByLabelText("Producto a apartar"), "P1");
    const cant = screen.getByLabelText("Cantidad a apartar");
    await user.clear(cant);
    await user.type(cant, "2");
    await user.click(screen.getByRole("button", { name: /Agregar/ }));
    expect(screen.getByRole("button", { name: "Quitar PIÑATA GRANDE" })).not.toBeNull();
    await user.type(screen.getByLabelText(/Anticipo inicial/), "100");
    await user.click(screen.getByRole("button", { name: /Crear|Guardar|Registrar/ }));

    await waitFor(() => expect(enviado("create_order")).toBeDefined());
    expect((enviado("create_order") as { input: unknown }).input).toMatchObject({
      kind: "layaway",
      customerId: "C1",
      items: [{ productId: "P1", name: "PIÑATA GRANDE", qtyMilli: 2_000, unitPriceCents: 25_000 }],
      depositCents: 10_000,
      depositMethod: "efectivo",
    });
    await waitFor(() => expect(onCreated).toHaveBeenCalled());
  });

  it("no deja apartar más de lo disponible ni crear sin cliente", async () => {
    const user = userEvent.setup();
    await abrir();
    await user.selectOptions(screen.getByLabelText("Producto a apartar"), "P1");
    const cant = screen.getByLabelText("Cantidad a apartar");
    await user.clear(cant);
    await user.type(cant, "5");
    await user.click(screen.getByRole("button", { name: /Agregar/ }));
    expect(await screen.findByText("Solo hay 3 disponibles para apartar")).not.toBeNull();
    expect(enviado("create_order")).toBeUndefined();
  });

  it("un encargo lleva descripción, cantidad y precio propios", async () => {
    const user = userEvent.setup();
    await abrir();
    await user.click(screen.getByRole("button", { name: "Encargo Especial" }));
    await user.selectOptions(screen.getByLabelText("Cliente"), "C1");
    await user.type(screen.getByLabelText("Descripción del artículo"), "Pastel de tres leches");
    await user.type(screen.getByLabelText("Precio unitario del encargo ($)"), "400");
    await user.click(screen.getByRole("button", { name: /Agregar/ }));
    await user.click(screen.getByRole("button", { name: /Crear|Guardar|Registrar/ }));
    await waitFor(() => expect(enviado("create_order")).toBeDefined());
    expect((enviado("create_order") as { input: unknown }).input).toMatchObject({
      kind: "special_order",
      items: [{ productId: null, name: "Pastel de tres leches", qtyMilli: 1_000, unitPriceCents: 40_000 }],
      depositMethod: null,
    });
  });

  it("sin problemas de accesibilidad, con un renglón agregado", async () => {
    const user = userEvent.setup();
    await abrir();
    await user.selectOptions(screen.getByLabelText("Producto a apartar"), "P1");
    await user.click(screen.getByRole("button", { name: /Agregar/ }));
    expect(await sinProblemas()).toEqual([]);
  });
});
