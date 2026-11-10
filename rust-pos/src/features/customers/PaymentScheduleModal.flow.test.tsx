// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Customer } from "../../bindings";
import { ToastProvider } from "../../components/ui";
import { PaymentScheduleModal } from "./PaymentScheduleModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];
const cliente: Customer = { id: "C1", name: "María López", phone: "555", note: "", balance_cents: 30_000, last_sale: null };

const credito = (id: string, status: string, monto: number, resta: number) => ({
  id, customer_id: "C1", customer_name: "María López", amount_cents: monto, paid_cents: monto - resta, balance_cents: resta,
  progress_pct: 0, due_at: 1_800_000_000_000, note: "", created_at: 1_799_000_000_000, from_cash: false, status,
});

function abrir(respuestas: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  const onUpdated = vi.fn();
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (respuestas[cmd]) return respuestas[cmd](a);
    if (cmd === "list_loans") return [credito("L1", "vigente", 50_000, 30_000), credito("L2", "liquidado", 10_000, 0)];
    if (cmd === "loan_detail") {
      return { ...credito("L1", "vigente", 50_000, 30_000), payments: [{ id: "A1", amount_cents: 20_000, created_at: 1_799_500_000_000, method: "efectivo", note: "" }] };
    }
    if (cmd === "grant_loan") return { id: "L3" };
    return null;
  });
  render(
    <ToastProvider>
      <PaymentScheduleModal customer={cliente} onClose={() => undefined} onUpdated={onUpdated} />
    </ToastProvider>,
  );
  return onUpdated;
}

const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Calendario de pagos y créditos", () => {
  it("lista los créditos del cliente con su estado y lo que resta", async () => {
    abrir();
    expect(await screen.findByText("$500.00")).not.toBeNull();
    expect(screen.getByText("$300.00")).not.toBeNull();
    expect(screen.getByText("vigente")).not.toBeNull();
    expect(screen.getByText("liquidado")).not.toBeNull();
    expect(calls.find((c) => c.cmd === "list_loans")?.args).toEqual({ customerId: "C1" });
  });

  it("abrir un crédito muestra su historial de abonos, también con el teclado", async () => {
    const user = userEvent.setup();
    abrir();
    const fila = await screen.findByRole("button", { name: /\$500\.00/ });
    fila.focus();
    await user.keyboard("{Enter}");
    expect(await screen.findByText("Historial de abonos (1)")).not.toBeNull();
    expect(screen.getByText("+$200.00")).not.toBeNull();
    expect(fila.getAttribute("aria-expanded")).toBe("true");
    expect(calls.find((c) => c.cmd === "loan_detail")?.args).toEqual({ id: "L1" });
  });

  it("un crédito nuevo manda el monto en centavos y el plazo en una fecha futura", async () => {
    const user = userEvent.setup();
    const onUpdated = abrir();
    await screen.findByText("$500.00");
    await user.click(screen.getByRole("button", { name: /Nuevo crédito/ }));
    await user.type(screen.getByLabelText("Monto ($)"), "750.50");
    const dias = screen.getByLabelText("Plazo en días");
    await user.clear(dias);
    await user.type(dias, "30");
    const antes = Date.now();
    await user.click(screen.getByRole("button", { name: "Registrar crédito" }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "grant_loan")).toBe(true));
    const entrada = calls.find((c) => c.cmd === "grant_loan")?.args.input as { amountCents: number; dueAt: number; customerId: string; fromCash: boolean };
    expect(entrada).toMatchObject({ customerId: "C1", amountCents: 75_050, fromCash: false });
    expect(entrada.dueAt).toBeGreaterThanOrEqual(antes + 30 * 86_400_000 - 5_000);
    await waitFor(() => expect(onUpdated).toHaveBeenCalled());
    expect(await screen.findByText("Crédito registrado correctamente")).not.toBeNull();
  });

  it("un monto en cero o un plazo imposible se rechazan con motivo y sin llamar al núcleo", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("$500.00");
    await user.click(screen.getByRole("button", { name: /Nuevo crédito/ }));
    await user.click(screen.getByRole("button", { name: "Registrar crédito" }));
    expect(await screen.findByText("Indica un monto mayor a cero.")).not.toBeNull();

    await user.type(screen.getByLabelText("Monto ($)"), "100");
    const dias = screen.getByLabelText("Plazo en días");
    await user.clear(dias);
    await user.type(dias, "-5");
    await user.click(screen.getByRole("button", { name: "Registrar crédito" }));
    expect(await screen.findByText("El plazo debe ser de 1 a 365 días.")).not.toBeNull();
    expect(calls.some((c) => c.cmd === "grant_loan")).toBe(false);
  });

  it("si no cargan los créditos dice por qué y no afirma que no hay", async () => {
    abrir({
      list_loans: () => {
        throw { code: "unknown_error", message: "No se pudo leer los créditos." };
      },
    });
    expect(await screen.findByText("No se pudo leer los créditos.")).not.toBeNull();
    expect(screen.queryByText("Este cliente no tiene créditos ni préstamos registrados.")).toBeNull();
  });

  it("sin créditos lo dice", async () => {
    abrir({ list_loans: () => [] });
    expect(await screen.findByText("Este cliente no tiene créditos ni préstamos registrados.")).not.toBeNull();
  });

  it("sin problemas de accesibilidad", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("$500.00");
    expect((await axe.run(document.body, regla)).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
    await user.click(screen.getByRole("button", { name: /Nuevo crédito/ }));
    expect((await axe.run(document.body, regla)).violations.map((v) => v.id)).toEqual([]);
  });
});
