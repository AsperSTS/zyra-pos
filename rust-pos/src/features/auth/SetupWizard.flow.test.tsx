// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { SetupWizard } from "./SetupWizard";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const completeSetup = vi.fn();
const enterAfterSetup = vi.fn();
vi.mock("./AuthContext", () => ({ useAuth: () => ({ completeSetup, enterAfterSetup }) }));

beforeEach(() => {
  completeSetup.mockReset();
  enterAfterSetup.mockReset();
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockResolvedValue(null);
});
afterEach(cleanup);

describe("Configuración inicial", () => {
  it("sin problemas de accesibilidad: cada campo tiene su etiqueta", async () => {
    const { container } = render(<SetupWizard />);
    const resultado = await axe.run(container, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
    expect(resultado.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
    expect(screen.getByLabelText("Nombre de su negocio")).not.toBeNull();
    expect(screen.getByLabelText("Nombre del dueño")).not.toBeNull();
    expect(screen.getByLabelText("PIN de seguridad (4 dígitos)")).not.toBeNull();
  });

  it("sin datos explica qué falta y no crea el negocio", async () => {
    const user = userEvent.setup();
    render(<SetupWizard />);
    await user.click(screen.getByRole("button", { name: /Completar inicio/ }));
    expect(completeSetup).not.toHaveBeenCalled();
    expect(screen.queryByText(/object Object|ZodError|undefined/)).toBeNull();
    // Cada error queda ligado a su campo para que el lector de pantalla lo lea.
    const negocio = screen.getByLabelText("Nombre de su negocio");
    expect(negocio.getAttribute("aria-invalid")).toBe("true");
    expect(negocio.getAttribute("aria-describedby")).toBeTruthy();
  });

  it("con datos válidos crea el negocio con el PIN elegido y solo dígitos", async () => {
    completeSetup.mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(<SetupWizard />);
    await user.type(screen.getByLabelText("Nombre de su negocio"), "Abarrotes Zyra");
    await user.type(screen.getByLabelText("Nombre del dueño"), "María López");
    await user.type(screen.getByLabelText("PIN de seguridad (4 dígitos)"), "83a06");
    await user.click(screen.getByRole("button", { name: /Completar inicio/ }));

    await waitFor(() => expect(completeSetup).toHaveBeenCalled());
    expect(completeSetup.mock.calls[0]?.[0]).toMatchObject({
      businessName: "Abarrotes Zyra",
      ownerName: "María López",
      pin: "8306",
      requireOpenRegister: true,
      seedDemoData: false,
    });
  });

  it("si el núcleo rechaza el alta, el motivo se anuncia como alerta", async () => {
    completeSetup.mockRejectedValue(new Error("Esta tienda ya fue configurada."));
    const user = userEvent.setup();
    render(<SetupWizard />);
    await user.type(screen.getByLabelText("Nombre de su negocio"), "Abarrotes Zyra");
    await user.type(screen.getByLabelText("Nombre del dueño"), "María López");
    await user.type(screen.getByLabelText("PIN de seguridad (4 dígitos)"), "8306");
    await user.click(screen.getByRole("button", { name: /Completar inicio/ }));
    expect((await screen.findByRole("alert")).textContent).toContain("Esta tienda ya fue configurada.");
  });
});
