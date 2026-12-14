// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { AppError } from "../../api";
import { LoginScreen } from "./LoginScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const login = vi.fn();
const loginBiometric = vi.fn();
vi.mock("./AuthContext", () => ({ useAuth: () => ({ login, loginBiometric }) }));

const dueno = { id: "U1", username: "ZYRA", name: "ZYRA", role: "owner", permissions: [] };
const cajero = { id: "U2", username: "PEDRO", name: "PEDRO", role: "cajero", permissions: [] };

function nucleo(usuarios: unknown[]) {
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd === "list_login_users") return usuarios;
    if (cmd === "biometric_status") return { available: false, enabled: false, locked: false, kind: "none" };
    return null;
  });
}

async function teclear(user: ReturnType<typeof userEvent.setup>, digitos: string) {
  await user.keyboard(digitos);
}

beforeEach(() => {
  login.mockReset();
  loginBiometric.mockReset();
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Inicio de sesión: PIN de 4 dígitos", () => {
  it("con un solo usuario lo elige solo y entra al completar el cuarto dígito", async () => {
    nucleo([dueno]);
    login.mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(<LoginScreen />);
    expect(await screen.findByText("PIN para ZYRA")).not.toBeNull();

    await teclear(user, "8306");
    await waitFor(() => expect(login).toHaveBeenCalledWith("ZYRA", "8306"));
  });

  it("con varios usuarios pide elegir y manda el usuario elegido", async () => {
    nucleo([dueno, cajero]);
    login.mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(<LoginScreen />);
    expect(await screen.findByText("Seleccione su usuario")).not.toBeNull();
    expect((screen.getByRole("button", { name: /Entrar/ }) as HTMLButtonElement).disabled).toBe(true);

    await user.click(screen.getByRole("combobox", { name: "Usuario" }));
    await user.click(screen.getByRole("option", { name: /PEDRO/ }));
    await teclear(user, "1234");
    await waitFor(() => expect(login).toHaveBeenCalledWith("PEDRO", "1234"));
  });

  it("un PIN malo muestra el motivo del núcleo y limpia los dígitos", async () => {
    nucleo([dueno]);
    login.mockRejectedValue(new AppError("auth", "Usuario o PIN incorrectos. Quedan 2 intentos."));
    const user = userEvent.setup();
    render(<LoginScreen />);
    await screen.findByText("PIN para ZYRA");
    await teclear(user, "0000");
    expect((await screen.findByRole("alert")).textContent).toContain("Usuario o PIN incorrectos. Quedan 2 intentos.");
    expect(screen.queryByText(/AppError|undefined/)).toBeNull();
    // Con los dígitos limpios, un nuevo intento vuelve a necesitar los cuatro.
    login.mockClear();
    await teclear(user, "12");
    expect(login).not.toHaveBeenCalled();
  });

  it("el teclado físico escribe los dígitos y Escape los borra", async () => {
    nucleo([dueno]);
    login.mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(<LoginScreen />);
    await screen.findByText("PIN para ZYRA");
    await user.keyboard("12{Escape}8306");
    await waitFor(() => expect(login).toHaveBeenCalledWith("ZYRA", "8306"));
  });

  it("sin problemas de accesibilidad y con el avance del PIN anunciado", async () => {
    nucleo([dueno, cajero]);
    const user = userEvent.setup();
    const { container } = render(<LoginScreen />);
    await screen.findByText("Seleccione su usuario");
    const resultado = await axe.run(container, {
      rules: { "color-contrast": { enabled: false }, region: { enabled: false } },
    });
    expect(resultado.violations.map((v) => v.id)).toEqual([]);

    await user.click(screen.getByRole("combobox", { name: "Usuario" }));
    expect(screen.getByRole("option", { name: /PEDRO/ }).textContent).toContain("Cajero");
    await user.click(screen.getByRole("option", { name: /ZYRA/ }));
    await teclear(user, "83");
    expect(screen.getByRole("status", { name: "PIN: 2 de 4 dígitos" })).not.toBeNull();
  });
});
