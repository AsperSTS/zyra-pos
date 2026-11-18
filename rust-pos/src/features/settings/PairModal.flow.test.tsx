// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ToastProvider } from "../../components/ui";
import { PairModal } from "./PairModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
// La cámara no existe en jsdom: el lector se reemplaza por un botón que "escanea" un código.
vi.mock("../../components/LazyScanner", () => ({
  Scanner: ({ open, onScan }: { open: boolean; onScan: (t: string) => void }) =>
    open ? <button onClick={() => onScan("ZYRA1:desde-la-camara")}>Simular lectura de la cámara</button> : null,
}));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];
const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };

function abrir(respuestas: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  const onSaved = vi.fn(async () => undefined);
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (respuestas[cmd]) return respuestas[cmd](a);
    if (cmd === "start_pairing") return { svg: '<svg viewBox="0 0 10 10"><rect width="10" height="10"/></svg>', code: "ZYRA1:mi-codigo" };
    if (cmd === "pair_with") return { device_id: "E1", name: "Celular de Ana", address: "1.1.1.1:1" };
    return null;
  });
  render(<ToastProvider><PairModal open onClose={() => undefined} onSaved={onSaved} /></ToastProvider>);
  return onSaved;
}

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Emparejar equipo", () => {
  it("muestra el código QR de este equipo con un nombre y avisa que vence", async () => {
    abrir();
    expect(await screen.findByRole("img", { name: /Código QR para emparejar/ })).not.toBeNull();
    expect(screen.getByText(/Vence en 5 minutos/)).not.toBeNull();
    expect(calls.filter((c) => c.cmd === "start_pairing")).toHaveLength(1);
  });

  it("las dos formas de emparejar son pestañas y dicen cuál está activa", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByRole("img", { name: /Código QR/ });
    expect(screen.getByRole("tab", { name: "Mostrar código" }).getAttribute("aria-selected")).toBe("true");
    await user.click(screen.getByRole("tab", { name: "Escanear código" }));
    expect(screen.getByRole("tab", { name: "Escanear código" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("tab", { name: "Mostrar código" }).getAttribute("aria-selected")).toBe("false");
  });

  it("pegar el código del otro equipo conecta y avisa", async () => {
    const user = userEvent.setup();
    const onSaved = abrir();
    await user.click(await screen.findByRole("tab", { name: "Escanear código" }));
    await user.type(screen.getByLabelText("O pega el código"), "  ZYRA1:codigo-del-otro  ");
    await user.click(screen.getByRole("button", { name: "Conectar" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "pair_with")).toBe(true));
    expect(calls.find((c) => c.cmd === "pair_with")?.args).toEqual({ input: { code: "ZYRA1:codigo-del-otro" } });
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(await screen.findByText("Conectado con Celular de Ana")).not.toBeNull();
  });

  it("leer el código con la cámara conecta igual", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(await screen.findByRole("tab", { name: "Escanear código" }));
    await user.click(screen.getByRole("button", { name: /Abrir cámara/ }));
    await user.click(screen.getByRole("button", { name: "Simular lectura de la cámara" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "pair_with")).toBe(true));
    expect(calls.find((c) => c.cmd === "pair_with")?.args).toEqual({ input: { code: "ZYRA1:desde-la-camara" } });
  });

  it("sin código no conecta y lo dice como alerta", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(await screen.findByRole("tab", { name: "Escanear código" }));
    await user.click(screen.getByRole("button", { name: "Conectar" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Escanee o pegue el código del otro equipo.");
    expect(calls.some((c) => c.cmd === "pair_with")).toBe(false);
  });

  it("si el otro equipo rechaza el código, muestra el motivo", async () => {
    const user = userEvent.setup();
    abrir({ pair_with: () => { throw { code: "unknown_error", message: "El código venció o ya se usó. Genera uno nuevo en el otro equipo." }; } });
    await user.click(await screen.findByRole("tab", { name: "Escanear código" }));
    await user.type(screen.getByLabelText("O pega el código"), "ZYRA1:viejo");
    await user.click(screen.getByRole("button", { name: "Conectar" }));
    expect((await screen.findByRole("alert")).textContent).toContain("El código venció o ya se usó.");
  });

  it("si no se puede generar el código, lo dice en vez de quedarse cargando", async () => {
    abrir({ start_pairing: () => { throw { code: "unknown_error", message: "No hay red local." }; } });
    expect((await screen.findByRole("alert")).textContent).toContain("No hay red local.");
  });

  it("sin problemas de accesibilidad en las dos pestañas", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByRole("img", { name: /Código QR/ });
    expect((await axe.run(document.body, regla)).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
    await user.click(screen.getByRole("tab", { name: "Escanear código" }));
    expect((await axe.run(document.body, regla)).violations.map((v) => v.id)).toEqual([]);
  });
});
