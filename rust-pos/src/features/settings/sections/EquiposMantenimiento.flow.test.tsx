// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { SyncStatus } from "../../../bindings";
import { ToastProvider } from "../../../components/ui";
import { DevicesSection } from "./DevicesSection";
import { MaintenanceSection } from "./MaintenanceSection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
let permisos: string[] = ["gestionar_usuarios"];
vi.mock("../../auth", () => ({ useAuth: () => ({ user: { id: "U1", username: "D", role: "owner", permissions: permisos } }) }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

const estado = (peers: { device_id: string; name: string; last_seen: number | null }[], conflicts = 0): SyncStatus =>
  ({
    device: { id: "D1", name: "Caja 1", short_code: "A1B2", events: 1, data_dir: "/d" },
    port: 7777, ip: "192.168.1.20", token: "t", heads: [], conflicts,
    peers: peers.map((p) => ({ ...p, address: "1.1.1.1:1", last_result: "" })),
  }) as unknown as SyncStatus;

const dosEquipos = estado([
  { device_id: "E1", name: "Celular de Ana", last_seen: 1_799_928_000_000 },
  { device_id: "E2", name: "Caja del fondo", last_seen: null },
]);

const conProveedores = (hijo: ReactElement) => (
  <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
    <ToastProvider>{hijo}</ToastProvider>
  </QueryClientProvider>
);

function nucleo(respuestas: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (respuestas[cmd]) return respuestas[cmd](a);
    if (cmd === "sync_now") return { peer: "E1", name: "Celular de Ana", received: 3, sent: 5, summary: "" };
    if (cmd === "list_quarantine") return [];
    return { ok: true };
  });
}

const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };
const sinProblemas = async () =>
  (await axe.run(document.body, regla)).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`);

beforeEach(() => {
  calls.length = 0;
  permisos = ["gestionar_usuarios"];
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Ajustes › Equipos", () => {
  const abrir = (status = dosEquipos, respuestas?: Record<string, (a: Record<string, unknown>) => unknown>) => {
    nucleo(respuestas);
    const onChanged = vi.fn();
    const reload = vi.fn(async () => undefined);
    render(conProveedores(<DevicesSection status={status} onChanged={onChanged} reload={reload} />));
    return { onChanged, reload };
  };

  it("lista los equipos con su última conexión y la dirección de este equipo", () => {
    abrir();
    expect(screen.getByText("Equipos emparejados (2)")).not.toBeNull();
    expect(screen.getByText("Celular de Ana")).not.toBeNull();
    expect(screen.getByText("Aún no se ha conectado")).not.toBeNull();
    expect(screen.getByText("192.168.1.20:7777")).not.toBeNull();
  });

  it("sin equipos lo dice, y un fallo de datos entre equipos se anuncia como alerta", () => {
    abrir(estado([], 2));
    expect(screen.getByText("No hay otros equipos vinculados a esta tienda.")).not.toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("Hay datos que no coinciden entre equipos");
  });

  it("sincronizar un equipo dice cuánto llegó y salió y recarga", async () => {
    const user = userEvent.setup();
    const { onChanged, reload } = abrir();
    await user.click(screen.getByRole("button", { name: "Sincronizar Celular de Ana" }));
    expect(await screen.findByText("Celular de Ana: 3 recibidos, 5 enviados")).not.toBeNull();
    expect(calls.find((c) => c.cmd === "sync_now")?.args).toEqual({ deviceId: "E1" });
    expect(onChanged).toHaveBeenCalled();
    expect(reload).toHaveBeenCalled();
  });

  it("si la sincronización falla, muestra el motivo", async () => {
    const user = userEvent.setup();
    abrir(dosEquipos, { sync_now: () => { throw { code: "unknown_error", message: "No se pudo conectar con el equipo." }; } });
    await user.click(screen.getByRole("button", { name: "Sincronizar Caja del fondo" }));
    expect(await screen.findByText("No se pudo conectar con el equipo.")).not.toBeNull();
  });

  it("desvincular pide confirmar con el antes → después y recién entonces lo hace", async () => {
    const user = userEvent.setup();
    const { onChanged } = abrir();
    await user.click(screen.getByRole("button", { name: "Desvincular Celular de Ana" }));
    expect(await screen.findByText(/Vinculado \(Celular de Ana\)/)).not.toBeNull();
    expect(calls.some((c) => c.cmd === "remove_peer")).toBe(false);
    await user.click(screen.getByRole("button", { name: "Desvincular" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "remove_peer")).toBe(true));
    expect(calls.find((c) => c.cmd === "remove_peer")?.args).toEqual({ deviceId: "E1" });
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    expect(await screen.findByText("Celular de Ana desvinculado")).not.toBeNull();
  });

  it("cada acción dice de qué equipo es (con dos equipos no hay botones iguales)", () => {
    abrir();
    expect(screen.getByRole("button", { name: "Dar de baja Celular de Ana" })).not.toBeNull();
    expect(screen.getByRole("button", { name: "Dar de baja Caja del fondo" })).not.toBeNull();
  });

  it("sin problemas de accesibilidad", async () => {
    abrir();
    expect(await sinProblemas()).toEqual([]);
  });
});

describe("Ajustes › Mantenimiento", () => {
  const abrir = (respuestas?: Record<string, (a: Record<string, unknown>) => unknown>) => {
    nucleo(respuestas);
    const reload = vi.fn(async () => undefined);
    render(conProveedores(<MaintenanceSection reload={reload} />));
    return reload;
  };

  it("recalcular pide confirmar, recalcula y recarga los datos", async () => {
    const user = userEvent.setup();
    const reload = abrir();
    await user.click(screen.getByRole("button", { name: "Recalcular" }));
    expect(await screen.findByText("Puede tardar unos segundos.")).not.toBeNull();
    expect(calls.some((c) => c.cmd === "rebuild_projections")).toBe(false);
    const botones = screen.getAllByRole("button", { name: "Recalcular" });
    await user.click(botones[botones.length - 1]!);
    await waitFor(() => expect(calls.some((c) => c.cmd === "rebuild_projections")).toBe(true));
    await waitFor(() => expect(reload).toHaveBeenCalled());
    expect(await screen.findByText("Cifras recalculadas")).not.toBeNull();
  });

  it("si recalcular falla, muestra el motivo y no recarga como si hubiera salido bien", async () => {
    const user = userEvent.setup();
    const reload = abrir({ rebuild_projections: () => { throw { code: "unknown_error", message: "Las cifras no se pudieron recalcular." }; } });
    await user.click(screen.getByRole("button", { name: "Recalcular" }));
    const botones = screen.getAllByRole("button", { name: "Recalcular" });
    await user.click(botones[botones.length - 1]!);
    expect(await screen.findByText("Las cifras no se pudieron recalcular.")).not.toBeNull();
    expect(reload).not.toHaveBeenCalled();
    expect(screen.queryByText("Cifras recalculadas")).toBeNull();
  });

  it("quien no administra usuarios no ve la opción de recalcular", () => {
    permisos = [];
    abrir();
    expect(screen.queryByRole("button", { name: "Recalcular" })).toBeNull();
    expect(screen.getByRole("button", { name: "Revisar ahora" })).not.toBeNull();
  });

  it("sin problemas de accesibilidad, también con la confirmación abierta", async () => {
    const user = userEvent.setup();
    abrir();
    expect(await sinProblemas()).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Recalcular" }));
    await screen.findByText("Puede tardar unos segundos.");
    expect(await sinProblemas()).toEqual([]);
  });
});
