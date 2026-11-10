// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ToastProvider } from "../../components/ui";
import { QuarantineModal } from "./QuarantineModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];
const item = (id: string, nombre: string, reason: string, status = "quarantined") => ({
  quarantine_id: id, device_id: `D-${id}`, device_name: nombre, reason, quarantined_at: 1_799_928_000_000, status, resolution_note: null,
});

function abrir(respuestas: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  const onResolved = vi.fn();
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (respuestas[cmd]) return respuestas[cmd](a);
    if (cmd === "list_quarantine") {
      return [item("Q1", "Celular de Ana", "device_revoked"), item("Q2", "Caja del fondo", "hash_chain_broken"), item("Q3", "Tableta vieja", "device_revoked", "accepted")];
    }
    return { ok: true };
  });
  render(<ToastProvider><QuarantineModal open onClose={() => undefined} onResolved={onResolved} /></ToastProvider>);
  return onResolved;
}

const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Ventas por revisar", () => {
  it("lista lo que llegó con el motivo en español, nunca con claves técnicas", async () => {
    abrir();
    expect(await screen.findByText("Equipo: Celular de Ana")).not.toBeNull();
    expect(screen.getAllByText(/Llegó de un equipo dado de baja/).length).toBeGreaterThan(0);
    expect(screen.getByText(/no coinciden con los anteriores/)).not.toBeNull();
    expect(screen.queryByText(/device_revoked|hash_chain_broken/)).toBeNull();
    expect(screen.getByText("Aceptado")).not.toBeNull();
  });

  it("aceptar pide confirmar antes de que cuente en el negocio", async () => {
    const user = userEvent.setup();
    const onResolved = abrir();
    await user.click(await screen.findByRole("button", { name: "Aceptar lo de Celular de Ana" }));
    expect(calls.some((c) => c.cmd === "resolve_quarantine")).toBe(false);
    expect(await screen.findByText(/ya contará en el negocio/)).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "Confirmar y aceptar" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "resolve_quarantine")).toBe(true));
    expect(calls.find((c) => c.cmd === "resolve_quarantine")?.args).toMatchObject({ quarantineId: "Q1", accept: true });
    await waitFor(() => expect(onResolved).toHaveBeenCalled());
    expect(await screen.findByText("Aceptado: ya cuenta en el negocio")).not.toBeNull();
  });

  it("se puede arrepentir antes de confirmar", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(await screen.findByRole("button", { name: "Aceptar lo de Celular de Ana" }));
    await user.click(screen.getByRole("button", { name: "No aceptar" }));
    expect(calls.some((c) => c.cmd === "resolve_quarantine")).toBe(false);
    expect(screen.getByRole("button", { name: "Aceptar lo de Celular de Ana" })).not.toBeNull();
  });

  it("descartar se hace directo y cada botón dice de qué equipo es", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(await screen.findByRole("button", { name: "Descartar lo de Caja del fondo" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "resolve_quarantine")).toBe(true));
    expect(calls.find((c) => c.cmd === "resolve_quarantine")?.args).toMatchObject({ quarantineId: "Q2", accept: false });
    expect(await screen.findByText("Descartado")).not.toBeNull();
  });

  it("si falla la resolución, muestra el motivo", async () => {
    const user = userEvent.setup();
    abrir({ resolve_quarantine: () => { throw { code: "unknown_error", message: "Solo el dueño puede resolver esto." }; } });
    await user.click(await screen.findByRole("button", { name: "Descartar lo de Caja del fondo" }));
    expect(await screen.findByText("Solo el dueño puede resolver esto.")).not.toBeNull();
  });

  it("si no carga la lista, lo dice y no afirma que no hay nada pendiente", async () => {
    abrir({ list_quarantine: () => { throw { code: "unknown_error", message: "No se pudo leer la lista." }; } });
    expect(await screen.findByText("No se pudo leer la lista.")).not.toBeNull();
    expect(screen.queryByText("No hay nada pendiente por revisar.")).toBeNull();
  });

  it("sin pendientes lo dice", async () => {
    abrir({ list_quarantine: () => [] });
    expect(await screen.findByText("No hay nada pendiente por revisar.")).not.toBeNull();
  });

  it("sin problemas de accesibilidad", async () => {
    abrir();
    await screen.findByText("Equipo: Celular de Ana");
    expect((await axe.run(document.body, regla)).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
  });
});
