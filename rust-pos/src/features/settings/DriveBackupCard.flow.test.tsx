// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ToastProvider } from "../../components/ui";
import { DriveBackupCard } from "./DriveBackupCard";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];
const estado = (o: Record<string, unknown> = {}) => ({ hasClient: false, connected: false, enabled: false, frequency: "weekly", lastBackupMs: null, ...o });

function abrir(inicial: Record<string, unknown>, respuestas: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  let actual = estado(inicial);
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (respuestas[cmd]) return respuestas[cmd](a);
    if (cmd === "drive_status") return actual;
    if (cmd === "drive_configure") { actual = estado({ ...actual, hasClient: true }); return null; }
    if (cmd === "drive_connect") { actual = estado({ ...actual, hasClient: true, connected: true }); return { recoveryCode: "ABCD-EFGH-1234" }; }
    if (cmd === "drive_backup_now") return { name: "zyra-2026-11-10.enc" };
    if (cmd === "drive_disconnect") { actual = estado({ ...actual, connected: false }); return null; }
    return null;
  });
  render(<ToastProvider><DriveBackupCard /></ToastProvider>);
}

const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };
const sinProblemas = async () =>
  (await axe.run(document.body, regla)).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`);

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Respaldo en Google Drive", () => {
  it("sin configurar pide el ID y el secreto, los valida y guarda; el secreto no se ve en pantalla", async () => {
    const user = userEvent.setup();
    abrir({});
    expect(await screen.findByText("Aún no hay respaldos.", { exact: false })).not.toBeNull();
    expect(screen.getByLabelText("Secreto de cliente").getAttribute("type")).toBe("password");

    await user.click(screen.getByRole("button", { name: "Guardar" }));
    expect(await screen.findByText("Pegue el ID de cliente de Google completo.")).not.toBeNull();
    expect(calls.some((c) => c.cmd === "drive_configure")).toBe(false);

    await user.type(screen.getByLabelText("ID de cliente de Google"), "123456789-abc.apps.googleusercontent.com");
    await user.type(screen.getByLabelText("Secreto de cliente"), "GOCSPX-secreto");
    await user.selectOptions(screen.getByLabelText("Frecuencia"), "daily");
    await user.click(screen.getByRole("button", { name: "Guardar" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "drive_configure")).toBe(true));
    expect(calls.find((c) => c.cmd === "drive_configure")?.args.input).toEqual({
      clientId: "123456789-abc.apps.googleusercontent.com",
      clientSecret: "GOCSPX-secreto",
      frequency: "daily",
      enabled: true,
    });
    expect(await screen.findByRole("button", { name: "Conectar con Google" })).not.toBeNull();
  });

  it("al conectar muestra el código de recuperación una sola vez", async () => {
    const user = userEvent.setup();
    abrir({ hasClient: true });
    await user.click(await screen.findByRole("button", { name: "Conectar con Google" }));
    expect(await screen.findByText("ABCD-EFGH-1234")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Ya lo guardé" }));
    expect(screen.queryByText("ABCD-EFGH-1234")).toBeNull();
    expect(await screen.findByRole("button", { name: "Respaldar ahora" })).not.toBeNull();
  });

  it("conectado: respalda ahora con el nombre del archivo y permite desconectar", async () => {
    const user = userEvent.setup();
    abrir({ hasClient: true, connected: true, lastBackupMs: 1_799_928_000_000 });
    expect(await screen.findByText(/Último respaldo:/)).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Respaldar ahora" }));
    expect(await screen.findByText("Respaldo subido: zyra-2026-11-10.enc")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Desconectar" }));
    expect(await screen.findByRole("button", { name: "Conectar con Google" })).not.toBeNull();
  });

  it("si Google rechaza el respaldo, muestra el motivo y vuelve a dejar intentar", async () => {
    const user = userEvent.setup();
    abrir({ hasClient: true, connected: true }, { drive_backup_now: () => { throw { code: "unknown_error", message: "Google Drive no responde." }; } });
    await user.click(await screen.findByRole("button", { name: "Respaldar ahora" }));
    expect(await screen.findByText("Google Drive no responde.")).not.toBeNull();
    expect((screen.getByRole("button", { name: "Respaldar ahora" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("si no se puede leer el estado, no desaparece: lo dice y deja reintentar", async () => {
    let falla = true;
    const user = userEvent.setup();
    abrir({}, { drive_status: () => { if (falla) throw { code: "unknown_error", message: "No se pudo leer el estado." }; return estado(); } });
    const alerta = await screen.findByRole("alert");
    expect(alerta.textContent).toContain("No se pudo leer el estado del respaldo en Google Drive");
    expect(alerta.textContent).toContain("No se pudo leer el estado.");
    falla = false;
    await user.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByText("Respaldo en Google Drive")).not.toBeNull();
  });

  it("sin problemas de accesibilidad, también con el código de recuperación", async () => {
    const user = userEvent.setup();
    abrir({ hasClient: true });
    await user.click(await screen.findByRole("button", { name: "Conectar con Google" }));
    await screen.findByText("ABCD-EFGH-1234");
    expect(await sinProblemas()).toEqual([]);
  });
});
