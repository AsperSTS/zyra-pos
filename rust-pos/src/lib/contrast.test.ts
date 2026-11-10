import { describe, expect, it } from "vitest";

const hojas = import.meta.glob("../index.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const css = hojas["../index.css"] ?? "";

type Tokens = Record<string, string>;

/** Colores `--color-*` declarados en un bloque del CSS. */
function tokens(block: string): Tokens {
  const out: Tokens = {};
  for (const m of block.matchAll(/--color-([a-z-]+):\s*(#[0-9a-fA-F]{6})/g)) out[m[1]!] = m[2]!;
  return out;
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Razón de contraste WCAG entre dos colores. */
export function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

const themeStart = css.indexOf("@theme");
const light = tokens(css.slice(themeStart, css.indexOf("}", themeStart)));
const darkStart = css.indexOf(':root[data-theme="dark"]');
const dark = tokens(css.slice(darkStart, css.indexOf("}", darkStart)));

// `hot-*` se usa como texto de la barra de conexión, que va sobre `surface`.
const TEXTOS = ["paper", "muted", "lime", "danger", "warn", "info"];
const ESTADOS = ["hot-lime", "hot-cyan", "hot-amber", "hot-red"];
const FONDOS = ["ink", "surface", "card"];
// AA para texto normal. El teléfono se usa en exterior, así que no se baja de aquí.
const MINIMO = 4.5;

describe("contraste de color (WCAG AA)", () => {
  it("la fórmula da 21 para negro sobre blanco y 1 para el mismo color", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 1);
    expect(contrast("#336699", "#336699")).toBeCloseTo(1, 5);
  });

  it("se leyeron los dos temas completos", () => {
    for (const t of [light, dark]) for (const k of [...TEXTOS, ...FONDOS]) expect(t[k], k).toMatch(/^#/);
  });

  for (const [nombre, tema] of [["claro", light], ["oscuro", dark]] as const) {
    it(`en el tema ${nombre}, todo texto llega a ${MINIMO}:1 sobre cada fondo`, () => {
      const flojos: string[] = [];
      for (const fg of TEXTOS) {
        for (const bg of FONDOS) {
          const ratio = contrast(tema[fg]!, tema[bg]!);
          if (ratio < MINIMO) flojos.push(`${fg} sobre ${bg}: ${ratio.toFixed(2)}`);
        }
      }
      expect(flojos, flojos.join(", ")).toEqual([]);
    });

    it(`en el tema ${nombre}, los colores de estado de la barra de conexión llegan a ${MINIMO}:1`, () => {
      const flojos = ESTADOS.map((c) => [c, contrast(tema[c]!, tema.surface!)] as const).filter(([, r]) => r < MINIMO);
      expect(flojos.map(([c, r]) => `${c}: ${r.toFixed(2)}`)).toEqual([]);
    });

    it(`en el tema ${nombre}, el texto de los botones de acento se lee`, () => {
      expect(contrast(tema.ink!, tema.lime!)).toBeGreaterThanOrEqual(MINIMO);
    });
  }
});

describe("texto sin transparencia", () => {
  // Un texto con opacidad (`text-muted/60`) se mezcla con el fondo y deja de cumplir el contraste.
  const fuentes = import.meta.glob(["../**/*.tsx", "!../**/*.test.*"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;

  it("ningún texto ni placeholder usa opacidad", () => {
    const encontrados: string[] = [];
    for (const [ruta, texto] of Object.entries(fuentes)) {
      texto.split("\n").forEach((linea, i) => {
        if (/(?:^|[\s"'`:])(?:placeholder:)?text-(?:paper|muted|lime|danger|warn|info)\/\d+/.test(linea)) {
          encontrados.push(`${ruta.replace("../", "src/")}:${i + 1}`);
        }
      });
    }
    expect(encontrados, encontrados.join(", ")).toEqual([]);
  });
});
