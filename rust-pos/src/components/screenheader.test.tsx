// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PhoneAction } from "./phone";
import { FilterChips, ScreenHeader } from "./ScreenHeader";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("Encabezado y fichas compartidos", () => {
  it("el encabezado lleva título, nota para escritorio y acciones", () => {
    render(<ScreenHeader title="Inventario" subtitle="Existencias y precios" actions={<button>Nuevo producto</button>} />);
    expect(screen.getByRole("heading", { level: 1, name: "Inventario" })).toBeTruthy();
    expect(screen.getByText("Existencias y precios").className).toContain("md:flex");
    expect(screen.getByRole("button", { name: "Nuevo producto" })).toBeTruthy();
  });

  it("como filtros son botones que dicen cuál está activo; como pestañas, pestañas", async () => {
    const user = userEvent.setup();
    const cambiar = vi.fn();
    const items = [{ id: "todos", label: "Todos" }, { id: "deuda", label: "Con deuda" }];
    const { rerender } = render(<FilterChips label="Filtrar" items={items} value="todos" onChange={cambiar} />);
    expect(screen.getByRole("button", { name: "Todos" }).getAttribute("aria-pressed")).toBe("true");
    await user.click(screen.getByRole("button", { name: "Con deuda" }));
    expect(cambiar).toHaveBeenCalledWith("deuda");
    rerender(<FilterChips tabs label="Secciones" items={items} value="deuda" onChange={cambiar} />);
    expect(screen.getByRole("tab", { name: "Con deuda" }).getAttribute("aria-selected")).toBe("true");
    // Sin desborde no se desvanece; con desborde y espacio por ver a la derecha, sí.
    expect(screen.getByRole("tablist", { name: "Secciones" }).className).not.toContain("fade-edge-x");
    const ancho = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollWidth");
    Object.defineProperty(HTMLElement.prototype, "scrollWidth", { configurable: true, get: () => 600 });
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 200 });
    rerender(<FilterChips tabs label="Secciones largas" items={[...items, { id: "x", label: "Otra" }]} value="deuda" onChange={cambiar} />);
    expect(screen.getByRole("tablist", { name: "Secciones largas" }).className).toContain("fade-edge-x");
    if (ancho) Object.defineProperty(HTMLElement.prototype, "scrollWidth", ancho);
    delete (HTMLElement.prototype as unknown as Record<string, unknown>).clientWidth;
  });

  it("la acción del teléfono se encoge al bajar la lista y se expande al subir", () => {
    vi.stubGlobal("matchMedia", (q: string) => ({ matches: true, media: q, addEventListener: () => {}, removeEventListener: () => {} }) as unknown as MediaQueryList);
    render(
      <div>
        <div data-testid="lista" style={{ overflow: "auto" }} />
        <PhoneAction onClick={() => {}}>Nuevo producto</PhoneAction>
      </div>,
    );
    const lista = screen.getByTestId("lista");
    const boton = () => screen.getByRole("button", { name: "Nuevo producto" });
    expect(boton().textContent).toContain("Nuevo producto");
    lista.scrollTop = 200;
    fireEvent.scroll(lista);
    expect(boton().textContent).toBe("");
    expect(boton().className).toContain("w-14");
    lista.scrollTop = 120;
    fireEvent.scroll(lista);
    expect(boton().textContent).toContain("Nuevo producto");
  });
});
