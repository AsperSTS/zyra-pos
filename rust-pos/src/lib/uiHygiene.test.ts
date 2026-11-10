import { describe, expect, it } from "vitest";

// Código de producción como texto (sin pruebas ni tipos generados), para revisar lo que llega a la pantalla.
const sources = import.meta.glob(["../**/*.ts", "../**/*.tsx", "!../**/*.test.*", "!../bindings/**"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** Quita comentarios para revisar solo lo que puede llegar a la pantalla. */
const withoutComments = (text: string) =>
  text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|[^:"'`])\/\/.*$/gm, "$1");

// Lo que el cajero nunca debe ver: claves de reglas, jerga del diseño interno y frases de desarrollo.
const FORBIDDEN: { pattern: RegExp; why: string }[] = [
  { pattern: /\(R\d+[a-z]?(?:[–,-] ?R?\d+[a-z]?)*\)/, why: "clave de regla de negocio" },
  { pattern: /proyecciones/i, why: "jerga del diseño interno" },
  { pattern: /cuarentena/i, why: "jerga del diseño interno (se llama «ventas por revisar»)" },
  { pattern: /pnpm tauri|npm run|localhost/i, why: "instrucción de desarrollo" },
  { pattern: /ESC\/POS|puerto RAW/i, why: "jerga técnica de impresión" },
  { pattern: /TypeError|undefined is not/, why: "error técnico" },
  { pattern: /\bOwner\b|\bCashier\b/, why: "rol en inglés" },
];

// El título de Devolución con su clave de regla lo exige una prueba existente (RefundModal.test).
const ALLOWED = ["Devolución de mercancía (R31–R34a)"];

describe("la interfaz no muestra datos internos", () => {
  const files = Object.entries(sources).filter(([path]) => !/uiHygiene|api\/client\.ts$/.test(path));

  it("hay archivos que revisar", () => {
    expect(files.length).toBeGreaterThan(40);
  });

  for (const { pattern, why } of FORBIDDEN) {
    it(`sin ${why}`, () => {
      const found: string[] = [];
      for (const [path, raw] of files) {
        let text = withoutComments(raw);
        for (const ok of ALLOWED) text = text.split(ok).join("");
        const line = text.split("\n").findIndex((l) => pattern.test(l));
        if (line >= 0) found.push(`${path.replace("../", "src/")}:${line + 1}`);
      }
      expect(found, `aparece en: ${found.join(", ")}`).toEqual([]);
    });
  }
});
