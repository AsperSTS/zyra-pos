// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Product } from "../../bindings";
import { ToastProvider } from "../../components/ui";
import { ConflictResolutionModal } from "./ConflictResolutionModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];
const prod = (id: string, name: string, price: number, stock: number): Product => ({
  id, barcode: "7501", internal_code: id, name, category: "", price_cents: price, cost_cents: null,
  unit: "PIEZA", stock_min_milli: 0, stock_milli: stock, active: true, barcodes: [],
});
const dos = [prod("A", "REFRESCO CHICO", 1500, 4000), prod("B", "REFRESCO GRANDE", 2500, 9000)];

function abrir(respuestas: Record<string, () => unknown> = {}) {
  const onResolved = vi.fn();
  const onClose = vi.fn();
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (respuestas[cmd]) return respuestas[cmd]();
    if (cmd === "matches_by_code") return dos;
    return { ok: true };
  });
  render(
    <ToastProvider>
      <ConflictResolutionModal open barcode="7501" onClose={onClose} onResolved={onResolved} />
    </ToastProvider>,
  );
  return { onResolved, onClose };
}

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Resolver conflicto de código", () => {
  it("lista los productos que comparten el código y propone el primero", async () => {
    abrir();
    expect(await screen.findByRole("button", { name: /REFRESCO CHICO/ })).not.toBeNull();
    expect(screen.getByRole("button", { name: /REFRESCO GRANDE/ })).not.toBeNull();
    expect(screen.getByText("Varios productos comparten el código: 7501")).not.toBeNull();
    expect(screen.getByRole("button", { name: /REFRESCO CHICO/ }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("button", { name: /REFRESCO GRANDE/ }).getAttribute("aria-pressed")).toBe("false");
  });

  it("al elegir otro producto lo dice y resuelve con ese", async () => {
    const user = userEvent.setup();
    const { onResolved, onClose } = abrir();
    await user.click(await screen.findByRole("button", { name: /REFRESCO GRANDE/ }));
    expect(screen.getByText("conservará el código", { exact: false }).textContent).toContain("REFRESCO GRANDE");
    await user.click(screen.getByRole("button", { name: "Resolver conflicto" }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "resolve_code_conflict")).toBe(true));
    expect(calls.find((c) => c.cmd === "resolve_code_conflict")?.args).toEqual({ barcode: "7501", chosenProductId: "B" });
    await waitFor(() => expect(onResolved).toHaveBeenCalled());
    expect(onClose).toHaveBeenCalled();
    expect(await screen.findByText("Conflicto de código resuelto")).not.toBeNull();
  });

  it("si el núcleo rechaza la resolución, muestra el motivo y no cierra", async () => {
    const user = userEvent.setup();
    const { onResolved, onClose } = abrir({
      resolve_code_conflict: () => {
        throw { code: "unknown_error", message: "No tiene permiso para resolver conflictos." };
      },
    });
    await user.click(await screen.findByRole("button", { name: "Resolver conflicto" }));
    expect(await screen.findByText("No tiene permiso para resolver conflictos.")).not.toBeNull();
    expect(onResolved).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("si no cargan los productos, dice por qué y no deja resolver a ciegas", async () => {
    abrir({
      matches_by_code: () => {
        throw { code: "unknown_error", message: "No se pudo leer el catálogo." };
      },
    });
    expect(await screen.findByText("No se pudo leer el catálogo.")).not.toBeNull();
    expect((screen.getByRole("button", { name: "Resolver conflicto" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("sin problemas de accesibilidad", async () => {
    abrir();
    await screen.findByRole("button", { name: /REFRESCO CHICO/ });
    const r = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
    expect(r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
  });
});
