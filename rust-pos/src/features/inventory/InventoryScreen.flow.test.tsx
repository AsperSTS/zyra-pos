// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ToastProvider } from "../../components/ui";
import { InventoryScreen } from "./InventoryScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

function abrir(conflictos: Array<{ barcode: string; product_count: number }> = []) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "inventory_summary") return { count: 12, value_cents: 345600, low: 2, oversold: 1 };
    if (cmd === "list_code_conflicts") return conflictos;
    if (cmd === "list_products") return [];
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ToastProvider>
        <InventoryScreen products={[]} reload={vi.fn(async () => undefined)} />
      </ToastProvider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Inventario: totales, filtros y conflictos", () => {
  it("muestra los totales que calcula el núcleo", async () => {
    abrir();
    expect(await screen.findByText("$3,456.00")).not.toBeNull();
    expect(screen.getByText("12")).not.toBeNull();
  });

  it("un filtro pide al núcleo solo esos productos", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("$3,456.00");
    await user.click(screen.getByRole("button", { name: /Bajo mínimo|bajo/i }));
    await waitFor(() =>
      expect(calls.some((c) => c.cmd === "list_products" && c.args.filter === "bajo")).toBe(true),
    );
  });

  it("avisa de los códigos en conflicto y los muestra con el botón", async () => {
    const user = userEvent.setup();
    abrir([{ barcode: "7501", product_count: 2 }]);
    expect(await screen.findByText(/Hay 1 código\(s\) en conflicto/)).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Ver conflictos" }));
    expect(screen.queryByText(/AppError|undefined/)).toBeNull();
  });
});
