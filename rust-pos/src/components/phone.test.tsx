// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { Product } from "../bindings";
import { ProductActionsSheet, ProductRowPhone } from "../features/inventory/ProductRowPhone";
import { PhoneAction, StatRow } from "./phone";

/** Simula el ancho de un teléfono (o de escritorio) para `usePhone`. */
function pantalla(telefono: boolean) {
  vi.stubGlobal(
    "matchMedia",
    (query: string) =>
      ({ matches: telefono, media: query, addEventListener: () => {}, removeEventListener: () => {} }) as unknown as MediaQueryList,
  );
}

const producto: Product = {
  id: "P1",
  barcode: "7501000000001",
  internal_code: "1001",
  name: "AGUA MINERAL",
  category: "BEBIDAS",
  price_cents: 1800,
  cost_cents: 1100,
  unit: "PIEZA",
  stock_min_milli: 5000,
  stock_milli: 2000,
  active: true,
  barcodes: [],
};

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("diseño de teléfono", () => {
  it("la acción principal solo se dibuja en teléfono, abajo a la derecha", () => {
    pantalla(false);
    const { rerender } = render(<PhoneAction onClick={() => {}}>Nuevo producto</PhoneAction>);
    expect(screen.queryByRole("button", { name: "Nuevo producto" })).toBeNull();

    pantalla(true);
    rerender(<PhoneAction key="telefono" onClick={() => {}}>Nuevo producto</PhoneAction>);
    const boton = screen.getByRole("button", { name: "Nuevo producto" });
    expect(boton.className).toContain("bottom-4");
    expect(boton.className).toContain("right-4");
    expect(boton.className).toContain("h-14");
  });

  it("los totales son tarjetas en escritorio y una sola franja en teléfono", () => {
    const stats = [
      { label: "Productos activos", value: 635, hint: "en catálogo" },
      { label: "Bajo mínimo", value: 4, tone: "warn" as const },
    ];
    pantalla(false);
    const escritorio = render(<StatRow stats={stats} className="grid-cols-2" />);
    expect(escritorio.container.querySelector("dl")).toBeNull();
    expect(screen.getByText("en catálogo")).toBeTruthy();
    escritorio.unmount();

    pantalla(true);
    const telefono = render(<StatRow stats={stats} />);
    const franja = telefono.container.querySelector("dl");
    expect(franja?.className).toContain("overflow-x-auto");
    expect(screen.queryByText("en catálogo")).toBeNull();
    expect(screen.getByText("635")).toBeTruthy();
  });

  it("con `list` los totales van en renglones de 48 px con su detalle", () => {
    pantalla(true);
    const { container } = render(<StatRow phone="list" stats={[{ label: "Ventas", value: "$120.00", hint: "+5% contra ayer" }]} />);
    expect(container.querySelector("dl > div")?.className).toContain("min-h-12");
    expect(screen.getByText("+5% contra ayer")).toBeTruthy();
  });

  it("el producto en teléfono dice su estado con palabras y abre sus acciones al tocarlo", () => {
    const abrir = vi.fn();
    render(<ProductRowPhone product={producto} onOpen={abrir} />);
    expect(screen.getByText(/Bajo mínimo/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button"));
    expect(abrir).toHaveBeenCalledWith(producto);
  });

  it("la hoja de acciones nombra cada acción y deja la entrada de stock abajo", () => {
    const entrada = vi.fn();
    const cerrar = vi.fn();
    render(<ProductActionsSheet product={producto} onClose={cerrar} onStock={entrada} onEdit={() => {}} />);
    const acciones = screen.getAllByRole("button").map((b) => b.textContent?.trim());
    expect(acciones.slice(-2)).toEqual(["Editar producto", "Entrada de stock"]);
    fireEvent.click(screen.getByRole("button", { name: "Entrada de stock" }));
    expect(cerrar).toHaveBeenCalled();
    expect(entrada).toHaveBeenCalledWith(producto);
  });
});
