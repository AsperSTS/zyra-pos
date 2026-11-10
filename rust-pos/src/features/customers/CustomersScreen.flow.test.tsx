// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Customer } from "../../bindings";
import { ToastProvider } from "../../components/ui";
import { CustomersScreen } from "./CustomersScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

const cliente = (id: string, name: string, balance: number): Customer => ({
  id,
  name,
  phone: "5551234567",
  note: "",
  balance_cents: balance,
  last_sale: null,
});

const lista = [cliente("C1", "María López", 15000), cliente("C2", "José Pérez", 0), cliente("C3", "Ana Núñez", -2500)];

function abrir() {
  const reload = vi.fn(async () => undefined);
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    return cmd === "save_customer" ? { id: "NUEVO" } : null;
  });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ToastProvider>
        <CustomersScreen customers={lista} reload={reload} />
      </ToastProvider>
    </QueryClientProvider>,
  );
  return { reload };
}

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Clientes: lista, filtros y alta", () => {
  it("resume lo que se debe y lo que hay a favor", () => {
    abrir();
    expect(screen.getByText("Debe $150.00")).not.toBeNull();
    expect(screen.getByText("Saldo a favor $25.00")).not.toBeNull();
    expect(screen.getByText("Con deuda (1)")).not.toBeNull();
  });

  it("filtra por deuda y busca sin acentos ni mayúsculas", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(screen.getByRole("button", { name: "Con deuda (1)" }));
    expect(screen.queryByText("José Pérez")).toBeNull();
    expect(screen.getByText("María López")).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "Todos" }));
    await user.type(screen.getByPlaceholderText("Buscar por nombre, teléfono o RFC…"), "nunez");
    expect(screen.getByText("Ana Núñez")).not.toBeNull();
    expect(screen.queryByText("María López")).toBeNull();
  });

  it("una búsqueda sin resultados lo dice sin ofrecer crear", async () => {
    const user = userEvent.setup();
    abrir();
    await user.type(screen.getByPlaceholderText("Buscar por nombre, teléfono o RFC…"), "zzz");
    expect(await screen.findByText("Ningún cliente coincide con la búsqueda.")).not.toBeNull();
  });

  it("crear cliente sin nombre muestra el motivo y no llama al núcleo", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(screen.getAllByRole("button", { name: /Nuevo cliente/ })[0]!);
    await user.click(screen.getByRole("button", { name: "Crear cliente" }));
    expect(calls.some((c) => c.cmd === "save_customer")).toBe(false);
    expect(screen.queryByText(/object Object|ZodError/)).toBeNull();
  });

  it("crear cliente manda los datos limpios y recarga", async () => {
    const user = userEvent.setup();
    const { reload } = abrir();
    await user.click(screen.getAllByRole("button", { name: /Nuevo cliente/ })[0]!);
    await user.type(screen.getByPlaceholderText("MARÍA LÓPEZ"), "  Luis Ramos ");
    await user.type(screen.getByPlaceholderText("555 123 4567"), "5559876543");
    await user.click(screen.getByRole("button", { name: "Crear cliente" }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "save_customer")).toBe(true));
    expect(calls.find((c) => c.cmd === "save_customer")?.args.input).toMatchObject({
      id: null,
      name: "Luis Ramos",
      phone: "5559876543",
      taxId: null,
    });
    await waitFor(() => expect(reload).toHaveBeenCalled());
  });

  it("un abono se manda en centavos y confirma con el monto", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(screen.getAllByRole("button", { name: /Abonar/ })[0]!);
    await user.type(screen.getByLabelText("Monto del abono ($)"), "50.25");
    await user.click(screen.getByRole("button", { name: "Registrar abono" }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "add_payment")).toBe(true));
    expect(calls.find((c) => c.cmd === "add_payment")?.args.input).toMatchObject({
      customerId: "C1",
      amountCents: 5025,
      method: "efectivo",
    });
    expect(await screen.findByText("Abono de $50.25 registrado correctamente")).not.toBeNull();
  });
});
