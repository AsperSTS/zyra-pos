// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ToastProvider } from "../../components/ui";
import { BiometricCard } from "./BiometricCard";
import { PrinterSettingsCard } from "./PrinterSettingsCard";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("../auth", () => ({ useAuth: () => ({ user: { id: "U1", username: "D", role: "owner", permissions: [] } }) }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];
const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };
const sinProblemas = async () =>
  (await axe.run(document.body, regla)).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`);

const impresora = (o: Record<string, unknown> = {}) => ({
  enabled: false, connectionType: "none", ip: "", port: 9100, paperWidth: "58mm", openDrawerOnSale: false, autoPrintOnSale: false, ...o,
});

function nucleo(respuestas: Record<string, (a: Record<string, unknown>) => unknown>) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (respuestas[cmd]) return respuestas[cmd](a);
    return null;
  });
}
const enviado = (cmd: string) => calls.find((c) => c.cmd === cmd)?.args;

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Ajustes › Impresora", () => {
  const abrir = (respuestas: Record<string, (a: Record<string, unknown>) => unknown> = {}) => {
    nucleo({
      get_printer_settings: () => impresora(),
      save_printer_settings: () => ({ success: true, message: "Ajustes de impresora guardados." }),
      test_printer: () => ({ success: true, message: "Ticket de prueba enviado." }),
      open_cash_drawer: () => ({ success: true, message: "Cajón abierto." }),
      ...respuestas,
    });
    render(<ToastProvider><PrinterSettingsCard /></ToastProvider>);
  };

  it("desactivada no pide dirección; al activarla la pide antes de guardar o probar", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("Impresora de tickets y cajón");
    expect(screen.queryByLabelText(/Dirección de la impresora/)).toBeNull();
    await user.selectOptions(screen.getByLabelText("Estado de impresora"), "enabled");
    expect(screen.getByLabelText(/Dirección de la impresora/)).toHaveProperty("value", "");

    await user.click(screen.getByRole("button", { name: /Guardar ajustes/ }));
    expect(await screen.findByText("Escriba la dirección de la impresora antes de guardar.")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: /Probar impresora/ }));
    expect(await screen.findByText("Escriba la dirección de la impresora antes de probar.")).not.toBeNull();
    expect(enviado("save_printer_settings")).toBeUndefined();
    expect(enviado("test_printer")).toBeUndefined();
  });

  it("guarda la dirección, el puerto y el papel que se eligieron", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("Impresora de tickets y cajón");
    await user.selectOptions(screen.getByLabelText("Estado de impresora"), "enabled");
    await user.type(screen.getByLabelText(/Dirección de la impresora/), " 192.168.1.50 ");
    await user.selectOptions(screen.getByLabelText("Ancho de papel"), "80mm");
    await user.click(screen.getByLabelText(/Imprimir ticket automáticamente/));
    await user.click(screen.getByRole("button", { name: /Guardar ajustes/ }));
    await waitFor(() => expect(enviado("save_printer_settings")).toBeDefined());
    expect(enviado("save_printer_settings")).toEqual({
      settings: { enabled: true, connectionType: "network", ip: "192.168.1.50", port: 9100, paperWidth: "80mm", openDrawerOnSale: false, autoPrintOnSale: true },
    });
    expect(await screen.findByText("Ajustes de impresora guardados.")).not.toBeNull();
  });

  it("probar la impresora y abrir el cajón usan lo configurado y dicen el resultado", async () => {
    const user = userEvent.setup();
    abrir({ get_printer_settings: () => impresora({ enabled: true, connectionType: "network", ip: "192.168.1.50" }) });
    await user.click(await screen.findByRole("button", { name: /Probar impresora/ }));
    expect(await screen.findByText("Ticket de prueba enviado.")).not.toBeNull();
    expect((enviado("test_printer") as { settings: { ip: string } }).settings.ip).toBe("192.168.1.50");
    await user.click(screen.getByRole("button", { name: /Abrir cajón/ }));
    expect(await screen.findByText("Cajón abierto.")).not.toBeNull();
  });

  it("si la impresora no responde, el motivo se ve", async () => {
    const user = userEvent.setup();
    abrir({
      get_printer_settings: () => impresora({ enabled: true, connectionType: "network", ip: "192.168.1.50" }),
      test_printer: () => ({ success: false, message: "La impresora no respondió en 192.168.1.50." }),
    });
    await user.click(await screen.findByRole("button", { name: /Probar impresora/ }));
    expect(await screen.findByText("La impresora no respondió en 192.168.1.50.")).not.toBeNull();
  });

  it("si no se pueden leer los ajustes, no se ofrece guardar los de fábrica encima de los reales", async () => {
    let falla = true;
    const user = userEvent.setup();
    abrir({
      get_printer_settings: () => {
        if (falla) throw { code: "unknown_error", message: "No se pudo leer la configuración." };
        return impresora({ enabled: true, connectionType: "network", ip: "192.168.1.50" });
      },
    });
    const alerta = await screen.findByRole("alert");
    expect(alerta.textContent).toContain("No se pudo leer la configuración de la impresora");
    expect(alerta.textContent).toContain("No se pudo leer la configuración.");
    expect(screen.queryByRole("button", { name: /Guardar ajustes/ })).toBeNull();
    falla = false;
    await user.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByLabelText(/Dirección de la impresora/)).toHaveProperty("value", "192.168.1.50");
  });

  it("sin problemas de accesibilidad, activada y desactivada", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("Impresora de tickets y cajón");
    expect(await sinProblemas()).toEqual([]);
    await user.selectOptions(screen.getByLabelText("Estado de impresora"), "enabled");
    expect(await sinProblemas()).toEqual([]);
  });
});

describe("Ajustes › Huella o rostro", () => {
  const abrir = (estado: Record<string, unknown> | null, respuestas: Record<string, () => unknown> = {}) => {
    nucleo({ biometric_status: () => estado, ...respuestas });
    render(<ToastProvider><BiometricCard /></ToastProvider>);
  };

  it("sin sensor no aparece", async () => {
    abrir({ available: false, enabled: false, locked: false, kind: "none" });
    await waitFor(() => expect(calls.some((c) => c.cmd === "biometric_status")).toBe(true));
    expect(screen.queryByText(/Huella|Rostro|Face/i)).toBeNull();
  });

  it("apagada explica cómo activarla y no ofrece apagarla", async () => {
    abrir({ available: true, enabled: false, locked: false, kind: "fingerprint" });
    expect(await screen.findByText(/Apagada\. Se activa al entrar con su PIN/)).not.toBeNull();
    expect(screen.queryByRole("button", { name: "Desactivar" })).toBeNull();
  });

  it("activada se puede desactivar y lo confirma", async () => {
    const user = userEvent.setup();
    let activa = true;
    abrir(null, {
      biometric_status: () => ({ available: true, enabled: activa, locked: false, kind: "fingerprint" }),
      disable_biometric: () => { activa = false; return null; },
    });
    await user.click(await screen.findByRole("button", { name: "Desactivar" }));
    expect(await screen.findByText("Huella desactivada en este teléfono")).not.toBeNull();
    await waitFor(() => expect(screen.queryByRole("button", { name: "Desactivar" })).toBeNull());
  });

  it("si desactivar falla, muestra el motivo y sigue activa", async () => {
    const user = userEvent.setup();
    abrir(null, {
      biometric_status: () => ({ available: true, enabled: true, locked: false, kind: "fingerprint" }),
      disable_biometric: () => { throw { code: "unknown_error", message: "El sistema no pudo desactivar la huella." }; },
    });
    await user.click(await screen.findByRole("button", { name: "Desactivar" }));
    expect(await screen.findByText("El sistema no pudo desactivar la huella.")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Desactivar" })).not.toBeNull();
  });
});
