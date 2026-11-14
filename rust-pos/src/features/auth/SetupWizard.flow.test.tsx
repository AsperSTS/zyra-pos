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
const refreshSession = vi.fn(async () => undefined);
vi.mock("./AuthContext", () => ({ useAuth: () => ({ completeSetup, enterAfterSetup, refreshSession }) }));

beforeEach(() => {
  completeSetup.mockReset();
  enterAfterSetup.mockReset();
  refreshSession.mockClear();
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

describe("Configuración inicial: traer datos de Eleventa", () => {
  const archivo = () => new File([new Uint8Array([1, 2, 3, 250])], "PDVDATA.FDB", { type: "application/octet-stream" });
  const elegirEleventa = async (user: ReturnType<typeof userEvent.setup>) => {
    await user.click(screen.getByRole("button", { name: /Traer datos de Eleventa/ }));
  };

  it("las dos opciones indican cuál está elegida", async () => {
    const user = userEvent.setup();
    render(<SetupWizard />);
    expect(screen.getByRole("button", { name: /Empezar de cero/ }).getAttribute("aria-pressed")).toBe("true");
    await elegirEleventa(user);
    expect(screen.getByRole("button", { name: /Traer datos de Eleventa/ }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("button", { name: /Empezar de cero/ }).getAttribute("aria-pressed")).toBe("false");
  });

  it("sin archivo no avanza y lo dice", async () => {
    const user = userEvent.setup();
    render(<SetupWizard />);
    await elegirEleventa(user);
    await user.click(screen.getByRole("button", { name: /Completar inicio/ }));
    expect((await screen.findByRole("alert")).textContent).toContain("Seleccione un archivo .fdb de Eleventa.");
    expect(completeSetup).not.toHaveBeenCalled();
  });

  it("con archivo crea el negocio y, antes de entrar, importa con el contenido en base64", async () => {
    const user = userEvent.setup();
    completeSetup.mockImplementation(async (_datos: unknown, antes?: () => Promise<void>) => {
      await antes?.();
    });
    render(<SetupWizard />);
    await elegirEleventa(user);
    await user.upload(screen.getByLabelText("Examinar archivo…"), archivo());
    expect(await screen.findByText("PDVDATA.FDB")).not.toBeNull();
    await user.type(screen.getByLabelText("PIN de seguridad (4 dígitos)"), "8306");
    await user.click(screen.getByRole("button", { name: /Completar inicio/ }));

    await waitFor(() => expect(completeSetup).toHaveBeenCalled());
    expect(completeSetup.mock.calls[0]?.[0]).toMatchObject({ businessName: "Mi Tienda", ownerName: "Dueño", pin: "8306", seedDemoData: false });
    const llamada = vi.mocked(invoke).mock.calls.find((c) => c[0] === "import_eleventa");
    expect(llamada?.[1]).toEqual({ input: { fdbBase64: "AQID+g==" } });
  });

  it("si la importación falla, dice por qué y deja reintentar o entrar sin importar", async () => {
    const user = userEvent.setup();
    completeSetup.mockRejectedValue(new Error("El archivo no parece una base de Eleventa."));
    render(<SetupWizard />);
    await elegirEleventa(user);
    await user.upload(screen.getByLabelText("Examinar archivo…"), archivo());
    await user.type(screen.getByLabelText("PIN de seguridad (4 dígitos)"), "8306");
    await user.click(screen.getByRole("button", { name: /Completar inicio/ }));
    expect((await screen.findByRole("alert")).textContent).toContain("El archivo no parece una base de Eleventa.");
    expect(screen.getByRole("button", { name: "Reintentar importación" })).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Entrar sin importar" }));
    expect(enterAfterSetup).toHaveBeenCalled();
  });

  it("el selector de archivo se alcanza con el teclado y no hay problemas de accesibilidad", async () => {
    const user = userEvent.setup();
    const { container } = render(<SetupWizard />);
    await elegirEleventa(user);
    const entrada = screen.getByLabelText("Examinar archivo…") as HTMLInputElement;
    expect(entrada.className).not.toMatch(/(^|\s)hidden(\s|$)/);
    const r = await axe.run(container, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
    expect(r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
  });

  it("unirse a una tienda empareja con el código, espera sus usuarios y no crea ningún negocio", async () => {
    let pending = 1;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "pair_with") return { device_id: "PC", name: "Caja principal", address: "192.168.0.2:47821" };
      // La primera consulta todavía no trae usuarios; la siguiente sí.
      if (cmd === "needs_initial_setup") return pending-- > 0;
      return null;
    });
    const user = userEvent.setup();
    render(<SetupWizard />);

    await user.click(screen.getByRole("button", { name: /Unirme a una tienda Otro equipo/ }));
    expect(screen.getByRole("button", { name: /Unirme a una tienda Otro equipo/ }).getAttribute("aria-pressed")).toBe("true");
    await user.type(screen.getByLabelText("O pegue el código"), "CODIGO-DEL-QR");
    await user.click(screen.getByRole("button", { name: "Unirme a la tienda" }));

    expect(await screen.findByText(/Conectado con Caja principal/)).not.toBeNull();
    await waitFor(() => expect(refreshSession).toHaveBeenCalled(), { timeout: 6000 });
    const sent = vi.mocked(invoke).mock.calls.find((c) => c[0] === "pair_with");
    expect(JSON.stringify(sent?.[1])).toContain("CODIGO-DEL-QR");
    expect(completeSetup).not.toHaveBeenCalled();
  }, 10_000);

  it("unirse sin código o con un código rechazado lo dice y deja reintentar", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "pair_with") throw "El código está dañado.";
      return null;
    });
    const user = userEvent.setup();
    render(<SetupWizard />);
    await user.click(screen.getByRole("button", { name: /Unirme a una tienda Otro equipo/ }));
    await user.click(screen.getByRole("button", { name: "Unirme a la tienda" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Escanee o pegue");
    await user.type(screen.getByLabelText("O pegue el código"), "x");
    await user.click(screen.getByRole("button", { name: "Unirme a la tienda" }));
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("El código está dañado."));
    expect(screen.getByRole("button", { name: "Unirme a la tienda" }).hasAttribute("disabled")).toBe(false);
    expect(refreshSession).not.toHaveBeenCalled();
  });
});
