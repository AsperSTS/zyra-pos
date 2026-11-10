// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ToastProvider } from "../../../components/ui";
import { DataSection } from "./DataSection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

const vistaPrevia = (mapping: Record<string, number> = { name: 0, price: 1 }, errores: { line: number; message: string }[] = []) => ({
  headers: ["Producto", "Precio", "Marca"],
  mapping,
  preview: { total: 3, valid: [{}, {}].slice(0, 3 - errores.length), errors: errores },
});

function abrir(respuestas: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (respuestas[cmd]) return respuestas[cmd](a);
    if (cmd === "drive_status") return { hasClient: false, connected: false, enabled: false, frequency: "daily", lastBackupMs: null };
    if (cmd === "import_table_preview") return vistaPrevia();
    if (cmd === "import_table_apply") return { created: 2, updated: 0, failed: [] };
    if (cmd === "export_backup") return { path: "/Users/tienda/Respaldos/zyra.db" };
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ToastProvider>
        <DataSection />
      </ToastProvider>
    </QueryClientProvider>,
  );
}

const csv = () => new File(["Producto,Precio,Marca\nSabritas,18.50,X\nCoca,22,Y\n"], "catalogo.csv", { type: "text/csv" });
const regla = { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } };

beforeEach(() => {
  calls.length = 0;
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Ajustes › Datos y respaldo", () => {
  it("la copia en este equipo dice dónde quedó guardada", async () => {
    const user = userEvent.setup();
    abrir();
    await user.click(screen.getByRole("button", { name: /Crear copia ahora/ }));
    expect(await screen.findByText("Respaldo guardado en /Users/tienda/Respaldos/zyra.db")).not.toBeNull();
    expect(calls.some((c) => c.cmd === "export_backup")).toBe(true);
  });

  it("si la copia falla, muestra el motivo y vuelve a dejar intentar", async () => {
    const user = userEvent.setup();
    abrir({ export_backup: () => { throw { code: "unknown_error", message: "No hay espacio en el disco." }; } });
    await user.click(screen.getByRole("button", { name: /Crear copia ahora/ }));
    expect(await screen.findByText("No hay espacio en el disco.")).not.toBeNull();
    expect((screen.getByRole("button", { name: /Crear copia ahora/ }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("importar: archivo → vista previa con columnas ya asignadas → importar → resumen", async () => {
    const user = userEvent.setup();
    abrir();
    await user.upload(screen.getByLabelText("Archivo (.csv o .xlsx)"), csv());
    expect(await screen.findByText("Revisar importación")).not.toBeNull();
    expect(screen.getByText("catalogo.csv")).not.toBeNull();
    const enviado = calls.find((c) => c.cmd === "import_table_preview")?.args.input as { kind: string; fileName: string; fileBase64: string };
    expect(enviado).toMatchObject({ kind: "catalog", fileName: "catalogo.csv" });
    expect(atob(enviado.fileBase64)).toContain("Sabritas,18.50");
    expect(screen.getByLabelText("Nombre *")).toHaveProperty("value", "0");

    await user.click(screen.getByRole("button", { name: /Importar 2 renglones/ }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "import_table_apply")).toBe(true));
    expect(await screen.findByText("Creados: 2. Actualizados: 0. Con error: 0.")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Listo" }));
    expect(screen.queryByText("Revisar importación")).toBeNull();
  });

  it("sin la columna del precio no deja importar y dice qué falta; al asignarla se habilita", async () => {
    const user = userEvent.setup();
    abrir({
      import_table_preview: (a) => {
        const mapping = (a.input as { mapping?: Record<string, number> }).mapping;
        return vistaPrevia(mapping ?? { name: 0 });
      },
    });
    await user.upload(screen.getByLabelText("Archivo (.csv o .xlsx)"), csv());
    await screen.findByText("Revisar importación");
    expect(screen.getByText("Falta indicar: Precio de venta.")).not.toBeNull();
    expect((screen.getByRole("button", { name: /Importar 2 renglones/ }) as HTMLButtonElement).disabled).toBe(true);

    await user.selectOptions(screen.getByLabelText("Precio de venta *"), "1");
    await waitFor(() => expect(screen.queryByText(/Falta indicar/)).toBeNull());
    expect((screen.getByRole("button", { name: /Importar 2 renglones/ }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("muestra los renglones con error de la vista previa y del resumen", async () => {
    const user = userEvent.setup();
    abrir({
      import_table_preview: () => vistaPrevia({ name: 0, price: 1 }, [{ line: 2, message: "Falta el nombre." }, { line: 3, message: "El precio no es un número." }]),
      import_table_apply: () => ({ created: 1, updated: 0, failed: [{ line: 3, message: "El precio no es un número." }] }),
    });
    await user.upload(screen.getByLabelText("Archivo (.csv o .xlsx)"), csv());
    expect(await screen.findByText("Renglón 3: El precio no es un número.")).not.toBeNull();
    // Con un solo renglón válido, el botón va en singular.
    await user.click(screen.getByRole("button", { name: "Importar 1 renglón" }));
    expect(await screen.findByText("Creados: 1. Actualizados: 0. Con error: 1.")).not.toBeNull();
  });

  it("si el archivo no sirve, dice por qué y no abre la revisión", async () => {
    const user = userEvent.setup();
    abrir({ import_table_preview: () => { throw { code: "unknown_error", message: "El archivo está vacío." }; } });
    await user.upload(screen.getByLabelText("Archivo (.csv o .xlsx)"), csv());
    expect(await screen.findByText("El archivo está vacío.")).not.toBeNull();
    expect(screen.queryByText("Revisar importación")).toBeNull();
  });

  it("sin problemas de accesibilidad, en la sección y en la revisión", async () => {
    const user = userEvent.setup();
    abrir();
    expect((await axe.run(document.body, regla)).violations.map((v) => v.id)).toEqual([]);
    await user.upload(screen.getByLabelText("Archivo (.csv o .xlsx)"), csv());
    await screen.findByText("Revisar importación");
    expect((await axe.run(document.body, regla)).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
  });
});
