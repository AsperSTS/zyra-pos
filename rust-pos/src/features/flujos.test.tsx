// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Customer, Product } from "../bindings";
import { ToastProvider } from "../components/ui";
import { OrdersScreen } from "./orders/OrdersScreen";
import { NewPromotionModal } from "./promotions/NewPromotionModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

type Call = { cmd: string; args: Record<string, unknown> };
const calls: Call[] = [];

const producto = (id: string, name: string, price: number): Product => ({
  id,
  barcode: `750${id}`,
  internal_code: id,
  name,
  category: "VARIOS",
  price_cents: price,
  cost_cents: null,
  unit: "PIEZA",
  stock_min_milli: 0,
  stock_milli: 10000,
  active: true,
  barcodes: [],
});

const cliente = { id: "C1", name: "María López", phone: "5551234567", balance_cents: 0 } as unknown as Customer;

function nucleo(responses: Record<string, (args: Record<string, unknown>) => unknown>) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    const handler = responses[cmd];
    return handler ? handler(a) : null;
  });
}

const conProveedores = (children: React.ReactNode) => (
  <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
    <ToastProvider>{children}</ToastProvider>
  </QueryClientProvider>
);

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Promociones: el asistente de nueva promoción", () => {
  const abrir = () => {
    const onCreated = vi.fn(async () => undefined);
    const onClose = vi.fn();
    render(
      conProveedores(
        <NewPromotionModal
          open
          products={[producto("1001", "REFRESCO", 1800), producto("1002", "PIÑATA GRANDE", 25000)]}
          customers={[cliente]}
          onClose={onClose}
          onCreated={onCreated}
        />,
      ),
    );
    return { onCreated, onClose };
  };

  it("crea un 2×1 en cuatro pasos y manda la regla al núcleo", async () => {
    nucleo({ create_promotion: () => ({ id: "PR1" }) });
    const user = userEvent.setup();
    const { onCreated, onClose } = abrir();

    expect(screen.getByText("Paso 1 de 4: Tipo de promoción")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Siguiente" }));

    // Paso 2: sin producto no avanza y lo dice.
    expect(screen.getByText("Paso 2 de 4: Productos y alcance")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Siguiente" }));
    expect(await screen.findByText("Selecciona al menos un producto.")).not.toBeNull();
    expect(screen.getByText("Paso 2 de 4: Productos y alcance")).not.toBeNull();

    // La búsqueda ignora acentos: "pinata" encuentra "PIÑATA GRANDE".
    await user.type(screen.getByPlaceholderText("Buscar por nombre o código…"), "pinata");
    expect(screen.queryByText("REFRESCO")).toBeNull();
    await user.click(screen.getByRole("checkbox", { name: /PIÑATA GRANDE/ }));
    await user.click(screen.getByRole("button", { name: "Siguiente" }));

    // Paso 3: lleva 2, paga 1 (valores del 2×1).
    expect(screen.getByText("Paso 3 de 4: Valores del descuento")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Siguiente" }));

    // Paso 4: resumen y guardar.
    expect(screen.getByText("Paso 4 de 4: Vigencia y confirmación")).not.toBeNull();
    expect(screen.getByText("1 producto")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: /Confirmar y guardar/ }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "create_promotion")).toBe(true));
    const input = calls.find((c) => c.cmd === "create_promotion")?.args.input;
    expect(input).toEqual({
      name: "Promoción 2x1",
      kind: "n_por_m",
      rulePayload: { buy: 2, pay: 1 },
      startAt: null,
      endAt: null,
      productIds: ["1002"],
    });
    await waitFor(() => expect(onCreated).toHaveBeenCalled());
    expect(onClose).toHaveBeenCalled();
  });

  it("mayoreo guarda el precio en centavos sin flotantes", async () => {
    nucleo({ create_promotion: () => ({ id: "PR2" }) });
    const user = userEvent.setup();
    abrir();

    await user.click(screen.getByRole("radio", { name: /Mayoreo por volumen/ }));
    await user.click(screen.getByRole("button", { name: "Siguiente" }));
    await user.click(screen.getByRole("checkbox", { name: /REFRESCO/ }));
    await user.click(screen.getByRole("button", { name: "Siguiente" }));

    // Sin precio no avanza; con "1,234.50" queda en 123450 centavos.
    await user.click(screen.getByRole("button", { name: "Siguiente" }));
    expect(await screen.findByText("Ingresa un precio de mayoreo válido.")).not.toBeNull();
    await user.type(screen.getByLabelText("Precio unitario de mayoreo ($)"), "1,234.50");
    await user.click(screen.getByRole("button", { name: "Siguiente" }));
    await user.click(screen.getByRole("button", { name: /Confirmar y guardar/ }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "create_promotion")).toBe(true));
    const input = calls.find((c) => c.cmd === "create_promotion")?.args.input as { kind: string; rulePayload: unknown };
    expect(input.kind).toBe("wholesale");
    expect(input.rulePayload).toEqual({ min_qty_milli: 12000, wholesale_price_cents: 123450 });
  });
});

const pedido = (over: Record<string, unknown>) => ({
  id: "O1",
  kind: "layaway",
  status: "pending",
  customer_id: "C1",
  customer_name: "María López",
  customer_phone: "5551234567",
  note: "",
  items: [{ name: "PIÑATA GRANDE", qty_milli: 1000, subtotal_cents: 25000 }],
  due_date: null,
  created_at: 1_799_928_000_000,
  total_cents: 25000,
  deposit_cents: 10000,
  balance_cents: 15000,
  ...over,
});

describe("Pedidos: lista, pestañas y acciones", () => {
  const abrir = () =>
    render(conProveedores(<OrdersScreen products={[producto("1001", "REFRESCO", 1800)]} customers={[cliente]} reloadBootstrap={vi.fn(async () => undefined)} />));

  it("muestra los pedidos, filtra por pestaña y busca sin acentos", async () => {
    nucleo({
      list_orders: () => [
        pedido({ id: "O1" }),
        pedido({ id: "O2", kind: "special_order", status: "ready", customer_name: "José Pérez", items: [{ name: "PASTEL", qty_milli: 1000, subtotal_cents: 40000 }] }),
      ],
    });
    const user = userEvent.setup();
    abrir();

    expect(await screen.findByText("María López", { exact: false })).not.toBeNull();
    expect(screen.getByText("José Pérez", { exact: false })).not.toBeNull();
    expect(screen.getByText("Todos (2)")).not.toBeNull();

    await user.click(screen.getByRole("tab", { name: "Listos (1)" }));
    expect(screen.queryByText("María López", { exact: false })).toBeNull();
    expect(screen.getByText("José Pérez", { exact: false })).not.toBeNull();

    await user.click(screen.getByRole("tab", { name: "Todos (2)" }));
    await user.type(screen.getByLabelText("Buscar pedido"), "jose");
    expect(screen.queryByText("María López", { exact: false })).toBeNull();
    expect(screen.getByText("José Pérez", { exact: false })).not.toBeNull();
  });

  it("marcar listo avisa al núcleo y confirma con un mensaje", async () => {
    nucleo({ list_orders: () => [pedido({ id: "O1" })], mark_order_ready: () => ({ ok: true }) });
    const user = userEvent.setup();
    abrir();

    await user.click(await screen.findByRole("button", { name: /Marcar listo/ }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "mark_order_ready")).toBe(true));
    expect(calls.find((c) => c.cmd === "mark_order_ready")?.args.orderId).toBe("O1");
    expect(await screen.findByText("Pedido marcado como listo para entrega")).not.toBeNull();
  });

  it("sin pedidos explica cómo crear el primero", async () => {
    nucleo({ list_orders: () => [] });
    abrir();
    const vacio = await screen.findByText("Sin pedidos registrados");
    expect(within(vacio.parentElement as HTMLElement).getByText(/Crea un apartado o encargo/)).not.toBeNull();
  });
});
