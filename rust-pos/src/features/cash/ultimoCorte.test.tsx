// @vitest-environment jsdom
/**
 * Último corte con la caja cerrada: un turno cerrado sin contar (el que Eleventa dejó abierto se
 * importa así) no tiene diferencia; mostrar «$0.00» haría creer que la caja cuadró.
 */
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { LastCashClose } from "../../bindings/LastCashClose";
import { ToastProvider } from "../../components/ui";
import { CashScreen } from "./CashScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("../auth/AuthContext", () => ({
  useAuth: () => ({ user: { id: "U1", username: "D", displayName: "D", role: "owner", permissions: [] } }),
}));

afterEach(cleanup);

const corte = (parcial: Partial<LastCashClose>): LastCashClose => ({
  id: "S1",
  opened_at: Date.UTC(2026, 3, 10, 17),
  closed_at: Date.UTC(2026, 3, 10, 23),
  opening_cents: 50_000,
  counted_cents: null,
  expected_cents: 80_000,
  difference_cents: null,
  ...parcial,
});

const pantalla = (last: LastCashClose) =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ToastProvider>
        <CashScreen cash={{ open: false, last }} reload={async () => undefined} />
      </ToastProvider>
    </QueryClientProvider>,
  );

/** Lo que dice la columna «Diferencia» del último corte. */
const diferencia = () => screen.getByText("Diferencia").parentElement!;

describe("Caja: último corte", () => {
  it("un corte sin conteo dice «Sin conteo», no una diferencia de cero", () => {
    pantalla(corte({ counted_cents: null, difference_cents: 0 }));
    expect(diferencia().textContent).toContain("Sin conteo");
    expect(diferencia().textContent).not.toContain("$0.00");
  });

  it("un corte contado con faltante muestra la diferencia en rojo", () => {
    pantalla(corte({ counted_cents: 79_500, difference_cents: -500 }));
    const cifra = diferencia().querySelector(".tabular-nums")!;
    expect(cifra.textContent).toContain("$5.00");
    expect(cifra.className).toContain("text-danger");
  });

  it("un corte contado que cuadra muestra $0.00 sin alarma", () => {
    pantalla(corte({ counted_cents: 80_000, difference_cents: 0 }));
    const cifra = diferencia().querySelector(".tabular-nums")!;
    expect(cifra.textContent).toContain("$0.00");
    expect(cifra.className).not.toContain("text-danger");
  });
});
