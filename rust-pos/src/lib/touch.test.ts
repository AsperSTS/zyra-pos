import { describe, expect, it } from "vitest";

const hojas = import.meta.glob("../index.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const css = hojas["../index.css"] ?? "";

/** Cuerpo del primer bloque `@media (pointer: coarse) { … }`. */
function bloqueTactil(): string {
  const inicio = css.indexOf("@media (pointer: coarse)");
  if (inicio < 0) return "";
  let profundidad = 0;
  for (let i = css.indexOf("{", inicio); i < css.length; i++) {
    if (css[i] === "{") profundidad++;
    if (css[i] === "}" && --profundidad === 0) return css.slice(inicio, i + 1);
  }
  return "";
}

describe("objetivos táctiles de 48 px en el teléfono (AGENTS.md 9)", () => {
  const bloque = bloqueTactil();

  it("hay una regla solo para puntero táctil", () => {
    expect(bloque).not.toBe("");
  });

  it("botones, pestañas, campos y listas miden al menos 48 px de alto", () => {
    for (const selector of ['button', '[role="button"]', '[role="tab"]', "select", "input:not("]) {
      expect(bloque, selector).toContain(selector);
    }
    expect(bloque).toMatch(/min-height:\s*48px/);
  });

  it("botones y pestañas miden al menos 48 px de ancho", () => {
    expect(bloque).toMatch(/min-width:\s*48px/);
  });

  it("casillas y opciones se tocan por su etiqueta de 48 px", () => {
    expect(bloque).toContain('label:has(> input[type="checkbox"])');
    expect(bloque).toContain('label:has(> input[type="radio"])');
  });

  it("la regla no se aplica con ratón: el escritorio conserva su tamaño compacto", () => {
    // Solo una media query y es de puntero grueso; no hay min-height de 48 px fuera de ella.
    const fuera = css.replace(bloque, "");
    expect(fuera).not.toMatch(/min-height:\s*48px/);
  });
});
