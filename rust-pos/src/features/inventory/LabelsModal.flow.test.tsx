// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { Product } from "../../bindings";
import { ToastProvider } from "../../components/ui";
import { LabelsModal } from "./LabelsModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const descargar = vi.fn();
vi.mock("../../lib/pdf", () => ({ downloadPdfFromBase64: (...args: unknown[]) => descargar(...args) }));

const calls: { cmd: string; args: Record<string, unknown> }[] = [];

const producto = (id: string, name: string, barcode: string, active = true): Product => ({
  id, barcode, internal_code: id, name, category: "VARIOS", price_cents: 1800, cost_cents: null,
  unit: "PIEZA", stock_min_milli: 0, stock_milli: 1000, active, barcodes: [],
});

const productos = [
  producto("P1", "REFRESCO", "7501"),
  producto("P2", "PIÑATA", ""),
  producto("P3", "GALLETAS", "   "),
  producto("P4", "DESCONTINUADO", "7777", false),
];

const formatos = [
  { key: "carta30", name: "Carta 30", pageWidthMm: 216, pageHeightMm: 279, columns: 3, rows: 10, labelWidthMm: 66, labelHeightMm: 25, marginLeftMm: 5, marginTopMm: 12, gapXMm: 2, gapYMm: 0 },
  { key: "rollo", name: "Rollo", pageWidthMm: 58, pageHeightMm: 30, columns: 1, rows: 1, labelWidthMm: 58, labelHeightMm: 30, marginLeftMm: 0, marginTopMm: 0, gapXMm: 0, gapYMm: 0 },
];

function abrir(respuestas: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  const reload = vi.fn(async () => undefined);
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (respuestas[cmd]) return respuestas[cmd](a);
    if (cmd === "get_available_label_layouts") return formatos;
    if (cmd === "generate_labels_pdf") return { base64: "JVBERg==", filename: "etiquetas.pdf", summary: "3 etiquetas" };
    if (cmd === "generate_code_sheet_pdf") return { base64: "JVBERg==", filename: "hoja.pdf", summary: "" };
    if (cmd === "assign_internal_ean13") return "2000000000017";
    return null;
  });
  render(
    <ToastProvider>
      <LabelsModal open onClose={() => undefined} products={productos} onReloadRequested={reload} />
    </ToastProvider>,
  );
  return reload;
}

beforeEach(() => {
  calls.length = 0;
  descargar.mockReset();
  vi.mocked(invoke).mockReset();
});
afterEach(cleanup);

describe("Etiquetas y códigos de barras: flujo", () => {
  it("genera las etiquetas de los productos seleccionados con el formato y cantidad elegida", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("Carta 30");
    await user.click(screen.getByRole("button", { name: "Marcar todos" }));
    expect(screen.getByText("3 productos seleccionados")).not.toBeNull(); // el inactivo no entra
    expect(screen.getByText("3 etiquetas en total")).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "Rollo, una columna continua, 58×30 mm" }));
    await user.click(screen.getByRole("button", { name: "Aumentar etiquetas por producto" }));
    expect(screen.getByText("6 etiquetas en total")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: /Descargar PDF de etiquetas/ }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "generate_labels_pdf")).toBe(true));
    expect(calls.find((c) => c.cmd === "generate_labels_pdf")?.args.input).toEqual({
      productIds: ["P1", "P2", "P3"],
      copies: 2,
      layoutKey: "rollo",
      showPrice: true,
    });
    await waitFor(() => expect(descargar).toHaveBeenCalledWith("JVBERg==", "etiquetas.pdf"));
    expect(await screen.findByText("PDF guardado: etiquetas.pdf")).not.toBeNull();
  });

  it("«Sin código» incluye los que no tienen código o lo tienen en blanco", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("Carta 30");
    await user.click(screen.getByRole("button", { name: "Sin código (2)" }));
    expect(screen.getByText("2 productos seleccionados")).not.toBeNull();
    expect(screen.getByText("2 productos no tienen código de barras")).not.toBeNull();
  });

  it("crea código de barras para cada producto sin código y recarga el catálogo", async () => {
    const user = userEvent.setup();
    const reload = abrir();
    await screen.findByText("Carta 30");
    await user.click(screen.getByRole("button", { name: "Sin código (2)" }));
    await user.click(screen.getByRole("button", { name: /Crear códigos de barras/ }));
    await waitFor(() => expect(reload).toHaveBeenCalled());
    expect(calls.filter((c) => c.cmd === "assign_internal_ean13").map((c) => c.args.productId)).toEqual(["P2", "P3"]);
    expect(await screen.findByText("Se creó código de barras para 2 productos")).not.toBeNull();
  });

  it("si falla a la mitad, dice por qué y aun así recarga lo que sí se asignó", async () => {
    const user = userEvent.setup();
    let n = 0;
    const reload = abrir({
      assign_internal_ean13: () => {
        n += 1;
        if (n === 2) throw { code: "unknown_error", message: "No se pudo guardar el código." };
        return "2000000000017";
      },
    });
    await screen.findByText("Carta 30");
    await user.click(screen.getByRole("button", { name: "Sin código (2)" }));
    await user.click(screen.getByRole("button", { name: /Crear códigos de barras/ }));
    expect(await screen.findByText("No se pudo guardar el código.")).not.toBeNull();
    // El primero ya quedó asignado: la lista tiene que reflejarlo.
    expect(reload).toHaveBeenCalled();
  });

  it("si el núcleo rechaza el PDF, muestra el motivo y no descarga nada", async () => {
    const user = userEvent.setup();
    abrir({ generate_labels_pdf: () => { throw { code: "unknown_error", message: "Hay demasiadas etiquetas." }; } });
    await screen.findByText("Carta 30");
    await user.click(screen.getByRole("button", { name: "Marcar todos" }));
    await user.click(screen.getByRole("button", { name: /Descargar PDF de etiquetas/ }));
    expect(await screen.findByText("Hay demasiadas etiquetas.")).not.toBeNull();
    expect(descargar).not.toHaveBeenCalled();
  });

  it("la hoja de códigos para caja envía los productos seleccionados y descarga con su nombre", async () => {
    const user = userEvent.setup();
    abrir();
    await screen.findByText("Carta 30");
    await user.click(screen.getByRole("button", { name: "Marcar todos" }));
    await user.click(screen.getByRole("button", { name: /Hoja de códigos para caja/ }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "generate_code_sheet_pdf")).toBe(true));
    expect(calls.find((c) => c.cmd === "generate_code_sheet_pdf")?.args).toEqual({
      productIds: ["P1", "P2", "P3"],
    });
    await waitFor(() => expect(descargar).toHaveBeenCalledWith("JVBERg==", "hoja.pdf"));
  });

  it("sin problemas de accesibilidad", async () => {
    abrir();
    await screen.findByText("Carta 30");
    const resultado = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
    expect(resultado.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(" | ")}`)).toEqual([]);
  });
});
