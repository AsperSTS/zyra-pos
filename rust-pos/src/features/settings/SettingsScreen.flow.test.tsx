// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ToastProvider } from "../../components/ui";
import { SettingsScreen } from "./SettingsScreen";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("../auth/AuthContext", () => ({
  useAuth: () => ({ user: { id: "U1", username: "dueño", displayName: "Dueño", role: "owner", permissions: ["gestionar_usuarios"] } }),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));

const calls: string[] = [];

const estado = {
  device: { id: "D1", name: "Caja 1", short_code: "A1B2", events: 10, data_dir: "/datos" },
  port: 7777,
  ip: "192.168.1.20",
  token: "t",
  peers: [],
  heads: [],
  conflicts: 0,
};

const impresora = {
  enabled: false,
  connectionType: "none",
  ip: "",
  port: 9100,
  paperWidth: "58mm",
  openDrawerOnSale: false,
  autoPrintOnSale: false,
};

function abrir(respuestas: Record<string, () => unknown> = {}) {
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    calls.push(cmd);
    const r = respuestas[cmd];
    if (r) return r();
    if (cmd === "sync_status") return estado;
    if (cmd === "get_printer_settings") return impresora;
    if (cmd === "drive_status") return { hasClient: false, connected: false, enabled: false, frequency: "weekly", lastBackupMs: null };
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ToastProvider>
        <SettingsScreen reload={vi.fn(async () => undefined)} />
      </ToastProvider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  calls.length = 0;
  localStorage.clear();
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Ajustes: secciones", () => {
  it("ofrece las cinco secciones y empieza en General", () => {
    abrir();
    const tabs = screen.getAllByRole("tab").map((t) => t.textContent?.trim());
    expect(tabs).toEqual(["General", "Equipos", "Impresión", "Datos y respaldo", "Mantenimiento"]);
    expect(screen.getByRole("tab", { name: "General" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("Este equipo, apariencia y acceso")).not.toBeNull();
  });

  it("cambia de sección, actualiza la descripción y la recuerda", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(screen.getByRole("tab", { name: "Impresión" }));
    expect(screen.getByRole("tab", { name: "Impresión" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getAllByText("Impresora de tickets y cajón").length).toBeGreaterThan(0);
    cleanup();
    abrir();
    expect(screen.getByRole("tab", { name: "Impresión" }).getAttribute("aria-selected")).toBe("true");
  });

  it("si el estado del equipo falla, avisa en español sin jerga técnica", async () => {
    abrir({
      sync_status: () => {
        throw "no se pudo leer el estado";
      },
    });
    expect(await screen.findByText(/no se pudo leer el estado/)).not.toBeNull();
    expect(screen.queryByText(/TypeError|undefined|AppError/)).toBeNull();
  });

  it("cada sección abre sin errores de pantalla", async () => {
    const user = userEvent.setup();
    abrir();
    for (const nombre of ["Equipos", "Impresión", "Datos y respaldo", "Mantenimiento", "General"]) {
      await user.click(screen.getByRole("tab", { name: nombre }));
      expect(screen.getByRole("tabpanel")).not.toBeNull();
      expect(screen.queryByText(/TypeError|undefined|AppError/)).toBeNull();
    }
  });
});
